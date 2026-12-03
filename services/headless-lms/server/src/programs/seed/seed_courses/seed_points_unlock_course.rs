//! Courses whose chapters need points to open, for the chapter unlock system tests.

use anyhow::Result;
use headless_lms_base::config::ApplicationConfiguration;
use headless_lms_models::{
    course_instance_enrollments,
    courses::ChapterUnlockRule,
    peer_or_self_review_configs::{CmsPeerOrSelfReviewConfig, PeerReviewProcessingStrategy},
    peer_or_self_review_questions::{CmsPeerOrSelfReviewQuestion, PeerOrSelfReviewQuestionType},
    roles::UserRole,
};
use headless_lms_utils::{attributes, document_schema_processor::GutenbergBlock};
use serde_json::json;
use tracing::info;
use uuid::Uuid;

use crate::programs::seed::{
    builder::{
        chapter::ChapterBuilder,
        context::SeedContext,
        course::CourseBuilder,
        exercise::{ExerciseBuilder, ExerciseIds},
        json_source::JsonSource,
        module::ModuleBuilder,
        page::PageBuilder,
    },
    seed_courses::{
        CommonCourseData, seed_agent_changesets::stage_module_edit_by_agent,
        seed_credit_registration::instance_config,
    },
    seed_helpers::paragraph,
};

/// Chapters open at 50 % of the previous chapter's points; chapter 2 lowers that to 25 %, and a
/// chapter without exercises sits between chapters 2 and 4.
pub async fn seed_points_unlock_course(
    app_config: &ApplicationConfiguration,
    course_id: Uuid,
    course_name: &str,
    course_slug: &str,
    common_course_data: CommonCourseData,
) -> Result<Uuid> {
    let CommonCourseData {
        db_pool,
        organization_id: org,
        teacher_user_id,
        ..
    } = common_course_data;
    let mut conn = db_pool.acquire().await?;
    let cx = SeedContext {
        teacher: teacher_user_id,
        org,
        base_course_ns: course_id,
    };

    info!("inserting points unlock course {}", course_name);

    let chapter_1_pages = (1..=4).map(|n| {
        let page = PageBuilder::new(
            format!("/chapter-1/exercise-{n}"),
            format!("Exercise {n} in Chapter 1"),
        )
        .exercise(quiz(
            &cx,
            &format!("Chapter 1 Exercise {n}"),
            &format!("ch1:{n}"),
        ));
        if n == 2 {
            page.block(lock_chapter_block(&cx, "ch1"))
        } else {
            page
        }
    });

    let course = CourseBuilder::new(course_name, course_slug)
        .desc("Course whose chapters open by points.")
        .course_id(course_id)
        .chapter_locking_enabled(true)
        .chapter_unlock_rule(ChapterUnlockRule::PointsInPrevious)
        .instance(instance_config(cx.v5(b"instance:default")))
        .role(teacher_user_id, UserRole::Teacher)
        .module(
            ModuleBuilder::new()
                .order(0)
                .unlock_percentage(50)
                .chapter(
                    ChapterBuilder::new(1, "Points Basics")
                        .fixed_ids(cx.v5(b"chapter:1"), cx.v5(b"chapter:1:front-page"))
                        .pages(chapter_1_pages),
                )
                .chapter(
                    ChapterBuilder::new(2, "Peer Reviewed Chapter")
                        .fixed_ids(cx.v5(b"chapter:2"), cx.v5(b"chapter:2:front-page"))
                        .unlock_points_percentage_override(25)
                        .page(
                            PageBuilder::new("/chapter-2/quiz", "Quiz in Chapter 2")
                                .exercise(quiz(&cx, "Chapter 2 Quiz", "ch2:quiz")),
                        )
                        .page(
                            PageBuilder::new("/chapter-2/peer-review", "Peer Review in Chapter 2")
                                .exercise(peer_reviewed_exercise(&cx, course_id))
                                .block(chapter_progress_block(&cx, "ch2"))
                                .block(lock_chapter_block(&cx, "ch2")),
                        ),
                )
                .chapter(
                    ChapterBuilder::new(3, "Reading Chapter")
                        .fixed_ids(cx.v5(b"chapter:3"), cx.v5(b"chapter:3:front-page"))
                        .page(
                            PageBuilder::new("/chapter-3/reading", "Reading").block(paragraph(
                                "This chapter has no exercises.",
                                cx.v5(b"ch3:reading"),
                            )),
                        ),
                )
                .chapter(
                    ChapterBuilder::new(4, "Final Chapter")
                        .fixed_ids(cx.v5(b"chapter:4"), cx.v5(b"chapter:4:front-page"))
                        .page(
                            PageBuilder::new("/chapter-4/exercise", "Exercise in Chapter 4")
                                .exercise(quiz(&cx, "Chapter 4 Exercise", "ch4:1")),
                        ),
                ),
        );

    let (course, _instance, _module) = course.seed(&mut conn, app_config, &cx).await?;
    Ok(course.id)
}

