//! The launch log. Every attempt gets a row, refused ones included.

use headless_lms_models::lti::LtiRole;
use headless_lms_models::lti::lti_launches::{self, LtiLaunchOutcome, NewLtiLaunch};
use headless_lms_utils::strings::truncate_utf8_at_boundary;
use serde_json::Value;
use sqlx::PgConnection;
use tracing::{error, warn};
use uuid::Uuid;

use crate::LtiTarget;
use crate::error::{LtiError, LtiResult};
use crate::protocol::error_code::LtiErrorCode;
use crate::protocol::message_type::LtiMessageType;

const MAX_DETAIL_BYTES: usize = 500;

/// What is known of a launch so far. Filled in on the way, so that a refusal is logged with what was
/// known. Holds no name or email.
#[derive(Debug, Clone)]
pub struct LaunchLog {
    pub role: LtiRole,
    pub registration_id: Option<Uuid>,
    pub deployment_id: Option<Uuid>,
    pub message_type: Option<LtiMessageType>,
    pub target: Option<LtiTarget>,
    pub user_id: Option<Uuid>,
    /// For operators, about a launch that goes on. A refusal has its own in [`LtiError::detail`]. Never
    /// put a claim value that identifies a person here.
    pub detail: Option<String>,
    /// Only what [`redacted_claims`](crate::protocol::redaction::redacted_claims) returns.
    pub claims: Option<Value>,
}

/// A launch that did not go through.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RefusedLaunch {
    pub code: LtiErrorCode,
    /// The `lti_launches` row, shown to the learner. `None` if there is none.
    pub reference_id: Option<Uuid>,
}

impl LaunchLog {
    /// A launch about which nothing else is known. Fill in the rest with `..`.
    pub fn new(role: LtiRole) -> Self {
        Self {
            role,
            registration_id: None,
            deployment_id: None,
            message_type: None,
            target: None,
            user_id: None,
            detail: None,
            claims: None,
        }
    }

    /// Writes the row of a launch that went through, or of a change by staff, and returns its id.
    pub async fn record_accepted(&self, conn: &mut PgConnection) -> LtiResult<Uuid> {
        self.record(conn, None, self.detail.as_deref()).await
    }

    /// Writes the row of a refusal and returns its id. Call it outside the transaction that the refusal
    /// rolls back.
    pub async fn record_refused(
        &self,
        conn: &mut PgConnection,
        error: &LtiError,
    ) -> LtiResult<Uuid> {
        let detail = error.detail().or(self.detail.as_deref());
        self.record(conn, Some(code_of(error)), detail).await
    }

    /// As [`Self::record_refused`], for an answer that must be given even if the log cannot be written.
    pub(crate) async fn refuse(&self, conn: &mut PgConnection, error: &LtiError) -> RefusedLaunch {
        let reference_id = self
            .record_refused(conn, error)
            .await
            .inspect_err(|error| error!("Writing the LTI launch log failed: {error:?}"))
            .ok();
        RefusedLaunch::new(error, reference_id)
    }

    async fn record(
        &self,
        conn: &mut PgConnection,
        refusal: Option<LtiErrorCode>,
        detail: Option<&str>,
    ) -> LtiResult<Uuid> {
        let target = self.target.map(|target| target.to_string());
        let detail = detail.map(clean);
        let id = lti_launches::record(
            conn,
            NewLtiLaunch {
                role: self.role,
                registration_id: self.registration_id,
                deployment_id: self.deployment_id,
                message_type: self.message_type.map(LtiMessageType::as_str),
                target: target.as_deref(),
                outcome: match refusal {
                    None => LtiLaunchOutcome::Succeeded,
                    Some(_) => LtiLaunchOutcome::Rejected,
                },
                error_code: refusal.map(LtiErrorCode::as_str),
                error_detail: detail.as_deref(),
                user_id: self.user_id,
                claims: self.claims.as_ref(),
            },
        )
        .await?;
        Ok(id)
    }
}

impl RefusedLaunch {
    /// Tells the server's own log. `reference_id` is the launch log's row, if one was written.
    pub fn new(error: &LtiError, reference_id: Option<Uuid>) -> Self {
        let code = code_of(error);
        match error.rejection() {
            Some(_) => {
                let detail = error.detail().map(clean);
                warn!(%code, ?reference_id, detail, "Refused an LTI launch");
            }
            None => error!(?reference_id, "An LTI launch failed: {error:?}"),
        }
        Self { code, reference_id }
    }
}

/// The code of a refusal, also when the reason is a failure of this server.
fn code_of(error: &LtiError) -> LtiErrorCode {
    error.rejection().unwrap_or(LtiErrorCode::InternalError)
}

/// Details can quote what others sent: at any length, and with NUL, which Postgres cannot store.
fn clean(detail: &str) -> String {
    truncate_utf8_at_boundary(detail, MAX_DETAIL_BYTES).replace(char::is_control, " ")
}

#[cfg(test)]
mod tests {
    use headless_lms_models::insert_data;
    use headless_lms_models::lti::lti_launches::LtiLaunch;
    use headless_lms_models::test_helper::*;
    use serde_json::json;

    use super::*;

    async fn row(conn: &mut PgConnection, id: LtiResult<Uuid>) -> LtiLaunch {
        lti_launches::get_by_id(conn, id.unwrap()).await.unwrap()
    }

    #[tokio::test]
    async fn the_claims_are_stored_with_the_attempt() {
        insert_data!(:tx);
        let claims = json!({ "sub": "42" });
        for claims in [None, Some(claims)] {
            let log = LaunchLog {
                claims: claims.clone(),
                ..LaunchLog::new(LtiRole::Tool)
            };
            let id = log.record_accepted(tx.as_mut()).await;
            let row = row(tx.as_mut(), id).await;
            assert_eq!(row.outcome, LtiLaunchOutcome::Succeeded);
            assert_eq!(row.claims, claims);
        }
    }

    #[tokio::test]
    async fn a_refusal_is_logged_with_its_own_detail_or_else_the_launch_s() {
        insert_data!(:tx);
        let log = LaunchLog {
            detail: Some("noted before".to_string()),
            ..LaunchLog::new(LtiRole::Platform)
        };
        let code = LtiErrorCode::InvalidClaims;
        for (error, detail) in [
            (code.because("no nonce"), "no nonce"),
            (code.into(), "noted before"),
        ] {
            let id = log.record_refused(tx.as_mut(), &error).await;
            let row = row(tx.as_mut(), id).await;
            assert_eq!(row.outcome, LtiLaunchOutcome::Rejected);
            assert_eq!(row.error_code.as_deref(), Some(code.as_str()));
            assert_eq!(row.error_detail.as_deref(), Some(detail));
        }
    }

    #[tokio::test]
    async fn every_detail_is_cleaned() {
        insert_data!(:tx);
        for role in [LtiRole::Tool, LtiRole::Platform] {
            let error = LtiErrorCode::PlatformRefused.because(format!("a\0b\n{}", "ä".repeat(500)));
            let id = LaunchLog::new(role)
                .record_refused(tx.as_mut(), &error)
                .await;
            let detail = row(tx.as_mut(), id).await.error_detail.unwrap();
            assert!(detail.starts_with("a b ä") && detail.len() <= MAX_DETAIL_BYTES);
        }
    }
}
