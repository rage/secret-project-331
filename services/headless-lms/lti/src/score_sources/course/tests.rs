//! Every kind of course content, with states written by the exercise state updater.

use chrono::{DateTime, TimeDelta, Utc};
use headless_lms_models::cheating_confirmation_grade_snapshots::{
    restore_and_clear_for_user_course, snapshot_and_fail_completions,
};
use headless_lms_models::course_instance_enrollments::{self, NewCourseInstanceEnrollment};
use headless_lms_models::course_module_completions::{
    self, CourseModuleCompletionGranter, NewCourseModuleCompletion,
};
use headless_lms_models::course_modules::{self, NewCourseModule};
use headless_lms_models::exercise_slide_submissions::{self, NewExerciseSlideSubmission};
use headless_lms_models::exercise_task_gradings::UserPointsUpdateStrategy;
use headless_lms_models::exercises::GradingProgress as StateGradingProgress;
use headless_lms_models::library::grading::{
    ExternalScore, ExternalScoreOutcome, apply_external_score, lock_state_for_external_score,
};
use headless_lms_models::library::language_versions::linking::{self, LinkedItemKind};
use headless_lms_models::library::language_versions::membership;
use headless_lms_models::library::language_versions::types::{
    CounterpartLinkChange, JoinLanguageVersionRequest, SplitLanguageVersionRequest,
};
use headless_lms_models::library::progressing::update_automatic_completion_status_and_grant_if_eligible;
use headless_lms_models::library::user_exercise_state_updater::update_user_exercise_state;
use headless_lms_models::teacher_grading_decisions::{self, TeacherDecisionType};
use headless_lms_models::test_helper::*;
use headless_lms_models::user_exercise_states::UserExerciseState;
use headless_lms_models::{
    PKeyPolicy, chapters, courses, exercise_language_groups, exercises, page_language_groups,
    pages, user_exercise_slide_states, user_exercise_states,
};

use super::*;
use crate::protocol::ags::{ActivityProgress, GradingProgress};

#[derive(Clone, Copy)]
struct Content {
    course: Uuid,
    instance: Uuid,
    chapter: Uuid,
    page: Uuid,
    exercise: Uuid,
    slide: Uuid,
}

/// A course with one exercise worth 10 points.
macro_rules! insert_content {
    ($tx:ident, $user:ident, $org:ident) => {{
        insert_data!(tx: $tx, user: $user, org: $org; course: course, instance: instance, course_module: course_module, chapter: chapter, page: page, exercise: exercise, slide: slide, task: _task);
        set_maximum($tx.as_mut(), exercise, 10).await;
        Content { course, instance: instance.id, chapter, page, exercise, slide }
    }};
}

async fn set_maximum(tx: &mut PgConnection, exercise: Uuid, maximum: i32) {
    exercises::edit_for_testing(tx, exercise, |it| it.score_maximum = maximum)
        .await
        .unwrap();
}

/// Another exercise on the same page.
async fn add_exercise(tx: &mut PgConnection, content: &Content, maximum: i32) -> Uuid {
    let id = exercises::insert(
        tx,
        PKeyPolicy::Generate,
        content.course,
        "",
        content.page,
        content.chapter,
        1,
    )
    .await
    .unwrap();
    set_maximum(tx, id, maximum).await;
    id
}

/// Makes `translation` a language version of `original`: the course, the page and the exercise.
async fn make_translation(
    tx: &mut PgConnection,
    original: &Content,
    translation: &Content,
    language: &str,
) {
    make_language_version(tx, original.course, translation.course, language).await;
    let exercise_group = exercises::get_by_id(tx, original.exercise)
        .await
        .unwrap()
        .exercise_language_group_id;
    exercises::edit_for_testing(tx, translation.exercise, |it| {
        it.exercise_language_group_id = exercise_group;
    })
    .await
    .unwrap();
    make_same_page(tx, original.page, translation.page).await;
}

async fn make_same_page(tx: &mut PgConnection, original: Uuid, translation: Uuid) {
    let page_group = pages::get_page(tx, original)
        .await
        .unwrap()
        .page_language_group_id;
    pages::edit_for_testing(tx, translation, |it| it.page_language_group_id = page_group)
        .await
        .unwrap();
}

async fn study_in(tx: &mut PgConnection, user_id: Uuid, content: &Content) {
    course_instance_enrollments::insert_enrollment_and_set_as_current(
        tx,
        NewCourseInstanceEnrollment {
            user_id,
            course_id: content.course,
            course_instance_id: content.instance,
        },
    )
    .await
    .unwrap();
}

/// Answers the exercise and lets the updater write what it is worth.
async fn answer(
    tx: &mut PgConnection,
    user: Uuid,
    content: &Content,
    points: Option<f32>,
    progress: StateGradingProgress,
) -> UserExerciseState {
    user_exercise_states::upsert_selected_exercise_slide_id(
        tx,
        user,
        content.exercise,
        Some(content.course),
        None,
        Some(content.slide),
    )
    .await
    .unwrap();
    let state = user_exercise_states::get_or_create_user_exercise_state(
        tx,
        user,
        content.exercise,
        Some(content.course),
        None,
    )
    .await
    .unwrap();
    let slide_state =
        user_exercise_slide_states::get_or_insert_by_unique_index(tx, state.id, content.slide)
            .await
            .unwrap();
    user_exercise_slide_states::update(tx, slide_state.id, points, progress)
        .await
        .unwrap();
    update_user_exercise_state(tx, state.id).await.unwrap()
}

async fn graded(tx: &mut PgConnection, user: Uuid, content: &Content, points: f32) -> Uuid {
    answer(
        tx,
        user,
        content,
        Some(points),
        StateGradingProgress::FullyGraded,
    )
    .await
    .id
}

fn minutes_ago(minutes: i64) -> DateTime<Utc> {
    Utc::now() - TimeDelta::minutes(minutes)
}

/// A state with points that was made this many minutes ago and not changed since.
async fn insert_points(
    tx: &mut PgConnection,
    user: Uuid,
    content: &Content,
    points: f32,
    age: i64,
) -> Uuid {
    user_exercise_states::insert_graded_for_testing(
        tx,
        user,
        content.exercise,
        content.course,
        points,
        minutes_ago(age),
    )
    .await
    .unwrap()
}

