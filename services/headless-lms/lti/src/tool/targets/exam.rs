//! Launches into an exam.

use headless_lms_models as models;
use headless_lms_models::error::TryToOptional;
use headless_lms_models::lti::lti_exam_publications;
use sqlx::PgConnection;
use uuid::Uuid;

use super::Opened;
use crate::{LtiErrorCode, LtiResult};

/// An exam that has not started or is over can be opened: its own page says so.
pub(crate) async fn check(
    conn: &mut PgConnection,
    exam_id: Uuid,
    registration_id: Uuid,
) -> LtiResult<()> {
    models::exams::get_organization_exam_with_exam_id(conn, exam_id)
        .await
        .optional()?
        .ok_or(LtiErrorCode::TargetNotFound)?;
    lti_exam_publications::get_by_exam_and_registration(conn, exam_id, registration_id)
        .await?
        .ok_or(LtiErrorCode::TargetNotPublished)?;
    Ok(())
}

/// The exam's page, where the learner starts it.
pub(crate) async fn resolve(
    conn: &mut PgConnection,
    exam_id: Uuid,
    registration_id: Uuid,
) -> LtiResult<Opened> {
    check(conn, exam_id, registration_id).await?;
    // Also not found when the exam has no page.
    let exam = models::exams::get_identity_by_id(conn, exam_id)
        .await
        .optional()?
        .ok_or(LtiErrorCode::TargetNotFound)?;
    let organization = models::organizations::get_organization(conn, exam.organization_id).await?;
    Ok(Opened {
        path: format!("/org/{}/exams/{exam_id}", organization.slug),
        course_to_enroll: None,
    })
}
