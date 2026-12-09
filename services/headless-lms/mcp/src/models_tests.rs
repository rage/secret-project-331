//! Models behaviour the MCP tools rely on: publish blockers and the agent preview.

use headless_lms_models::{
    library::agent_changesets::{
        PublishBlocker,
        preview::{PreviewExercise, PreviewPage},
    },
    pages::{CmsPageExerciseSlide, CmsPageExerciseTask},
};
use pretty_assertions::assert_eq;
use serde_json::json;

use crate::test_fixtures::{course, id, page_with_exercise};

#[test]
fn a_front_page_must_be_in_its_chapter_at_the_chapter_path() {
    let state = course();
    assert_eq!(state.publish_blockers(), Vec::new());

    let mut elsewhere = state.clone();
    elsewhere.page_mut(id("ch1-front")).unwrap().chapter_id = Some(id("ch2"));
    let blockers = elsewhere.publish_blockers();
    assert!(
        blockers.iter().any(|b| matches!(
            b,
            PublishBlocker::FrontPageInOtherChapter { front_page, .. }
                if front_page.entity_id == id("ch1-front")
        )),
        "{blockers:?}"
    );

    let mut off_path = state.clone();
    off_path.page_mut(id("ch1-front")).unwrap().url_path = "/chapter-1/old".into();
    let blockers = off_path.publish_blockers();
    assert!(
        blockers.iter().any(|b| matches!(
            b,
            PublishBlocker::FrontPageOffPath { expected_url_path, .. }
                if expected_url_path == "/chapter-1"
        )),
        "{blockers:?}"
    );
}

#[test]
fn a_blocker_that_only_renames_its_entities_isnt_new() {
    let mut duplicated = course();
    duplicated.page_mut(id("ch1-b")).unwrap().url_path = "/chapter-1/a".into();
    let mut renamed = duplicated.clone();
    renamed.page_mut(id("ch1-a")).unwrap().title = "Renamed".into();
    assert_eq!(renamed.blockers_added_since(&duplicated), Vec::new());

    let mut tripled = duplicated.clone();
    tripled.page_mut(id("faq")).unwrap().url_path = "/chapter-1/a".into();
    assert!(matches!(
        tripled.blockers_added_since(&duplicated).as_slice(),
        [PublishBlocker::DuplicatePath { pages, .. }] if pages.len() == 3
    ));
}

#[test]
fn a_preview_shows_assignments_in_slide_and_task_order_but_no_specs() {
    let mut page = page_with_exercise();
    page.exercise_slides.push(CmsPageExerciseSlide {
        id: id("slide0"),
        exercise_id: id("ex"),
        order_number: -1,
    });
    page.exercise_tasks[0].assignment = json!([{"name": "second"}]);
    page.exercise_tasks.push(CmsPageExerciseTask {
        id: id("task0"),
        exercise_slide_id: id("slide0"),
        assignment: json!([{"name": "first"}]),
        exercise_type: "quizzes".into(),
        private_spec: Some(json!("answers")),
        order_number: 0,
        private_spec_files: Vec::new(),
        repository_exercise_id: None,
    });
    let preview = PreviewPage::from(page);
    assert_eq!(
        preview.exercises,
        vec![PreviewExercise {
            id: id("ex"),
            name: "Exercise".into(),
            assignment: vec![json!({"name": "first"}), json!({"name": "second"})],
            has_reviews: false,
            uses_course_default_review_config: true,
            review_instructions: None,
        }]
    );
    let serialized = serde_json::to_string(&preview).unwrap();
    for leak in [
        "private_spec",
        "answers",
        "\"a\":1",
        "quizzes",
        &id("file").to_string(),
    ] {
        assert!(!serialized.contains(leak), "{leak} in {serialized}");
    }
}

mod staged_unlock_settings {
    use std::collections::HashMap;

    use headless_lms_models::{
        courses::ChapterUnlockRule,
        exercises::ExerciseUnlockFacts,
        library::{
            agent_changesets::course_state::CourseState,
            chapter_unlocking::{ChapterUnlockSettings, UnlockValidationInput},
        },
    };
    use uuid::Uuid;

    use crate::test_fixtures::{course, exercise, id};