/// A submission of this many minutes ago.
async fn submit(tx: &mut PgConnection, user: Uuid, content: &Content, age: i64) -> Uuid {
    let submission = NewExerciseSlideSubmission {
        exercise_slide_id: content.slide,
        course_id: Some(content.course),
        exam_id: None,
        user_id: user,
        exercise_id: content.exercise,
        user_points_update_strategy: UserPointsUpdateStrategy::CanAddPointsAndCanRemovePoints,
    };
    let id = exercise_slide_submissions::insert_exercise_slide_submission(tx, submission)
        .await
        .unwrap()
        .id;
    exercise_slide_submissions::set_created_at_for_testing(tx, id, minutes_ago(age))
        .await
        .unwrap();
    id
}

async fn remove_state(tx: &mut PgConnection, user: Uuid, content: &Content) {
    let exercise = exercises::get_by_id(tx, content.exercise).await.unwrap();
    let state = user_exercise_states::get_users_current_by_exercise(tx, user, &exercise)
        .await
        .unwrap();
    user_exercise_states::delete_for_testing(tx, state.id)
        .await
        .unwrap();
}

async fn decide(tx: &mut PgConnection, state: Uuid, exercise: Uuid, points: f32) {
    teacher_grading_decisions::upsert_by_state_id_and_exercise_id(
        tx,
        state,
        exercise,
        TeacherDecisionType::CustomPoints,
        points,
        None,
        None,
        false,
    )
    .await
    .unwrap();
    user_exercise_states::recalculate_by_id_and_exercise_id(tx, state, exercise)
        .await
        .unwrap();
}

/// The targets of the course, chapter, page and exercise, in this order.
async fn targets_of(tx: &mut PgConnection, content: &Content) -> [CourseContent; 4] {
    let language_group = courses::get_course_language_group_id(tx, content.course)
        .await
        .unwrap();
    let exercise = exercises::get_by_id(tx, content.exercise).await.unwrap();
    [
        CourseContent::Course { language_group },
        CourseContent::Chapter(content.chapter),
        CourseContent::Page(content.page),
        CourseContent::Exercise {
            exercise_language_group: exercise.exercise_language_group_id.unwrap(),
        },
    ]
}

async fn score_of(
    tx: &mut PgConnection,
    target: CourseContent,
    user: Uuid,
) -> Option<LearnerScore> {
    score_in(tx, target, LtiReportMode::Points, user).await
}

async fn score_in(
    tx: &mut PgConnection,
    target: CourseContent,
    report_mode: LtiReportMode,
    user: Uuid,
) -> Option<LearnerScore> {
    match score(tx, target, report_mode, user).await.unwrap() {
        ScoreOutcome::Send(score) | ScoreOutcome::KeepOr(score) => Some(score),
        ScoreOutcome::Nothing => None,
        ScoreOutcome::Hold { until: _ } => panic!("course content is never held"),
    }
}

fn given(score: LearnerScore) -> Option<f64> {
    score.points.map(|points| points.given)
}

/// The points given and the maximum of each target; `None` where there is nothing to send.
async fn points_by_target(
    tx: &mut PgConnection,
    content: &Content,
    user: Uuid,
) -> [Option<(Option<f64>, f64)>; 4] {
    let mut points = [None; 4];
    for (points, target) in points.iter_mut().zip(targets_of(tx, content).await) {
        *points = score_of(tx, target, user)
            .await
            .map(|score| score.points.unwrap())
            .map(|points| (Some(points.given), points.maximum));
    }
    points
}

/// A new platform's link that the user has opened.
async fn open_link(tx: &mut PgConnection, user: Uuid, target: CourseContent) -> Uuid {
    let registration = insert_lti_platform_registration(tx).await.id;
    insert_opened_lti_platform_link(tx, registration, target.into(), &[user]).await
}

/// Which of the links have been noted since the last call, for someone or for everyone.
async fn noted<const N: usize>(tx: &mut PgConnection, links: [Uuid; N]) -> [bool; N] {
    let notes = take_lti_notes(tx, |note| {
        links.contains(&note.lti_platform_resource_link_id)
    })
    .await;
    links.map(|link| {
        notes
            .iter()
            .any(|note| note.lti_platform_resource_link_id == link)
    })
}

#[tokio::test]
async fn an_exercise_of_an_exam_never_counts_for_course_content() {
    insert_data!(:tx, :user, :org);
    let content = insert_content!(tx, user, org);
    let question = add_exercise(tx.as_mut(), &content, 20).await;
    let exam = insert_lti_test_exam(tx.as_mut(), org).await;
    // It keeps its chapter and page.
    exercises::move_to_exam_for_tests(tx.as_mut(), question, exam)
        .await
        .unwrap();
    study_in(tx.as_mut(), user, &content).await;
    graded(tx.as_mut(), user, &content, 6.0).await;
    assert_eq!(
        points_by_target(tx.as_mut(), &content, user).await,
        [Some((Some(6.0), 10.0)); 4]
    );
}

#[tokio::test]
async fn each_kind_of_target_sums_its_own_exercises() {
    insert_data!(:tx, :user, :org);
    let content = insert_content!(tx, user, org);
    let more = add_exercise(tx.as_mut(), &content, 20).await;
    study_in(tx.as_mut(), user, &content).await;
    assert_eq!(
        points_by_target(tx.as_mut(), &content, user).await,
        [None; 4]
    );

    // Opening an exercise is not an answer.
    for exercise in [content.exercise, more] {
        user_exercise_states::get_or_create_user_exercise_state(
            tx.as_mut(),
            user,
            exercise,
            Some(content.course),
            None,
        )
        .await
        .unwrap();
    }
    assert_eq!(
        points_by_target(tx.as_mut(), &content, user).await,
        [None; 4]
    );

    graded(tx.as_mut(), user, &content, 7.33).await;
    let all = Some((Some(7.33), 30.0));
    assert_eq!(
        points_by_target(tx.as_mut(), &content, user).await,
        [all, all, all, Some((Some(7.33), 10.0))]
    );
    let [course, .., exercise] = targets_of(tx.as_mut(), &content).await;
    let course = score_of(tx.as_mut(), course, user).await.unwrap();
    assert_eq!(course.activity_progress, ActivityProgress::InProgress);
    // Some platforms drop the points of a score that is not fully graded.
    assert_eq!(course.grading_progress, GradingProgress::FullyGraded);
    let exercise = score_of(tx.as_mut(), exercise, user).await.unwrap();
    assert_eq!(exercise.activity_progress, ActivityProgress::Completed);

    // A deleted exercise and one outside chapters do not count for the course.
    LtiToolChange::DeleteExercise(more)
        .apply(tx.as_mut())
        .await
        .unwrap();
    let own = Some((Some(7.33), 10.0));
    assert_eq!(
        points_by_target(tx.as_mut(), &content, user).await,
        [own; 4]
    );

    // Neither does a draft course differ, nor can an exercise worth nothing be sent.
    LtiToolChange::MakeCourseDraft(content.course)
        .apply(tx.as_mut())
        .await
        .unwrap();
    assert_eq!(
        points_by_target(tx.as_mut(), &content, user).await,
        [own; 4]
    );
    set_maximum(tx.as_mut(), content.exercise, 0).await;
    assert_eq!(
        points_by_target(tx.as_mut(), &content, user).await,
        [None; 4]
    );
}

