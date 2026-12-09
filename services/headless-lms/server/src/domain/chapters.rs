//! Rules for students' actions on chapters that answer with HTTP errors.

use headless_lms_models::{
    chapters::{self, ChapterLockRefusal, DatabaseChapter},
    courses::Course,
    errors::MessageKey,
};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::prelude::*;

/// Errors unless the course and the user's points let the user mark the chapter done; see
/// [`chapters::get_chapter_lock_refusal`]. Run it in the transaction that locks the chapter.
pub async fn ensure_chapter_can_be_locked(
    conn: &mut PgConnection,
    course: &Course,
    user_id: Uuid,
    chapter: &DatabaseChapter,
) -> Result<(), ControllerError> {
    match chapters::get_chapter_lock_refusal(conn, course, user_id, chapter).await? {
        None => Ok(()),
        Some(refusal @ ChapterLockRefusal::OpensByPoints) => {
            Err(controller_err!(BadRequest, refusal.message()))
        }
        Some(refusal @ ChapterLockRefusal::PointsRequirementNotMet { .. }) => {
            Err(controller_err!(Forbidden, refusal.message())
                .with_message_key(MessageKey::ChapterPointsRequirementNotMet))
        }
    }
}
