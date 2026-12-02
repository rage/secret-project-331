//! Courses whose modules count their completion requirements per chapter, for the per-chapter
//! completion system tests.

use anyhow::Result;
use chrono::{Duration, TimeZone, Utc};
use headless_lms_base::config::ApplicationConfiguration;
use headless_lms_models::{
    course_instance_enrollments,
    course_modules::{CompletionPolicy, CompletionRequirements},
    roles::UserRole,
};
use tracing::info;
use uuid::Uuid;

use crate::programs::seed::{
    builder::{
        chapter::ChapterBuilder,
        context::SeedContext,
        course::CourseBuilder,
        module::{CompletionBuilder, ModuleBuilder},
        page::PageBuilder,
    },
    seed_courses::{
        CommonCourseData, seed_agent_changesets::stage_module_edit_by_agent,
        seed_credit_registration::instance_config, seed_points_unlock_course::quiz,
    },
    seed_helpers::{create_exam, paragraph},
};

/// The default module needs half of the points in each of chapters 1-3; chapter 4 has no exercises
/// and chapter 5 is exempt. A second per-chapter module has a chapter that hasn't opened, and a
/// third module counts overall and already has a completion.
pub async fn seed_per_chapter_completion_course(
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

    info!("inserting per-chapter completion course {}", course_name);

    let two_quiz_chapter = |number: i32, name: &str| {
        ChapterBuilder::new(number, name)
            .fixed_ids(
                cx.v5(format!("chapter:{number}").as_bytes()),
                cx.v5(format!("chapter:{number}:front-page").as_bytes()),
            )
            .pages((1..=2).map(|n| {
                PageBuilder::new(
                    format!("/chapter-{number}/exercise-{n}"),
                    format!("Exercise {n} in Chapter {number}"),
                )
                .exercise(quiz(
                    &cx,
                    &format!("Chapter {number} Exercise {n}"),
                    &format!("ch{number}:{n}"),
                ))
            }))
    };
    let one_quiz_chapter = |number: i32, name: &str| {
        ChapterBuilder::new(number, name)
            .fixed_ids(
                cx.v5(format!("chapter:{number}").as_bytes()),
                cx.v5(format!("chapter:{number}:front-page").as_bytes()),
            )
            .page(
                PageBuilder::new(
                    format!("/chapter-{number}/exercise"),
                    format!("Exercise in Chapter {number}"),
                )
                .exercise(quiz(
                    &cx,
                    &format!("Chapter {number} Exercise"),
                    &format!("ch{number}:1"),
                )),
            )
    };
    let completed_student = *example_normal_user_ids
        .first()
        .ok_or_else(|| anyhow::anyhow!("no example users for the seeded completion"))?;

    let course =
        CourseBuilder::new(course_name, course_slug)
            .desc("Course whose modules count their requirements per chapter.")
            .course_id(course_id)
            .instance(instance_config(cx.v5(b"instance:default")))
            .role(teacher_user_id, UserRole::Teacher)
            .module(
                ModuleBuilder::new()
                    .order(0)
                    .per_chapter(Some(50), None, false)
                    .chapter(two_quiz_chapter(1, "First Requirement Chapter"))
                    .chapter(two_quiz_chapter(2, "Second Requirement Chapter"))
                    .chapter(two_quiz_chapter(3, "Third Requirement Chapter"))
                    .chapter(
                        ChapterBuilder::new(4, "Reading Chapter")
                            .fixed_ids(cx.v5(b"chapter:4"), cx.v5(b"chapter:4:front-page"))
                            .page(PageBuilder::new("/chapter-4/reading", "Reading").block(
                                paragraph("This chapter has no exercises.", cx.v5(b"ch4:reading")),
                            )),
                    )
                    .chapter(
                        one_quiz_chapter(5, "Bonus Chapter")
                            .completion_points_percentage_override(0),
                    ),
            )
            .module(
                ModuleBuilder::new()
                    .order(1)
                    .name("Module With Unopened Chapter")
                    .per_chapter(Some(50), None, false)
                    .chapter(one_quiz_chapter(6, "Open Chapter"))
                    .chapter(
                        one_quiz_chapter(7, "Upcoming Chapter")
                            .opens(Utc.with_ymd_and_hms(2225, 1, 1, 0, 0, 0).unwrap()),
                    ),
            )
            .module(
                ModuleBuilder::new()
                    .order(2)
                    .name("Module Counted Overall")
                    .automatic_completion(None, Some(1), false)
                    .completion(CompletionBuilder::new(completed_student))
                    .chapter(one_quiz_chapter(8, "Overall Chapter")),
            );

    let (course, _instance, _module) = course.seed(&mut conn, app_config, &cx).await?;
    Ok(course.id)
}

/// Students may take the exam once they have half of the points in both chapters. The module
/// already has a completion, and the agent has staged counting its requirements overall.
pub async fn seed_per_chapter_exam_course(
    app_config: &ApplicationConfiguration,
    course_id: Uuid,
    exam_id: Uuid,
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

    info!("inserting per-chapter exam course {}", course_name);

    let completed_student = *example_normal_user_ids
        .first()
        .ok_or_else(|| anyhow::anyhow!("no example users for the seeded completion"))?;
    let chapter = |number: i32, name: &str| {
        ChapterBuilder::new(number, name)
            .fixed_ids(
                cx.v5(format!("chapter:{number}").as_bytes()),
                cx.v5(format!("chapter:{number}:front-page").as_bytes()),
            )
            .page(
                PageBuilder::new(
                    format!("/chapter-{number}/exercise"),
                    format!("Exercise in Chapter {number}"),
                )
                .exercise(quiz(
                    &cx,
                    &format!("Chapter {number} Exercise"),
                    &format!("ch{number}:1"),
                )),
            )
    };

    let course = CourseBuilder::new(course_name, course_slug)
        .desc("Course whose exam needs points in every chapter.")
        .course_id(course_id)
        .instance(instance_config(cx.v5(b"instance:default")))
        .role(teacher_user_id, UserRole::Teacher)
        .module(
            ModuleBuilder::new()
                .order(0)
                .per_chapter(Some(50), None, true)
                .completion(CompletionBuilder::new(completed_student))
                .chapter(chapter(1, "First Exam Chapter"))
                .chapter(chapter(2, "Second Exam Chapter")),
        );

    let (course, instance, module) = course.seed(&mut conn, app_config, &cx).await?;

    create_exam(
        &mut conn,
        "Per-chapter exam".to_string(),
        Some(Utc::now()),
        Some(Utc::now() + Duration::days(30)),
        60,
        org,
        course.id,
        exam_id,
        teacher_user_id,
        0,
        false,
    )
    .await?;

    course_instance_enrollments::insert(&mut conn, completed_student, course.id, instance.id)
        .await?;
    stage_module_edit_by_agent(
        &mut conn,
        teacher_user_id,
        course.id,
        module.id,
        "Count the exam requirements over the whole module",
        |snapshot| {
            snapshot.completion_policy = CompletionPolicy::ByExam(CompletionRequirements {
                course_module_id: module.id,
                number_of_exercises_attempted_treshold: None,
                number_of_points_treshold: Some(1),
                per_chapter: None,
            });
        },
    )
    .await?;

    Ok(course.id)
}