/// Lock-to-continue where marking a chapter as done needs 50 % of its points. A student is
/// enrolled, and the agent has staged lowering the requirement.
pub async fn seed_points_lock_course(
    app_config: &ApplicationConfiguration,
    course_id: Uuid,
    course_name: &str,
    course_slug: &str,
    common_course_data: CommonCourseData,
) -> Result<Uuid> {
    let CommonCourseData {
        db_pool,
        organization_id: org,
        teacher_user_id,
        example_normal_user_ids,
        ..
    } = common_course_data;
    let mut conn = db_pool.acquire().await?;
    let cx = SeedContext {
        teacher: teacher_user_id,
        org,
        base_course_ns: course_id,
    };

    info!("inserting points lock course {}", course_name);

    let course = CourseBuilder::new(course_name, course_slug)
        .desc("Course where marking a chapter as done needs points.")
        .course_id(course_id)
        .chapter_locking_enabled(true)
        .instance(instance_config(cx.v5(b"instance:default")))
        .role(teacher_user_id, UserRole::Teacher)
        .module(
            ModuleBuilder::new()
                .order(0)
                .unlock_percentage(50)
                .chapter(
                    ChapterBuilder::new(1, "Lock With Points")
                        .fixed_ids(cx.v5(b"chapter:1"), cx.v5(b"chapter:1:front-page"))
                        .page(
                            PageBuilder::new("/chapter-1/lock-page", "Lock Chapter Page")
                                .block(lock_chapter_block(&cx, "ch1")),
                        )
                        .page(
                            PageBuilder::new("/chapter-1/exercise-1", "Exercise 1 in Chapter 1")
                                .exercise(quiz(&cx, "Chapter 1 Exercise 1", "ch1:1")),
                        )
                        .page(
                            PageBuilder::new("/chapter-1/exercise-2", "Exercise 2 in Chapter 1")
                                .exercise(quiz(&cx, "Chapter 1 Exercise 2", "ch1:2")),
                        ),
                )
                .chapter(
                    ChapterBuilder::new(2, "After the Lock")
                        .fixed_ids(cx.v5(b"chapter:2"), cx.v5(b"chapter:2:front-page"))
                        .page(
                            PageBuilder::new("/chapter-2/exercise", "Exercise in Chapter 2")
                                .exercise(quiz(&cx, "Chapter 2 Exercise", "ch2:1")),
                        ),
                ),
        );

    let (course, instance, module) = course.seed(&mut conn, app_config, &cx).await?;

    // The risk of changing what opens chapters is classified only while students are enrolled.
    let enrolled_student = *example_normal_user_ids
        .first()
        .ok_or_else(|| anyhow::anyhow!("no example users to enroll"))?;
    course_instance_enrollments::insert(&mut conn, enrolled_student, course.id, instance.id)
        .await?;
    stage_module_edit_by_agent(
        &mut conn,
        teacher_user_id,
        course.id,
        module.id,
        "Lower the points needed to mark a chapter as done",
        |snapshot| snapshot.chapter_unlock_points_percentage = Some(25),
    )
    .await?;

    Ok(course.id)
}

/// Lock-to-continue with an exercise the teacher reviews after locking, which keeps the course from
/// requiring points.
pub async fn seed_chapter_unlock_conflict_course(
    app_config: &ApplicationConfiguration,
    course_id: Uuid,
    course_name: &str,
    course_slug: &str,
    common_course_data: CommonCourseData,
) -> Result<Uuid> {
    let CommonCourseData {
        db_pool,
        organization_id: org,
        teacher_user_id,
        ..
    } = common_course_data;
    let mut conn = db_pool.acquire().await?;
    let cx = SeedContext {
        teacher: teacher_user_id,
        org,
        base_course_ns: course_id,
    };

    info!("inserting chapter unlock conflict course {}", course_name);

    let course = CourseBuilder::new(course_name, course_slug)
        .desc("Course with an exercise the teacher reviews after locking.")
        .course_id(course_id)
        .chapter_locking_enabled(true)
        .instance(instance_config(cx.v5(b"instance:default")))
        .role(teacher_user_id, UserRole::Teacher)
        .module(
            ModuleBuilder::new().order(0).chapter(
                ChapterBuilder::new(1, "Reviewed by the Teacher")
                    .fixed_ids(cx.v5(b"chapter:1"), cx.v5(b"chapter:1:front-page"))
                    .page(
                        PageBuilder::new("/chapter-1/exercise", "Teacher Reviewed Exercise")
                            .exercise(quiz_with_teacher_review(
                                &cx,
                                "Teacher Reviewed Exercise",
                                "ch1:1",
                                true,
                            )),
                    ),
            ),
        );

    let (course, _instance, _module) = course.seed(&mut conn, app_config, &cx).await?;
    Ok(course.id)
}

