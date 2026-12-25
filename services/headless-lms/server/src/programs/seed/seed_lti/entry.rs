//! Exams and courses to launch into, their publications and links.

use chrono::{Duration, Utc};
use headless_lms_models::{
    courses::{self, Course, CourseUpdate, NewCourse},
    library::copying::copy_course,
    lti::{lti_course_publications, lti_exam_publications},
    roles::{self, RoleDomain, UserRole},
};
use sqlx::PgConnection;
use tracing::info;
use uuid::{Uuid, uuid};

use super::{
    LtiSeedContext,
    grades::{MOCK_JWKS_PLATFORM_REGISTRATION_ID, MOCK_PLATFORM_REGISTRATION_ID},
};
use crate::programs::seed::{
    builder::{
        chapter::ChapterBuilder, context::SeedContext, course::CourseBuilder,
        module::ModuleBuilder, page::PageBuilder,
    },
    seed_courses::{seed_credit_registration::instance_config, seed_points_unlock_course::quiz},
    seed_helpers::create_exam,
};

/// The exam that platforms open.
pub const EXAM_ID: Uuid = uuid!("171a0000-0000-4a5e-9e6e-c0de0000a002");
/// For the spec that publishes and unpublishes an exam.
const UNPUBLISHED_EXAM_ID: Uuid = uuid!("171a0000-0000-4a5e-9e6e-c0de0000a012");
/// The course that platforms open, in English and Finnish. Others need a join code.
pub const COURSE_ID: Uuid = uuid!("171a0000-0000-4a5e-9e6e-c0de0000a021");
const COURSE_CHAPTER_ID: Uuid = uuid!("171a0000-0000-4a5e-9e6e-c0de0000a022");
/// For the spec that publishes and unpublishes a course.
const UNPUBLISHED_COURSE_ID: Uuid = uuid!("171a0000-0000-4a5e-9e6e-c0de0000a031");
/// Published to the mock platform and open to everyone, so it can be read without an account.
const PUBLIC_COURSE_ID: Uuid = uuid!("171a0000-0000-4a5e-9e6e-c0de0000a041");
const PUBLIC_COURSE_CHAPTER_ID: Uuid = uuid!("171a0000-0000-4a5e-9e6e-c0de0000a042");

/// Seeds what launches into this app open.
pub async fn seed(context: &LtiSeedContext) -> anyhow::Result<()> {
    info!("inserting the exams to launch into");
    let mut conn = context.db_pool.acquire().await?;
    seed_exam(
        &mut conn,
        context,
        uuid!("171a0000-0000-4a5e-9e6e-c0de0000a001"),
        EXAM_ID,
        "LTI exam",
        "lti-exam-course",
    )
    .await?;
    for registration_id in [
        MOCK_PLATFORM_REGISTRATION_ID,
        MOCK_JWKS_PLATFORM_REGISTRATION_ID,
    ] {
        lti_exam_publications::upsert(&mut conn, EXAM_ID, registration_id, true).await?;
    }
    seed_exam(
        &mut conn,
        context,
        uuid!("171a0000-0000-4a5e-9e6e-c0de0000a011"),
        UNPUBLISHED_EXAM_ID,
        "LTI unpublished exam",
        "lti-unpublished-exam-course",
    )
    .await?;

    info!("inserting the courses to launch into");
    seed_published_course(&mut conn, context).await?;
    seed_course(
        &mut conn,
        context,
        UNPUBLISHED_COURSE_ID,
        None,
        "LTI unpublished course",
        "lti-unpublished-course",
    )
    .await?;
    let public = seed_course(
        &mut conn,
        context,
        PUBLIC_COURSE_ID,
        Some(PUBLIC_COURSE_CHAPTER_ID),
        "LTI public course",
        "lti-public-course",
    )
    .await?;
    lti_course_publications::publish(
        &mut conn,
        public.course_language_group_id,
        MOCK_PLATFORM_REGISTRATION_ID,
        true,
    )
    .await?;
    Ok(())
}