#[tokio::test]
async fn an_answer_without_points_yet_carries_none() {
    insert_data!(:tx, :user, :org);
    let content = insert_content!(tx, user, org);
    study_in(tx.as_mut(), user, &content).await;
    answer(
        tx.as_mut(),
        user,
        &content,
        None,
        StateGradingProgress::PendingManual,
    )
    .await;
    for target in targets_of(tx.as_mut(), &content).await {
        let score = score_of(tx.as_mut(), target, user).await.unwrap();
        assert_eq!(score.points, None);
        assert_eq!(score.grading_progress, GradingProgress::PendingManual);
    }
}

#[tokio::test]
async fn points_set_by_a_teacher_override_the_automatic_ones() {
    insert_data!(:tx, :user, :org);
    let content = insert_content!(tx, user, org);
    study_in(tx.as_mut(), user, &content).await;
    let targets = targets_of(tx.as_mut(), &content).await;
    let links = link_all(tx.as_mut(), &[user], targets).await;
    let state = graded(tx.as_mut(), user, &content, 6.0).await;
    assert_eq!(noted(tx.as_mut(), links).await, [true; 4]);
    for points in [2.0, 9.0] {
        decide(tx.as_mut(), state, content.exercise, points).await;
        let expected = Some((Some(f64::from(points)), 10.0));
        assert_eq!(
            points_by_target(tx.as_mut(), &content, user).await,
            [expected; 4]
        );
        assert_eq!(noted(tx.as_mut(), links).await, [true; 4]);
    }
    // The automatic points stay overridden.
    graded(tx.as_mut(), user, &content, 1.0).await;
    let expected = Some((Some(9.0), 10.0));
    assert_eq!(
        points_by_target(tx.as_mut(), &content, user).await,
        [expected; 4]
    );
}

#[tokio::test]
async fn points_set_by_a_teacher_override_a_tools_score() {
    insert_data!(:tx, :user, :org);
    let content = insert_content!(tx, user, org);
    study_in(tx.as_mut(), user, &content).await;
    use_lti_tool_in_exercise(tx.as_mut(), content.exercise).await;
    let exercise = exercises::get_by_id(tx.as_mut(), content.exercise)
        .await
        .unwrap();
    // The tool sends another score after the teacher has given 3 points.
    for (fraction, expected) in [(0.7, 7.0), (1.0, 3.0)] {
        lock_state_for_external_score(tx.as_mut(), &exercise, user)
            .await
            .unwrap();
        let score = ExternalScore {
            fraction: Some(fraction),
            comment: None,
            raw: serde_json::json!({}),
        };
        let outcome = apply_external_score(tx.as_mut(), &exercise, user, &score)
            .await
            .unwrap();
        let ExternalScoreOutcome::Recorded(state) = outcome else {
            panic!("the score was not recorded");
        };
        assert_eq!(
            points_by_target(tx.as_mut(), &content, user).await,
            [Some((Some(expected), 10.0)); 4]
        );
        decide(tx.as_mut(), state.id, content.exercise, 3.0).await;
        assert_eq!(
            points_by_target(tx.as_mut(), &content, user).await,
            [Some((Some(3.0), 10.0)); 4]
        );
    }
}

#[tokio::test]
async fn points_from_a_teacher_alone_complete_only_an_lti_exercise() {
    insert_data!(:tx, :user, :org);
    let content = insert_content!(tx, user, org);
    study_in(tx.as_mut(), user, &content).await;
    let [.., exercise] = targets_of(tx.as_mut(), &content).await;
    let state = user_exercise_states::get_or_create_user_exercise_state(
        tx.as_mut(),
        user,
        content.exercise,
        Some(content.course),
        None,
    )
    .await
    .unwrap()
    .id;
    for (uses_lti_tool, points, progress) in [
        (false, 3.0, ActivityProgress::InProgress),
        (true, 4.0, ActivityProgress::Completed),
    ] {
        exercises::edit_for_testing(tx.as_mut(), content.exercise, |it| {
            it.uses_lti_tool = uses_lti_tool;
        })
        .await
        .unwrap();
        decide(tx.as_mut(), state, content.exercise, points).await;
        let score = score_of(tx.as_mut(), exercise, user).await.unwrap();
        assert_eq!(given(score), Some(f64::from(points)));
        assert_eq!(score.grading_progress, GradingProgress::FullyGraded);
        assert_eq!(score.activity_progress, progress);
    }
}

#[tokio::test]
async fn an_update_that_changes_nothing_notes_nothing() {
    insert_data!(:tx, :user, :org);
    let content = insert_content!(tx, user, org);
    study_in(tx.as_mut(), user, &content).await;
    let [target, ..] = targets_of(tx.as_mut(), &content).await;
    graded(tx.as_mut(), user, &content, 6.0).await;
    let link = open_link(tx.as_mut(), user, target).await;
    graded(tx.as_mut(), user, &content, 6.0).await;
    assert_eq!(noted(tx.as_mut(), [link]).await, [false]);
}