    /// [`course`] with chapters locked by `rule` and exercise `ex` worth 10 points on page ch1-a.
    fn locked(rule: ChapterUnlockRule) -> CourseState {
        let mut state = course();
        state.settings.chapter_locking_enabled = true;
        state.settings.chapter_unlock_rule = rule;
        std::sync::Arc::make_mut(&mut state.page_mut(id("ch1-a")).unwrap().content)
            .push(exercise("exb", "ex"));
        state
    }

    fn facts(teacher_reviews: bool) -> HashMap<Uuid, ExerciseUnlockFacts> {
        HashMap::from([(
            id("ex"),
            ExerciseUnlockFacts {
                name: "Loops".into(),
                score_maximum: 10,
                teacher_reviews_answer_after_locking: teacher_reviews,
            },
        )])
    }

    fn set_module_percentage(state: &mut CourseState, module: &str, percentage: Option<i32>) {
        state
            .modules
            .iter_mut()
            .find(|m| m.id == id(module))
            .unwrap()
            .chapter_unlock_points_percentage = percentage;
    }

    #[test]
    fn points_mode_needs_a_percentage_on_modules_with_points() {
        let mut state = locked(ChapterUnlockRule::PointsInPrevious);
        let error = UnlockValidationInput::of_state(&state, &facts(false))
            .validate()
            .unwrap_err();
        assert!(error.message().contains("the default module"), "{error:?}");
        assert!(
            UnlockValidationInput::of_state(&state, &HashMap::new())
                .validate()
                .is_ok()
        );

        set_module_percentage(&mut state, "default", Some(50));
        assert!(
            UnlockValidationInput::of_state(&state, &facts(false))
                .validate()
                .is_ok()
        );

        set_module_percentage(&mut state, "default", None);
        state
            .chapters
            .iter_mut()
            .find(|c| c.id == id("ch1"))
            .unwrap()
            .unlock_points_percentage_override = Some(0);
        assert!(
            UnlockValidationInput::of_state(&state, &facts(false))
                .validate()
                .is_ok()
        );
    }

    #[test]
    fn a_points_requirement_refuses_exercises_reviewed_after_locking() {
        let mut state = locked(ChapterUnlockRule::PointsInPrevious);
        set_module_percentage(&mut state, "default", Some(50));
        let error = UnlockValidationInput::of_state(&state, &facts(true))
            .validate()
            .unwrap_err();
        assert!(
            error.message().contains("\"Loops\" in chapter 1"),
            "{error:?}"
        );

        let mut lock_previous = locked(ChapterUnlockRule::LockPrevious);
        assert!(
            UnlockValidationInput::of_state(&lock_previous, &facts(true))
                .validate()
                .is_ok()
        );
        set_module_percentage(&mut lock_previous, "default", Some(30));
        let error = UnlockValidationInput::of_state(&lock_previous, &facts(true))
            .validate()
            .unwrap_err();
        assert!(
            error
                .message()
                .contains("Marking a chapter as done can't require points"),
            "{error:?}"
        );

        lock_previous.settings.chapter_locking_enabled = false;
        assert!(
            UnlockValidationInput::of_state(&lock_previous, &facts(true))
                .validate()
                .is_ok()
        );
    }

    #[test]
    fn settings_compare_by_what_opens_chapters() {
        let state = locked(ChapterUnlockRule::LockPrevious);
        let mut renamed = state.clone();
        renamed.settings.name = "Renamed".into();
        assert_eq!(
            ChapterUnlockSettings::of_state(&state, &facts(false)),
            ChapterUnlockSettings::of_state(&renamed, &facts(false))
        );
        let mut overridden = state.clone();
        overridden.chapters[0].unlock_points_percentage_override = Some(20);
        assert_ne!(
            ChapterUnlockSettings::of_state(&state, &facts(false)),
            ChapterUnlockSettings::of_state(&overridden, &facts(false))
        );
        let mut more_points = facts(false);
        more_points.get_mut(&id("ex")).unwrap().score_maximum = 20;
        assert_ne!(
            ChapterUnlockSettings::of_state(&state, &facts(false)),
            ChapterUnlockSettings::of_state(&state, &more_points)
        );
    }
}
