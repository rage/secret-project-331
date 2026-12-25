//! The launch targets: whether a platform may open them, and where they are.

mod chapter;
mod exam;
pub(crate) mod in_course;
mod page;

use sqlx::PgConnection;
use uuid::Uuid;

use crate::{LtiResult, LtiTarget};

/// Where a launch takes the learner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Opened {
    /// A path on this site.
    pub path: String,
    /// For [`in_course::grant_access`] and [`in_course::enroll`], once the account is linked. `None`
    /// for an exam, which a launch never enrolls into.
    pub course_to_enroll: Option<Uuid>,
}

/// Refuses a target that does not exist or is not published to the registration.
pub async fn check(
    conn: &mut PgConnection,
    target: LtiTarget,
    registration_id: Uuid,
) -> LtiResult<()> {
    match target {
        LtiTarget::Exam(exam_id) => exam::check(conn, exam_id, registration_id).await,
        LtiTarget::Content(content) => in_course::check(conn, content, registration_id).await,
    }
}

/// Checks the target again and says where it is for this learner. `user_id` is `None` when nobody is
/// signed in. `locale` is the language that the platform showed them.
pub(crate) async fn resolve(
    conn: &mut PgConnection,
    target: LtiTarget,
    registration_id: Uuid,
    user_id: Option<Uuid>,
    locale: Option<&str>,
) -> LtiResult<Opened> {
    match target {
        LtiTarget::Exam(exam_id) => exam::resolve(conn, exam_id, registration_id).await,
        LtiTarget::Content(content) => {
            in_course::resolve(conn, content, registration_id, user_id, locale).await
        }
    }
}