#[tokio::test]
async fn every_score_follows_the_language_version() {
    insert_data!(:tx, :user, :org);
    let english = insert_content!(tx, user, org);
    let finnish = insert_content!(tx, user, org);
    make_translation(tx.as_mut(), &english, &finnish, "fi").await;
    set_maximum(tx.as_mut(), finnish.exercise, 20).await;
    let targets = targets_of(tx.as_mut(), &english).await;
    let links = link_all(tx.as_mut(), &[user], targets).await;
    study_in(tx.as_mut(), user, &english).await;
    graded(tx.as_mut(), user, &english, 6.0).await;
    assert_eq!(noted(tx.as_mut(), links).await, [true; 4]);
    let in_english = Some((Some(6.0), 10.0));
    assert_eq!(
        points_by_target(tx.as_mut(), &english, user).await,
        [in_english; 4]
    );

    study_in(tx.as_mut(), user, &finnish).await;
    // Nothing is started in Finnish yet.
    assert_eq!(
        points_by_target(tx.as_mut(), &english, user).await,
        [in_english; 4]
    );
    graded(tx.as_mut(), user, &finnish, 15.0).await;
    let in_finnish = Some((Some(15.0), 20.0));
    assert_eq!(
        points_by_target(tx.as_mut(), &english, user).await,
        [in_finnish; 4]
    );
    // The answer in Finnish reached the links that name the English chapter and page too.
    assert_eq!(noted(tx.as_mut(), links).await, [true; 4]);

    // Without a counterpart in the current version, the points earned in the other one stand.
    LtiToolChange::DeleteExercise(finnish.exercise)
        .apply(tx.as_mut())
        .await
        .unwrap();
    assert_eq!(
        points_by_target(tx.as_mut(), &english, user).await,
        [in_english; 4]
    );
}

#[tokio::test]
async fn switching_the_language_keeps_the_grade_until_every_version_is_reset() {
    insert_data!(:tx, :user, :org);
    let english = insert_content!(tx, user, org);
    let finnish = insert_content!(tx, user, org);
    let swedish = insert_content!(tx, user, org);
    make_translation(tx.as_mut(), &english, &finnish, "fi").await;
    make_translation(tx.as_mut(), &english, &swedish, "sv").await;
    study_in(tx.as_mut(), user, &english).await;
    let state = graded(tx.as_mut(), user, &english, 10.0).await;
    let full = [Some((Some(10.0), 10.0)); 4];

    study_in(tx.as_mut(), user, &finnish).await;
    // Looking at the exercise is not an answer.
    user_exercise_states::get_or_create_user_exercise_state(
        tx.as_mut(),
        user,
        finnish.exercise,
        Some(finnish.course),
        None,
    )
    .await
    .unwrap();
    assert_eq!(points_by_target(tx.as_mut(), &english, user).await, full);

    decide(tx.as_mut(), state, english.exercise, 9.0).await;
    assert_eq!(
        points_by_target(tx.as_mut(), &english, user).await,
        [Some((Some(9.0), 10.0)); 4],
        "after a regrade"
    );

    // With points in two other versions, the one last worked in counts.
    insert_points(tx.as_mut(), user, &swedish, 4.0, 60).await;
    submit(tx.as_mut(), user, &swedish, 0).await;
    let in_swedish = Some((Some(4.0), 10.0));
    assert_eq!(
        points_by_target(tx.as_mut(), &english, user).await,
        [in_swedish; 4]
    );

    for (content, expected) in [(&swedish, Some((Some(9.0), 10.0))), (&english, None)] {
        remove_state(tx.as_mut(), user, content).await;
        assert_eq!(
            points_by_target(tx.as_mut(), &english, user).await,
            [expected; 4]
        );
    }
}

#[tokio::test]
async fn regrading_another_version_does_not_move_the_score() {
    insert_data!(:tx, :user, :org);
    let english = insert_content!(tx, user, org);
    let finnish = insert_content!(tx, user, org);
    make_translation(tx.as_mut(), &english, &finnish, "fi").await;
    let state = graded(tx.as_mut(), user, &english, 10.0).await;
    study_in(tx.as_mut(), user, &finnish).await;
    insert_points(tx.as_mut(), user, &finnish, 4.0, 60).await;

    decide(tx.as_mut(), state, english.exercise, 9.0).await;

    let in_finnish = Some((Some(4.0), 10.0));
    for named in [&english, &finnish] {
        assert_eq!(
            points_by_target(tx.as_mut(), named, user).await,
            [in_finnish; 4]
        );
    }
}

/// The learner has nothing in the version they study in, or studies in none.
#[tokio::test]
async fn only_the_learners_own_work_decides_between_other_versions() {
    for (has_settings, is_submitted) in [(true, true), (true, false), (false, true), (false, false)]
    {
        let case = format!("settings {has_settings}, submitted {is_submitted}");
        insert_data!(:tx, :user, :org);
        let english = insert_content!(tx, user, org);
        let finnish = insert_content!(tx, user, org);
        let swedish = insert_content!(tx, user, org);
        make_translation(tx.as_mut(), &english, &finnish, "fi").await;
        make_translation(tx.as_mut(), &english, &swedish, "sv").await;
        if has_settings {
            study_in(tx.as_mut(), user, &swedish).await;
        }
        // Teachers gave the points, first in English. The answers came in that order too.
        let in_english = insert_points(tx.as_mut(), user, &english, 7.0, 120).await;
        let in_finnish = insert_points(tx.as_mut(), user, &finnish, 4.0, 60).await;
        if is_submitted {
            submit(tx.as_mut(), user, &english, 110).await;
            submit(tx.as_mut(), user, &finnish, 50).await;
        }
        let expect = |points| [Some((Some(points), 10.0)); 4];
        assert_eq!(
            points_by_target(tx.as_mut(), &english, user).await,
            expect(4.0),
            "{case}"
        );

        decide(tx.as_mut(), in_english, english.exercise, 8.0).await;
        assert_eq!(
            points_by_target(tx.as_mut(), &english, user).await,
            expect(4.0),
            "{case}, English regraded"
        );
        decide(tx.as_mut(), in_finnish, finnish.exercise, 5.0).await;
        assert_eq!(
            points_by_target(tx.as_mut(), &english, user).await,
            expect(5.0),
            "{case}, Finnish regraded"
        );

        let newest = submit(tx.as_mut(), user, &english, 0).await;
        assert_eq!(
            points_by_target(tx.as_mut(), &english, user).await,
            expect(8.0),
            "{case}, answered in English"
        );
        exercise_slide_submissions::delete_by_id(tx.as_mut(), newest)
            .await
            .unwrap();
        assert_eq!(
            points_by_target(tx.as_mut(), &english, user).await,
            expect(5.0),
            "{case}, that answer deleted"
        );
    }
}