fn chapter_progress_block(cx: &SeedContext, key: &str) -> GutenbergBlock {
    GutenbergBlock::block_with_name_and_attributes("moocfi/chapter-progress", attributes! {})
        .with_id(cx.v5(format!("{key}:chapter-progress").as_bytes()))
}

fn lock_chapter_block(cx: &SeedContext, key: &str) -> GutenbergBlock {
    GutenbergBlock::block_with_name_attributes_and_inner_blocks(
        "moocfi/lock-chapter",
        attributes! {},
        vec![paragraph(
            "Model solution for this chapter.",
            cx.v5(format!("{key}:lock:solution").as_bytes()),
        )],
    )
    .with_id(cx.v5(format!("{key}:lock").as_bytes()))
}

/// A one-point quiz answered by choosing "Correct answer"; `key` namespaces its ids.
pub(crate) fn quiz(cx: &SeedContext, name: &str, key: &str) -> ExerciseBuilder {
    quiz_with_teacher_review(cx, name, key, false)
}

fn quiz_with_teacher_review(
    cx: &SeedContext,
    name: &str,
    key: &str,
    teacher_reviews_answer_after_locking: bool,
) -> ExerciseBuilder {
    let id = |part: &str| cx.v5(format!("{key}:{part}").as_bytes());
    ExerciseBuilder::quizzes(
        name,
        ExerciseIds {
            exercise_id: id("exercise"),
            slide_id: id("slide"),
            task_id: id("task"),
            block_id: id("block"),
        },
        false,
        None,
        JsonSource::Inline(json!({
          "version": "2",
          "title": name,
          "body": "Select the correct answer.",
          "awardPointsEvenIfWrong": false,
          "grantPointsPolicy": "grant_whenever_possible",
          "quizItemDisplayDirection": "vertical",
          "submitMessage": "",
          "items": [
            {
              "type": "multiple-choice",
              "id": id("item"),
              "failureMessage": "",
              "options": [
                {
                  "order": 1,
                  "additionalCorrectnessExplanationOnModelSolution": "",
                  "body": "",
                  "correct": true,
                  "id": id("option:correct"),
                  "messageAfterSubmissionWhenSelected": "",
                  "title": "Correct answer"
                },
                {
                  "order": 2,
                  "additionalCorrectnessExplanationOnModelSolution": "",
                  "body": "",
                  "correct": false,
                  "id": id("option:wrong"),
                  "messageAfterSubmissionWhenSelected": "",
                  "title": "Wrong answer"
                }
              ],
              "order": 0,
              "successMessage": "",
              "title": "What is the correct answer?",
              "body": ""
            }
          ]
        })),
        vec![],
        teacher_reviews_answer_after_locking,
    )
}

/// Peers review each other once, and the average of one scale question grades the answer.
fn peer_reviewed_exercise(cx: &SeedContext, course_id: Uuid) -> ExerciseBuilder {
    let config_id = cx.v5(b"ch2:peer-review:config");
    ExerciseBuilder::example_exercise(
        "Chapter 2 Peer Reviewed Exercise",
        ExerciseIds {
            exercise_id: cx.v5(b"ch2:peer-review:exercise"),
            slide_id: cx.v5(b"ch2:peer-review:slide"),
            task_id: cx.v5(b"ch2:peer-review:task"),
            block_id: cx.v5(b"ch2:peer-review:block"),
        },
        vec![paragraph(
            "Answer this question.",
            cx.v5(b"ch2:peer-review:prompt"),
        )],
        json!([
            { "name": "a", "correct": true, "id": cx.v5(b"ch2:peer-review:option:a") },
            { "name": "b", "correct": false, "id": cx.v5(b"ch2:peer-review:option:b") }
        ]),
        true,
        Some(CmsPeerOrSelfReviewConfig {
            id: config_id,
            course_id,
            exercise_id: Some(cx.v5(b"ch2:peer-review:exercise")),
            peer_reviews_to_give: 2,
            peer_reviews_to_receive: 1,
            accepting_threshold: 2.1,
            processing_strategy: PeerReviewProcessingStrategy::AutomaticallyGradeByAverage,
            reset_answer_if_zero_points_from_review: false,
            points_are_all_or_nothing: true,
            review_instructions: None,
        }),
        Some(vec![CmsPeerOrSelfReviewQuestion {
            id: cx.v5(b"ch2:peer-review:question"),
            peer_or_self_review_config_id: config_id,
            order_number: 1,
            question: "Good answer?".to_string(),
            question_type: PeerOrSelfReviewQuestionType::Scale,
            answer_required: true,
            weight: 0.0,
        }]),
    )
    .without_teacher_review_after_locking()
}
