//! The mock platform's registrations, and what the specs about scores and diagnostics need.

use chrono::{Duration, Utc};
use headless_lms_lti::LtiErrorCode;
use headless_lms_lti::audit::LaunchLog;
use headless_lms_lti::protocol::message_type::LtiMessageType;
use headless_lms_models::lti::lti_course_publications::{self, LtiReportMode};
use headless_lms_models::lti::lti_exam_publications;
use headless_lms_models::lti::lti_platform_deployments;
use headless_lms_models::lti::lti_platform_registrations::{self, NewLtiPlatformRegistration};
use headless_lms_models::lti::lti_service_calls::{self, LtiPlatformService, NewLtiServiceCall};
use headless_lms_models::lti::lti_user_links;
use headless_lms_models::lti::{LtiRegistrationState, LtiRole};
use headless_lms_models::roles::UserRole;
use headless_lms_models::{PKeyPolicy, users};
use sqlx::PgConnection;
use uuid::{Uuid, uuid};

use super::LtiSeedContext;
use crate::controllers::mock_lti_platform::{
    CLIENT_ID, DEPLOYMENT_ID, FAILING_CLIENT_ID, ISSUER, JWKS_CLIENT_ID, PUBLIC_KEY_PEM, mock_url,
};
use crate::programs::seed::builder::{
    chapter::ChapterBuilder, context::SeedContext, course::CourseBuilder, module::ModuleBuilder,
    page::PageBuilder,
};
use crate::programs::seed::seed_courses::{
    seed_credit_registration::instance_config, seed_points_unlock_course::quiz,
};
use crate::programs::seed::seed_helpers::create_exam;
use headless_lms_base::config::ApplicationConfiguration;

pub const MOCK_PLATFORM_REGISTRATION_ID: Uuid = uuid!("171a0b01-0000-4a5e-9e6e-c0de00000000");
pub const MOCK_PLATFORM_DEPLOYMENT_ROW_ID: Uuid = uuid!("171a0b01-0001-4a5e-9e6e-c0de00000000");
pub const MOCK_JWKS_PLATFORM_REGISTRATION_ID: Uuid = uuid!("171a0b02-0000-4a5e-9e6e-c0de00000000");
pub const MOCK_JWKS_PLATFORM_DEPLOYMENT_ROW_ID: Uuid =
    uuid!("171a0b02-0001-4a5e-9e6e-c0de00000000");
pub const FAILING_PLATFORM_REGISTRATION_ID: Uuid = uuid!("171a0b04-0000-4a5e-9e6e-c0de00000000");
const FAILING_PLATFORM_DEPLOYMENT_ROW_ID: Uuid = uuid!("171a0b04-0001-4a5e-9e6e-c0de00000000");

/// Seeds the mock platform, and the scores and links that go to it.
pub async fn seed(context: &LtiSeedContext) -> anyhow::Result<()> {
    let mut conn = context.db_pool.acquire().await?;
    seed_mock_platform(&mut conn, &context.app_config).await?;
    seed_scores_course(&mut conn, context).await?;
    seed_diagnostics(&mut conn).await?;
    seed_exam(&mut conn, context, GRADED_EXAM).await?;
    seed_exam(&mut conn, context, PROTECTION_EXAM).await?;
    seed_account_link(&mut conn).await
}

const SCORES_COURSE_ID: Uuid = uuid!("171a0b03-0000-4a5e-9e6e-c0de00000000");
const SCORES_COURSE_INSTANCE_ID: Uuid = uuid!("171a0b03-0001-4a5e-9e6e-c0de00000000");