#[tokio::test]
async fn a_chapter_or_page_without_a_counterpart_counts_in_the_version_it_names() {
    insert_data!(:tx, :user, :org);
    let english = insert_content!(tx, user, org);
    let finnish = insert_content!(tx, user, org);
    // Not the same page in Finnish.
    let page_group = pages::get_page(tx.as_mut(), finnish.page)
        .await
        .unwrap()
        .page_language_group_id;
    make_translation(tx.as_mut(), &english, &finnish, "fi").await;
    pages::edit_for_testing(tx.as_mut(), finnish.page, |it| {
        it.page_language_group_id = page_group;
    })
    .await
    .unwrap();

    study_in(tx.as_mut(), user, &finnish).await;
    graded(tx.as_mut(), user, &finnish, 4.0).await;
    let [_, of_chapter, of_page, _] = points_by_target(tx.as_mut(), &english, user).await;
    assert_eq!([of_chapter, of_page], [None; 2]);

    graded(tx.as_mut(), user, &english, 6.0).await;
    let in_english = Some((Some(6.0), 10.0));
    let in_finnish = Some((Some(4.0), 10.0));
    assert_eq!(
        points_by_target(tx.as_mut(), &english, user).await,
        [in_finnish, in_english, in_english, in_finnish]
    );
}

#[tokio::test]
async fn work_only_in_the_learners_own_version_counts_for_links_that_name_another() {
    insert_data!(:tx, :user, :org);
    let english = insert_content!(tx, user, org);
    let finnish = insert_content!(tx, user, org);
    make_translation(tx.as_mut(), &english, &finnish, "fi").await;
    set_maximum(tx.as_mut(), finnish.exercise, 20).await;
    let [_, chapter, page, _] = targets_of(tx.as_mut(), &english).await;
    let links = [
        open_link(tx.as_mut(), user, chapter).await,
        open_link(tx.as_mut(), user, page).await,
    ];
    study_in(tx.as_mut(), user, &finnish).await;
    graded(tx.as_mut(), user, &finnish, 15.0).await;

    assert_eq!(noted(tx.as_mut(), links).await, [true; 2]);
    let [_, of_chapter, of_page, _] = points_by_target(tx.as_mut(), &english, user).await;
    assert_eq!([of_chapter, of_page], [Some((Some(15.0), 20.0)); 2]);
}

#[tokio::test]
async fn a_page_that_is_no_front_page_matches_no_chapter() {
    insert_data!(:tx, :user, :org);
    let english = insert_content!(tx, user, org);
    let finnish = insert_content!(tx, user, org);
    make_translation(tx.as_mut(), &english, &finnish, "fi").await;
    chapters::edit_for_testing(tx.as_mut(), finnish.chapter, |it| it.front_page_id = None)
        .await
        .unwrap();

    graded(tx.as_mut(), user, &english, 6.0).await;
    study_in(tx.as_mut(), user, &finnish).await;
    graded(tx.as_mut(), user, &finnish, 4.0).await;
    let in_finnish = Some((Some(4.0), 10.0));
    assert_eq!(
        points_by_target(tx.as_mut(), &english, user).await,
        [in_finnish, Some((Some(6.0), 10.0)), in_finnish, in_finnish]
    );
}

#[tokio::test]
async fn of_two_counterparts_in_one_course_the_oldest_counts() {
    insert_data!(:tx, :user, :org);
    let english = insert_content!(tx, user, org);
    let finnish = insert_content!(tx, user, org);
    let twin = insert_content!(tx, user, org);
    make_translation(tx.as_mut(), &english, &finnish, "fi").await;
    make_same_page(tx.as_mut(), english.page, twin.page).await;
    // Moves the twin into the Finnish course as another chapter.
    pages::edit_for_testing(tx.as_mut(), twin.page, |it| {
        it.course_id = Some(finnish.course);
        it.url_path = "/twin".to_string();
    })
    .await
    .unwrap();
    let module = chapters::get_chapter(tx.as_mut(), finnish.chapter)
        .await
        .unwrap()
        .course_module_id;
    chapters::edit_for_testing(tx.as_mut(), twin.chapter, |it| {
        it.course_id = finnish.course;
        it.chapter_number = 2;
        it.course_module_id = module;
    })
    .await
    .unwrap();
    exercises::edit_for_testing(tx.as_mut(), twin.exercise, |it| {
        it.course_id = Some(finnish.course);
    })
    .await
    .unwrap();
    let twin = Content {
        course: finnish.course,
        instance: finnish.instance,
        ..twin
    };
    study_in(tx.as_mut(), user, &finnish).await;
    graded(tx.as_mut(), user, &finnish, 4.0).await;
    graded(tx.as_mut(), user, &twin, 7.0).await;

    for (oldest, other, points) in [(&finnish, &twin, 4.0), (&twin, &finnish, 7.0)] {
        for (content, days) in [(oldest, 2), (other, 1)] {
            let created_at = Utc::now() - TimeDelta::days(days);
            chapters::edit_for_testing(tx.as_mut(), content.chapter, |it| {
                it.created_at = created_at;
            })
            .await
            .unwrap();
            pages::edit_for_testing(tx.as_mut(), content.page, |it| it.created_at = created_at)
                .await
                .unwrap();
        }
        let [_, of_chapter, of_page, _] = points_by_target(tx.as_mut(), &english, user).await;
        assert_eq!([of_chapter, of_page], [Some((Some(points), 10.0)); 2]);
    }
}

#[tokio::test]
async fn a_reset_leaves_nothing_to_send() {
    insert_data!(:tx, :user, :org);
    let content = insert_content!(tx, user, org);
    study_in(tx.as_mut(), user, &content).await;
    graded(tx.as_mut(), user, &content, 6.0).await;
    remove_state(tx.as_mut(), user, &content).await;
    assert_eq!(
        points_by_target(tx.as_mut(), &content, user).await,
        [None; 4]
    );
}

/// The course's completion and grade as sent, given and maximum.
async fn results(tx: &mut PgConnection, content: &Content, user: Uuid) -> [Option<(f64, f64)>; 2] {
    let [course, ..] = targets_of(tx, content).await;
    let mut results = [None; 2];
    for (result, mode) in results
        .iter_mut()
        .zip([LtiReportMode::Completion, LtiReportMode::Grade])
    {
        *result = score_in(tx, course, mode, user)
            .await
            .and_then(|score| score.points)
            .map(|points| (points.given, points.maximum));
    }
    results
}

