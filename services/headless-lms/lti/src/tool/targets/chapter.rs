//! Launches into a chapter, which open its front page.

use headless_lms_base::error::backend_error::BackendError;
use headless_lms_models as models;
use headless_lms_models::ModelErrorType;
use headless_lms_models::lti::lti_course_publications::CourseTargetVersion;
use sqlx::PgConnection;
use uuid::Uuid;

use super::page;
use crate::{LtiErrorCode, LtiResult};

pub(super) async fn versions(
    conn: &mut PgConnection,
    chapter_id: Uuid,
) -> LtiResult<Vec<CourseTargetVersion>> {
    let chapter = match models::chapters::get_chapter(conn, chapter_id).await {
        Err(error) if error.error_type() == &ModelErrorType::NotFound => {
            return Err(LtiErrorCode::TargetNotFound.into());
        }
        other => other?,
    };
    let front_page_id = chapter.front_page_id.ok_or(LtiErrorCode::TargetNotFound)?;
    page::versions(conn, front_page_id).await
}