/// A published course with two exercises worth a point each, for the spec about course scores.
async fn seed_scores_course(
    conn: &mut PgConnection,
    context: &LtiSeedContext,
) -> anyhow::Result<()> {
    let cx = SeedContext {
        teacher: context.users.teacher_user_id,
        org: context.organization_id,
        base_course_ns: SCORES_COURSE_ID,
    };
    let pages = (1..=2).map(|n| {
        PageBuilder::new(
            format!("/chapter-1/exercise-{n}"),
            format!("Exercise page {n}"),
        )
        .exercise(quiz(&cx, &format!("Exercise {n}"), &format!("ch1:{n}")))
    });
    let chapter = ChapterBuilder::new(1, "Chapter")
        .fixed_ids(cx.v5(b"chapter:1"), cx.v5(b"chapter:1:front-page"))
        .pages(pages);
    let course = CourseBuilder::new("LTI scores course", "lti-scores-course")
        .desc("Course whose points go to a platform.")
        .course_id(SCORES_COURSE_ID)
        .instance(instance_config(SCORES_COURSE_INSTANCE_ID))
        .role(cx.teacher, UserRole::Teacher)
        .module(ModuleBuilder::new().order(0).chapter(chapter));
    let (course, ..) = course.seed(conn, &context.app_config, &cx).await?;
    lti_course_publications::upsert(
        conn,
        course.course_language_group_id,
        MOCK_PLATFORM_REGISTRATION_ID,
        true,
        LtiReportMode::Points,
    )
    .await?;
    Ok(())
}

/// Registrations of one platform: with a pasted PEM, with a key set URL and one that tests make fail.
pub(crate) async fn seed_mock_platform(
    conn: &mut PgConnection,
    app_conf: &ApplicationConfiguration,
) -> anyhow::Result<()> {
    let registration = NewLtiPlatformRegistration {
        name: "Mock LTI platform".to_string(),
        issuer: Some(ISSUER.to_string()),
        client_id: Some(CLIENT_ID.to_string()),
        auth_login_url: Some(mock_url(app_conf, "auth")),
        auth_token_url: Some(mock_url(app_conf, "token")),
        public_key_pem: Some(PUBLIC_KEY_PEM.to_string()),
        ..Default::default()
    };
    let jwks_registration = NewLtiPlatformRegistration {
        name: "Mock LTI platform with a key set URL".to_string(),
        client_id: Some(JWKS_CLIENT_ID.to_string()),
        jwks_url: Some(mock_url(app_conf, "jwks.json")),
        public_key_pem: None,
        ..registration.clone()
    };
    let failing_registration = NewLtiPlatformRegistration {
        name: "Failing LTI platform".to_string(),
        client_id: Some(FAILING_CLIENT_ID.to_string()),
        ..registration.clone()
    };
    for (id, deployment_row_id, new) in [
        (
            MOCK_PLATFORM_REGISTRATION_ID,
            MOCK_PLATFORM_DEPLOYMENT_ROW_ID,
            registration,
        ),
        (
            MOCK_JWKS_PLATFORM_REGISTRATION_ID,
            MOCK_JWKS_PLATFORM_DEPLOYMENT_ROW_ID,
            jwks_registration,
        ),
        (
            FAILING_PLATFORM_REGISTRATION_ID,
            FAILING_PLATFORM_DEPLOYMENT_ROW_ID,
            failing_registration,
        ),
    ] {
        lti_platform_registrations::insert(
            conn,
            PKeyPolicy::Fixed(id),
            LtiRegistrationState::Active,
            &new,
        )
        .await?;
        lti_platform_deployments::insert(
            conn,
            PKeyPolicy::Fixed(deployment_row_id),
            id,
            DEPLOYMENT_ID,
            None,
        )
        .await?;
    }
    Ok(())
}

const DIAGNOSTICS_REGISTRATION_ID: Uuid = uuid!("171a0000-0000-4a5e-9e6e-d1a900000001");

/// A platform of its own with failed launches and requests, for the diagnostics console.
async fn seed_diagnostics(conn: &mut PgConnection) -> anyhow::Result<()> {
    let issuer = "https://diagnostics.lti.example.com";
    lti_platform_registrations::insert(
        conn,
        PKeyPolicy::Fixed(DIAGNOSTICS_REGISTRATION_ID),
        LtiRegistrationState::Active,
        &NewLtiPlatformRegistration {
            name: "Diagnostics platform".to_string(),
            issuer: Some(issuer.to_string()),
            client_id: Some("diagnostics-client".to_string()),
            auth_login_url: Some(format!("{issuer}/auth")),
            auth_token_url: Some(format!("{issuer}/token")),
            jwks_url: Some(format!("{issuer}/jwks")),
            ..Default::default()
        },
    )
    .await?;

    let log = LaunchLog {
        registration_id: Some(DIAGNOSTICS_REGISTRATION_ID),
        ..LaunchLog::new(LtiRole::Tool)
    };
    let accepted = LaunchLog {
        message_type: Some(LtiMessageType::ResourceLinkRequest),
        claims: Some(serde_json::json!({ "iss": issuer, "sub": "diagnostics-learner" })),
        ..log.clone()
    };
    accepted.record_accepted(conn).await?;
    for refusal in [
        LtiErrorCode::UnknownDeployment.because("deployment seeded-unknown"),
        LtiErrorCode::ClockSkew.into(),
        LtiErrorCode::TargetNotPublished.into(),
    ] {
        log.record_refused(conn, &refusal).await?;
    }

    for (http_status, error_message) in [
        (Some(503), Some("The platform answered 503.")),
        (None, Some("The request timed out.")),
    ] {
        lti_service_calls::insert(
            conn,
            NewLtiServiceCall {
                lti_platform_registration_id: DIAGNOSTICS_REGISTRATION_ID,
                lti_score_id: None,
                service: LtiPlatformService::Token,
                http_method: "POST",
                url: "https://diagnostics.lti.example.com/token",
                http_status,
                duration_ms: 120,
                succeeded: false,
                error_message,
                started_at: chrono::Utc::now(),
            },
        )
        .await?;
    }
    Ok(())
}