async fn complete(
    tx: &mut PgConnection,
    user_id: Uuid,
    course_id: Uuid,
    course_module_id: Uuid,
    grade: Option<i32>,
) -> Uuid {
    let completion = NewCourseModuleCompletion {
        course_id,
        course_module_id,
        user_id,
        completion_date: Utc::now(),
        completion_registration_attempt_date: None,
        completion_language: "en".to_string(),
        eligible_for_ects: true,
        email: "student@example.com".to_string(),
        grade,
        passed: grade != Some(0),
    };
    let id = course_module_completions::insert(
        tx,
        PKeyPolicy::Generate,
        &completion,
        CourseModuleCompletionGranter::Automatic,
    )
    .await
    .unwrap()
    .id;
    course_module_completions::update_prerequisite_modules_completed(tx, id, true)
        .await
        .unwrap();
    id
}

/// Completes the course's default module.
async fn complete_course(
    tx: &mut PgConnection,
    user: Uuid,
    content: &Content,
    grade: Option<i32>,
) -> Uuid {
    let module = course_modules::get_default_by_course_id(tx, content.course)
        .await
        .unwrap();
    complete(tx, user, content.course, module.id, grade).await
}

#[tokio::test]
async fn a_course_without_a_completion_reports_only_that_it_is_started() {
    insert_data!(:tx, :user, :org);
    let content = insert_content!(tx, user, org);
    study_in(tx.as_mut(), user, &content).await;
    let [course, ..] = targets_of(tx.as_mut(), &content).await;
    let mode = LtiReportMode::Completion;
    assert_eq!(score_in(tx.as_mut(), course, mode, user).await, None);
    graded(tx.as_mut(), user, &content, 10.0).await;
    let score = score_in(tx.as_mut(), course, mode, user).await.unwrap();
    assert_eq!(score.points, None);
    assert_eq!(score.activity_progress, ActivityProgress::InProgress);
}

/// Only a suspicion of cheating is reviewed, so a difference would tell the platform about it.
#[tokio::test]
async fn a_completion_under_review_looks_like_a_course_in_progress() {
    insert_data!(:tx, :user, :org);
    insert_data!(tx: tx; user: reviewed);
    insert_data!(tx: tx; user: waiting);
    let content = insert_content!(tx, user, org);
    for learner in [user, reviewed, waiting] {
        graded(tx.as_mut(), learner, &content, 10.0).await;
    }
    let completion = complete_course(tx.as_mut(), reviewed, &content, Some(4)).await;
    course_module_completions::update_needs_to_be_reviewed(tx.as_mut(), completion, true)
        .await
        .unwrap();
    let completion = complete_course(tx.as_mut(), waiting, &content, Some(4)).await;
    course_module_completions::update_prerequisite_modules_completed(
        tx.as_mut(),
        completion,
        false,
    )
    .await
    .unwrap();
    let [course, ..] = targets_of(tx.as_mut(), &content).await;
    for mode in [LtiReportMode::Completion, LtiReportMode::Grade] {
        let in_progress = score_in(tx.as_mut(), course, mode, user).await.unwrap();
        assert_eq!(in_progress.points, None);
        assert_eq!(in_progress.activity_progress, ActivityProgress::InProgress);
        for learner in [reviewed, waiting] {
            let score = score_in(tx.as_mut(), course, mode, learner).await;
            assert_eq!(score.as_ref(), Some(&in_progress));
        }
    }
}

#[tokio::test]
async fn only_the_default_module_stands_for_the_course() {
    insert_data!(:tx, :user, :org);
    let content = insert_content!(tx, user, org);
    let new_module = NewCourseModule::new(content.course, Some("Extra".to_string()), 1);
    let extra = course_modules::insert(tx.as_mut(), PKeyPolicy::Generate, &new_module)
        .await
        .unwrap();
    complete(tx.as_mut(), user, content.course, extra.id, Some(5)).await;
    assert_eq!(results(tx.as_mut(), &content, user).await, [None; 2]);
    complete_course(tx.as_mut(), user, &content, Some(2)).await;
    assert_eq!(
        results(tx.as_mut(), &content, user).await,
        [Some((1.0, 1.0)), Some((2.0, 5.0))]
    );
}

#[tokio::test]
async fn finishing_the_last_extra_module_sends_the_pass() {
    insert_data!(:tx, :user, :org);
    let content = insert_content!(tx, user, org);
    courses::update_course_base_module_completion_count_requirement(tx.as_mut(), content.course, 1)
        .await
        .unwrap();
    // A completion follows an answer, and the check for cheating reads its points.
    graded(tx.as_mut(), user, &content, 1.0).await;
    let completion = complete_course(tx.as_mut(), user, &content, Some(2)).await;
    course_module_completions::update_prerequisite_modules_completed(
        tx.as_mut(),
        completion,
        false,
    )
    .await
    .unwrap();
    let targets = targets_of(tx.as_mut(), &content).await;
    let links = link_all(tx.as_mut(), &[user], targets).await;
    let new_module = NewCourseModule::new(content.course, Some("Extra".to_string()), 1);
    let extra = course_modules::insert(tx.as_mut(), PKeyPolicy::Generate, &new_module)
        .await
        .unwrap();
    complete(tx.as_mut(), user, content.course, extra.id, None).await;
    assert_eq!(results(tx.as_mut(), &content, user).await, [None; 2]);
    assert_eq!(noted(tx.as_mut(), links).await, [false; 4]);

    update_automatic_completion_status_and_grant_if_eligible(tx.as_mut(), &extra, user)
        .await
        .unwrap();

    assert_eq!(
        results(tx.as_mut(), &content, user).await,
        [Some((1.0, 1.0)), Some((2.0, 5.0))]
    );
    assert_eq!(noted(tx.as_mut(), links).await, [true, false, false, false]);
}

