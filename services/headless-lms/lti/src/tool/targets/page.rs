//! Launches into a page.

use headless_lms_models::lti::lti_course_publications::{self, CourseTargetVersion};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::{LtiErrorCode, LtiResult};

/// The page itself first. Refused if its own course is a draft, whatever its translations are.
pub(super) async fn versions(
    conn: &mut PgConnection,
    page_id: Uuid,
) -> LtiResult<Vec<CourseTargetVersion>> {
    let versions = lti_course_publications::get_page_versions(conn, page_id).await?;
    if versions.first().is_some_and(|named| named.is_draft) {
        return Err(LtiErrorCode::TargetNotPublished.into());
    }
    Ok(versions)
}