/// For the spec that follows an exam's points to the platform, and is graded by hand.
const GRADED_EXAM: SeededExam = SeededExam {
    course_id: uuid!("171a0000-0000-4a5e-9e6e-c0de0000b001"),
    exam_id: uuid!("171a0000-0000-4a5e-9e6e-c0de0000b002"),
    course_name: "LTI graded exam course",
    course_slug: "lti-graded-exam-course",
    name: "LTI graded exam",
    grade_manually: true,
    registration_id: MOCK_PLATFORM_REGISTRATION_ID,
};
/// For the spec in which the platform keeps failing.
const PROTECTION_EXAM: SeededExam = SeededExam {
    course_id: uuid!("171a0000-0000-4a5e-9e6e-c0de0000b003"),
    exam_id: uuid!("171a0000-0000-4a5e-9e6e-c0de0000b004"),
    course_name: "LTI delivery protection course",
    course_slug: "lti-delivery-protection-course",
    name: "LTI delivery protection exam",
    grade_manually: false,
    registration_id: FAILING_PLATFORM_REGISTRATION_ID,
};

struct SeededExam {
    /// Of this exam alone, because the ids of the exercises are derived from it.
    course_id: Uuid,
    exam_id: Uuid,
    course_name: &'static str,
    course_slug: &'static str,
    name: &'static str,
    grade_manually: bool,
    registration_id: Uuid,
}

/// An exam of two exercises that is published to a mock platform.
async fn seed_exam(
    conn: &mut PgConnection,
    context: &LtiSeedContext,
    exam: SeededExam,
) -> anyhow::Result<()> {
    let cx = SeedContext {
        teacher: context.users.teacher_user_id,
        org: context.organization_id,
        base_course_ns: exam.course_id,
    };
    CourseBuilder::new(exam.course_name, exam.course_slug)
        .desc("Course whose exam's points are sent to a platform.")
        .course_id(exam.course_id)
        .instance(instance_config(cx.v5(b"instance:default")))
        .role(cx.teacher, UserRole::Teacher)
        .module(ModuleBuilder::new().order(0))
        .seed(conn, &context.app_config, &cx)
        .await?;
    create_exam(
        conn,
        exam.name.to_string(),
        Some(Utc::now()),
        Some(Utc::now() + Duration::days(30)),
        60,
        cx.org,
        exam.course_id,
        exam.exam_id,
        cx.teacher,
        0,
        exam.grade_manually,
    )
    .await?;
    lti_exam_publications::upsert(conn, exam.exam_id, exam.registration_id, true).await?;
    Ok(())
}

/// For the spec that removes it: a learner of its own. Removing it again needs a fresh seed.
async fn seed_account_link(conn: &mut PgConnection) -> anyhow::Result<()> {
    let user = users::insert(
        conn,
        PKeyPolicy::Fixed(uuid!("171a0000-0000-4a5e-9e6e-b10c00000001")),
        "lti-linked-account@example.com",
        Some("Linked"),
        Some("Account"),
    )
    .await?;
    let sub = "lti-linked-account-learner".into();
    lti_user_links::insert(conn, MOCK_PLATFORM_REGISTRATION_ID, &sub, user).await?;
    Ok(())
}