#[tokio::test]
async fn a_pass_stays_when_the_learner_goes_on_in_another_language() {
    insert_data!(:tx, :user, :org);
    let english = insert_content!(tx, user, org);
    let finnish = insert_content!(tx, user, org);
    make_translation(tx.as_mut(), &english, &finnish, "fi").await;
    complete_course(tx.as_mut(), user, &english, Some(3)).await;
    let passed = [Some((1.0, 1.0)), Some((3.0, 5.0))];
    study_in(tx.as_mut(), user, &finnish).await;
    graded(tx.as_mut(), user, &finnish, 1.0).await;
    assert_eq!(results(tx.as_mut(), &english, user).await, passed);

    let in_finnish = complete_course(tx.as_mut(), user, &finnish, Some(5)).await;
    course_module_completions::update_needs_to_be_reviewed(tx.as_mut(), in_finnish, true)
        .await
        .unwrap();
    assert_eq!(
        results(tx.as_mut(), &english, user).await,
        passed,
        "while the other one is reviewed"
    );

    snapshot_and_fail_completions(tx.as_mut(), finnish.course, user)
        .await
        .unwrap();
    assert_eq!(
        results(tx.as_mut(), &english, user).await,
        [Some((0.0, 1.0)), Some((0.0, 5.0))],
        "after cheating was confirmed"
    );

    restore_and_clear_for_user_course(tx.as_mut(), finnish.course, user)
        .await
        .unwrap();
    assert_eq!(
        results(tx.as_mut(), &english, user).await,
        passed,
        "after the case was dismissed"
    );
}

/// A platform link to each of the targets, opened by each of the users. The link ids.
async fn link_all(tx: &mut PgConnection, users: &[Uuid], targets: [CourseContent; 4]) -> [Uuid; 4] {
    let registration = insert_lti_platform_registration(tx).await.id;
    let mut links = [Uuid::nil(); 4];
    for (link, target) in links.iter_mut().zip(targets) {
        *link = insert_opened_lti_platform_link(tx, registration, target.into(), users).await;
    }
    links
}

/// Makes the page of each the front page of its chapter, so that the chapters can match.
async fn make_front_pages(tx: &mut PgConnection, contents: [&Content; 2]) {
    for content in contents {
        chapters::set_front_page(tx, content.chapter, content.page)
            .await
            .unwrap();
    }
}

/// Joins the course to the language versions of `original`.
async fn join(tx: &mut PgConnection, user: Uuid, original: &Content, joined: &Content) {
    let language_group = courses::get_course_language_group_id(tx, original.course)
        .await
        .unwrap();
    let preview = membership::join_preview(tx, language_group, joined.course)
        .await
        .unwrap();
    let request = JoinLanguageVersionRequest {
        course_id: joined.course,
        expected_student_count: preview.expected_student_count,
    };
    membership::join_course(tx, language_group, user, &request)
        .await
        .unwrap();
}

/// Splits the course off from its other language versions.
async fn split(tx: &mut PgConnection, user: Uuid, content: &Content) {
    let language_group = courses::get_course_language_group_id(tx, content.course)
        .await
        .unwrap();
    let preview = membership::split_preview(tx, language_group, content.course)
        .await
        .unwrap();
    let request = SplitLanguageVersionRequest {
        course_id: content.course,
        expected_student_count: preview.expected_student_count,
    };
    membership::split_course(tx, language_group, user, &request)
        .await
        .unwrap();
}

#[tokio::test]
async fn joining_a_course_counts_its_work() {
    insert_data!(:tx, :user, :org);
    let original = insert_content!(tx, user, org);
    let joined = insert_content!(tx, user, org);
    courses::edit_for_testing(tx.as_mut(), joined.course, |it| {
        it.language_code = "fi".to_string();
    })
    .await
    .unwrap();
    graded(tx.as_mut(), user, &original, 6.0).await;
    graded(tx.as_mut(), user, &joined, 9.0).await;
    study_in(tx.as_mut(), user, &joined).await;
    let targets = targets_of(tx.as_mut(), &original).await;
    let links = link_all(tx.as_mut(), &[user], targets).await;
    let [course, ..] = targets;
    let before = score_of(tx.as_mut(), course, user).await.unwrap();
    assert_eq!(given(before), Some(6.0));

    join(tx.as_mut(), user, &original, &joined).await;

    let after = score_of(tx.as_mut(), course, user).await.unwrap();
    assert_eq!(given(after), Some(9.0));
    assert_eq!(noted(tx.as_mut(), links).await, [true; 4]);
}

#[tokio::test]
async fn splitting_a_course_off_leaves_the_work_of_the_others() {
    insert_data!(:tx, :user, :org);
    insert_data!(tx: tx; user: only_split);
    let original = insert_content!(tx, user, org);
    let translation = insert_content!(tx, user, org);
    make_translation(tx.as_mut(), &original, &translation, "fi").await;
    make_front_pages(tx.as_mut(), [&original, &translation]).await;
    graded(tx.as_mut(), user, &original, 6.0).await;
    graded(tx.as_mut(), user, &translation, 9.0).await;
    graded(tx.as_mut(), only_split, &translation, 4.0).await;
    study_in(tx.as_mut(), user, &translation).await;
    let targets = targets_of(tx.as_mut(), &original).await;
    let links = link_all(tx.as_mut(), &[user, only_split], targets).await;
    assert_eq!(
        points_by_target(tx.as_mut(), &original, user).await,
        [Some((Some(9.0), 10.0)); 4]
    );

    split(tx.as_mut(), user, &translation).await;

    assert_eq!(
        points_by_target(tx.as_mut(), &original, user).await,
        [Some((Some(6.0), 10.0)); 4]
    );
    assert_eq!(
        points_by_target(tx.as_mut(), &original, only_split).await,
        [None; 4]
    );
    // The split course's own chapter and page still cover the work.
    let [_, of_chapter, of_page, _] = points_by_target(tx.as_mut(), &translation, only_split).await;
    assert_eq!([of_chapter, of_page], [Some((Some(4.0), 10.0)); 2]);
    assert_eq!(noted(tx.as_mut(), links).await, [true; 4]);
}

#[tokio::test]
async fn joining_a_course_counts_its_completions() {
    insert_data!(:tx, :user, :org);
    let original = insert_content!(tx, user, org);
    let joined = insert_content!(tx, user, org);
    courses::edit_for_testing(tx.as_mut(), joined.course, |it| {
        it.language_code = "fi".to_string();
    })
    .await
    .unwrap();
    complete_course(tx.as_mut(), user, &joined, Some(4)).await;
    let targets = targets_of(tx.as_mut(), &original).await;
    let links = link_all(tx.as_mut(), &[user], targets).await;

    join(tx.as_mut(), user, &original, &joined).await;

    assert_eq!(
        results(tx.as_mut(), &original, user).await,
        [Some((1.0, 1.0)), Some((4.0, 5.0))]
    );
    assert_eq!(noted(tx.as_mut(), links).await, [true; 4]);
}