/// Joinable by code only, in both language versions, and published to the mock platforms.
async fn seed_published_course(
    conn: &mut PgConnection,
    context: &LtiSeedContext,
) -> anyhow::Result<()> {
    let teacher = context.users.teacher_user_id;
    let english = seed_course(
        conn,
        context,
        COURSE_ID,
        Some(COURSE_CHAPTER_ID),
        "LTI course",
        "lti-course",
    )
    .await?;
    let finnish = copy_course(
        conn,
        english.id,
        &NewCourse {
            name: "LTI-kurssi".to_string(),
            slug: "lti-kurssi".to_string(),
            organization_id: context.organization_id,
            language_code: "fi".to_string(),
            teacher_in_charge_name: "admin".to_string(),
            teacher_in_charge_email: "admin@example.com".to_string(),
            description: String::new(),
            is_draft: false,
            is_test_mode: false,
            is_unlisted: false,
            copy_user_permissions: false,
            is_joinable_by_code_only: true,
            join_code: Some("lti-kurssi-join-code".to_string()),
            ask_marketing_consent: false,
            flagged_answers_threshold: Some(3),
            can_add_chatbot: false,
        },
        true,
        teacher,
    )
    .await?;
    roles::insert(
        conn,
        teacher,
        UserRole::Teacher,
        RoleDomain::Course(finnish.id),
    )
    .await?;
    // After the copy, because a course is seeded open to everyone.
    let update = CourseUpdate {
        is_joinable_by_code_only: true,
        ..CourseUpdate::from(&english)
    };
    courses::update_course(
        conn,
        &context.app_config,
        english.id,
        update,
        teacher,
        false,
    )
    .await?;
    for registration_id in [
        MOCK_PLATFORM_REGISTRATION_ID,
        MOCK_JWKS_PLATFORM_REGISTRATION_ID,
    ] {
        lti_course_publications::publish(
            conn,
            english.course_language_group_id,
            registration_id,
            true,
        )
        .await?;
    }
    Ok(())
}

/// An exam with a course that requires points nobody has, so only a launch makes a student
/// eligible.
async fn seed_exam(
    conn: &mut PgConnection,
    context: &LtiSeedContext,
    course_id: Uuid,
    exam_id: Uuid,
    exam_name: &str,
    course_slug: &str,
) -> anyhow::Result<()> {
    seed_course(
        conn,
        context,
        course_id,
        None,
        &format!("{exam_name} course"),
        course_slug,
    )
    .await?;
    create_exam(
        conn,
        exam_name.to_string(),
        Some(Utc::now()),
        Some(Utc::now() + Duration::days(30)),
        60,
        context.organization_id,
        course_id,
        exam_id,
        context.users.teacher_user_id,
        0,
        false,
    )
    .await?;
    // As for the creator of a real exam. The teacher has no role in this organization.
    roles::insert(
        conn,
        context.users.teacher_user_id,
        UserRole::Teacher,
        RoleDomain::Exam(exam_id),
    )
    .await?;
    Ok(())
}

/// One chapter with one exercise on a page of its own.
async fn seed_course(
    conn: &mut PgConnection,
    context: &LtiSeedContext,
    course_id: Uuid,
    chapter_id: Option<Uuid>,
    name: &str,
    slug: &str,
) -> anyhow::Result<Course> {
    let cx = SeedContext {
        teacher: context.users.teacher_user_id,
        org: context.organization_id,
        base_course_ns: course_id,
    };
    let chapter_id = chapter_id.unwrap_or_else(|| cx.v5(b"chapter:1"));
    let exercise = PageBuilder::new("/chapter-1/exercise", "Exercise")
        .exercise(quiz(&cx, "Exercise", "ch1:1"));
    let chapter = ChapterBuilder::new(1, "Chapter")
        .fixed_ids(chapter_id, cx.v5(b"chapter:1:front-page"))
        .page(exercise);
    let course = CourseBuilder::new(name, slug)
        .desc("Course for launches from a platform.")
        .course_id(course_id)
        .instance(instance_config(cx.v5(b"instance:default")))
        .role(cx.teacher, UserRole::Teacher)
        .module(
            ModuleBuilder::new()
                .order(0)
                .automatic_completion(None, Some(1), true)
                .chapter(chapter),
        );
    let (course, _, _) = course.seed(conn, &context.app_config, &cx).await?;
    Ok(course)
}