#[tokio::test]
async fn splitting_a_course_off_takes_its_completions_with_it() {
    insert_data!(:tx, :user, :org);
    insert_data!(tx: tx; user: still_completed);
    let original = insert_content!(tx, user, org);
    let translation = insert_content!(tx, user, org);
    make_translation(tx.as_mut(), &original, &translation, "fi").await;
    make_front_pages(tx.as_mut(), [&original, &translation]).await;
    for learner in [user, still_completed] {
        graded(tx.as_mut(), learner, &original, 6.0).await;
        graded(tx.as_mut(), learner, &translation, 9.0).await;
        complete_course(tx.as_mut(), learner, &translation, Some(4)).await;
    }
    complete_course(tx.as_mut(), still_completed, &original, Some(2)).await;
    let targets = targets_of(tx.as_mut(), &original).await;
    let links = link_all(tx.as_mut(), &[user, still_completed], targets).await;

    split(tx.as_mut(), user, &translation).await;

    assert_eq!(results(tx.as_mut(), &original, user).await, [None; 2]);
    assert_eq!(
        results(tx.as_mut(), &original, still_completed).await,
        [Some((1.0, 1.0)), Some((2.0, 5.0))]
    );
    assert_eq!(noted(tx.as_mut(), links).await, [true; 4]);
}

/// Makes `translation` a course of the original's language group, with nothing linked yet.
async fn add_language_version(tx: &mut PgConnection, original: &Content, translation: &Content) {
    let group = make_language_version(tx, original.course, translation.course, "fi").await;
    let page_group = page_language_groups::insert(tx, PKeyPolicy::Generate, group)
        .await
        .unwrap();
    pages::edit_for_testing(tx, translation.page, |it| {
        it.page_language_group_id = Some(page_group);
    })
    .await
    .unwrap();
    let exercise_group = exercise_language_groups::insert(tx, PKeyPolicy::Generate, group)
        .await
        .unwrap();
    exercises::edit_for_testing(tx, translation.exercise, |it| {
        it.exercise_language_group_id = Some(exercise_group);
    })
    .await
    .unwrap();
}

async fn change_links(
    tx: &mut PgConnection,
    kind: LinkedItemKind,
    content: &Content,
    actor: Uuid,
    change: CounterpartLinkChange,
) {
    let group = courses::get_course_language_group_id(tx, content.course)
        .await
        .unwrap();
    linking::apply_link_changes(tx, kind, group, actor, &[change])
        .await
        .unwrap();
}

#[tokio::test]
async fn linking_a_page_counts_the_work_of_its_counterpart() {
    insert_data!(:tx, :user, :org);
    let original = insert_content!(tx, user, org);
    let translation = insert_content!(tx, user, org);
    let elsewhere = insert_content!(tx, user, org);
    add_language_version(tx.as_mut(), &original, &translation).await;
    make_front_pages(tx.as_mut(), [&original, &translation]).await;
    graded(tx.as_mut(), user, &original, 6.0).await;
    graded(tx.as_mut(), user, &translation, 9.0).await;
    study_in(tx.as_mut(), user, &translation).await;
    let targets = targets_of(tx.as_mut(), &original).await;
    let links = link_all(tx.as_mut(), &[user], targets).await;
    let other_targets = targets_of(tx.as_mut(), &elsewhere).await;
    let other_links = link_all(tx.as_mut(), &[user], other_targets).await;
    let [_, chapter, page, exercise] = targets;
    for target in [chapter, page, exercise] {
        let score = score_of(tx.as_mut(), target, user).await.unwrap();
        assert_eq!(given(score), Some(6.0));
    }

    let ids = vec![original.page, translation.page];
    let link = CounterpartLinkChange::Link { ids };
    change_links(tx.as_mut(), LinkedItemKind::Page, &original, user, link).await;
    for target in [chapter, page] {
        let score = score_of(tx.as_mut(), target, user).await.unwrap();
        assert_eq!(given(score), Some(9.0));
    }
    assert_eq!(noted(tx.as_mut(), links).await, [true; 4]);
    assert_eq!(noted(tx.as_mut(), other_links).await, [false; 4]);
}

#[tokio::test]
async fn linking_an_exercise_counts_the_work_of_its_counterpart() {
    insert_data!(:tx, :user, :org);
    let original = insert_content!(tx, user, org);
    let translation = insert_content!(tx, user, org);
    add_language_version(tx.as_mut(), &original, &translation).await;
    graded(tx.as_mut(), user, &translation, 9.0).await;
    let [.., own] = targets_of(tx.as_mut(), &original).await;
    assert_eq!(score_of(tx.as_mut(), own, user).await, None);

    let ids = vec![original.exercise, translation.exercise];
    let link = CounterpartLinkChange::Link { ids };
    change_links(tx.as_mut(), LinkedItemKind::Exercise, &original, user, link).await;

    let [.., kept] = targets_of(tx.as_mut(), &original).await;
    let score = score_of(tx.as_mut(), kept, user).await.unwrap();
    assert_eq!(given(score), Some(9.0));
}

#[tokio::test]
async fn unlinking_a_page_leaves_the_work_in_the_original() {
    insert_data!(:tx, :user, :org);
    insert_data!(tx: tx; user: only_translation);
    let original = insert_content!(tx, user, org);
    let translation = insert_content!(tx, user, org);
    make_translation(tx.as_mut(), &original, &translation, "fi").await;
    make_front_pages(tx.as_mut(), [&original, &translation]).await;
    graded(tx.as_mut(), user, &original, 6.0).await;
    graded(tx.as_mut(), user, &translation, 9.0).await;
    graded(tx.as_mut(), only_translation, &translation, 4.0).await;
    study_in(tx.as_mut(), user, &translation).await;
    let targets = targets_of(tx.as_mut(), &original).await;
    let links = link_all(tx.as_mut(), &[user, only_translation], targets).await;

    let unlink = CounterpartLinkChange::Unlink {
        id: translation.page,
    };
    change_links(tx.as_mut(), LinkedItemKind::Page, &original, user, unlink).await;
    let left = Some((Some(6.0), 10.0));
    let [_, chapter, page, _] = points_by_target(tx.as_mut(), &original, user).await;
    assert_eq!([chapter, page], [left; 2]);
    let [_, chapter, page, _] = points_by_target(tx.as_mut(), &original, only_translation).await;
    assert_eq!([chapter, page], [None; 2]);
    assert_eq!(noted(tx.as_mut(), links).await, [true; 4]);
}
