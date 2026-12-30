//! Tries a platform's services without changing anything there, for an admin who sets one up.

use chrono::{DateTime, Utc};
use headless_lms_base::error::backend_error::BackendError;
use headless_lms_models::ModelErrorType;
use headless_lms_models::lti::lti_delivery_pauses;
use headless_lms_models::lti::lti_platform_registrations::LtiPlatformRegistration;
use headless_lms_models::lti::lti_service_calls::{self, LtiPlatformService};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use url::Url;
use utoipa::ToSchema;

use super::line_items::read_scope;
use super::token_client::{
    FailureCause, NOT_ON_PLATFORM, PlatformClient, PlatformRequest, RequestContent, RequestError,
};
use crate::error::LtiResult;
use crate::protocol::ags::{LINE_ITEM_CONTAINER_MEDIA_TYPE, LINE_ITEM_MEDIA_TYPE, SCOPE_SCORE};

/// What trying one service showed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum LtiConnectionCheckOutcome {
    Works,
    /// No launch has told an address that may be used.
    NotCaptured,
    /// The platform has no access token URL, or offered no scope to read the address.
    NotOffered,
    /// The platform answered no.
    Refused,
    /// No usable answer, or no access token.
    Unavailable,
    /// The request limit is used up.
    Postponed,
    InternalError,
}

/// The result for one service, for the admin.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct LtiServiceCheck {
    pub outcome: LtiConnectionCheckOutcome,
    /// As in the service call log.
    pub error_message: Option<String>,
    /// When a postponed check can be made.
    pub retry_at: Option<DateTime<Utc>>,
}

impl LtiServiceCheck {
    fn of(outcome: LtiConnectionCheckOutcome) -> Self {
        Self {
            outcome,
            error_message: None,
            retry_at: None,
        }
    }

    fn from_result<T>(result: Result<T, RequestError>) -> Self {
        use LtiConnectionCheckOutcome as Outcome;
        match result {
            Ok(_) => Self::of(Outcome::Works),
            Err(RequestError::Failed(failure)) => {
                let is_refused = failure.cause != FailureCause::Platform && failure.is_refusal();
                Self {
                    error_message: Some(failure.message),
                    ..Self::of(if is_refused {
                        Outcome::Refused
                    } else {
                        Outcome::Unavailable
                    })
                }
            }
            Err(RequestError::Postponed { until }) => Self {
                retry_at: Some(until),
                ..Self::of(Outcome::Postponed)
            },
            Err(RequestError::NotOnPlatform) => Self {
                error_message: Some(NOT_ON_PLATFORM.to_string()),
                ..Self::of(Outcome::NotCaptured)
            },
            Err(RequestError::Internal(err)) => {
                tracing::error!("Checking an LTI platform failed: {err}");
                Self::of(Outcome::InternalError)
            }
        }
    }
}

/// The results for everything that sending scores to a platform needs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct LtiConnectionCheck {
    /// `false` if the registration lacks the values a check needs. Nothing was tried then.
    pub is_complete: bool,
    /// A new access token for sending scores. No score is sent.
    pub token: LtiServiceCheck,
    pub line_items: LtiServiceCheck,
}

/// Reads what the latest launches gave addresses for. If everything works, a pause of the platform
/// ends early.
pub async fn check_connection(
    pool: &PgPool,
    client: PlatformClient,
    registration: &LtiPlatformRegistration,
) -> LtiResult<LtiConnectionCheck> {
    let client = &client.ignoring_pauses();
    match registration.endpoints() {
        Ok(endpoints) if endpoints.auth_token_url.is_none() => {
            let not_offered = LtiServiceCheck::of(LtiConnectionCheckOutcome::NotOffered);
            return Ok(LtiConnectionCheck {
                is_complete: true,
                token: not_offered.clone(),
                line_items: not_offered,
            });
        }
        Ok(_) => {}
        Err(err) if matches!(err.error_type(), ModelErrorType::PreconditionFailed) => {
            let not_tried = LtiServiceCheck::of(LtiConnectionCheckOutcome::NotCaptured);
            return Ok(LtiConnectionCheck {
                is_complete: false,
                token: not_tried.clone(),
                line_items: not_tried,
            });
        }
        Err(err) => return Err(err.into()),
    }
    let mut conn = pool.acquire().await?;
    let urls = lti_service_calls::get_latest_service_urls(&mut conn, registration.id).await?;
    // Not held during the requests, which may take long.
    drop(conn);

    let (line_items, line_items_type, offered) = match urls.line_items_url {
        Some(container) => (
            Some(with_limit(&container)),
            LINE_ITEM_CONTAINER_MEDIA_TYPE,
            urls.line_items_scopes,
        ),
        None => (
            urls.line_item_url,
            LINE_ITEM_MEDIA_TYPE,
            urls.line_item_scopes,
        ),
    };
    let line_items_scope = read_scope(&offered.unwrap_or_default());
    let (token, line_items) = tokio::join!(
        client.request_new_token(registration, &[SCOPE_SCORE]),
        read(
            client,
            registration,
            line_items_scope,
            line_items_type,
            line_items.as_deref(),
        ),
    );
    let token = LtiServiceCheck::from_result(token);

    use LtiConnectionCheckOutcome::{NotCaptured, NotOffered, Works};
    let everything_works =
        token.outcome == Works && matches!(line_items.outcome, Works | NotCaptured | NotOffered);
    if everything_works {
        let mut conn = pool.acquire().await?;
        lti_delivery_pauses::end(&mut conn, registration.id, None).await?;
    }
    Ok(LtiConnectionCheck {
        is_complete: true,
        token,
        line_items,
    })
}

/// Reads line items. Not tried without an address or an offered scope. Only the status counts.
async fn read(
    client: &PlatformClient,
    registration: &LtiPlatformRegistration,
    scope: Option<&str>,
    accept: &str,
    url: Option<&str>,
) -> LtiServiceCheck {
    let Some(url) = url else {
        return LtiServiceCheck::of(LtiConnectionCheckOutcome::NotCaptured);
    };
    let Some(scope) = scope else {
        return LtiServiceCheck::of(LtiConnectionCheckOutcome::NotOffered);
    };
    let request = PlatformRequest {
        service: LtiPlatformService::LineItems,
        score_id: None,
        content: RequestContent::Get { accept },
        max_response_bytes: 0,
        body_problem: |_| None,
    };
    let result = client
        .send_authorized(registration, &[scope], url, request)
        .await;
    LtiServiceCheck::from_result(result)
}

/// Asks for one row, so that the platform does little work, unless its own query already has a limit.
fn with_limit(url: &str) -> String {
    let Ok(mut url) = Url::parse(url) else {
        return url.to_string();
    };
    if !url.query_pairs().any(|(name, _)| name == "limit") {
        url.query_pairs_mut().append_pair("limit", "1");
    }
    url.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_limit_is_added_to_the_platforms_own_query() {
        for (url, limited) in [
            (
                "https://lms.example/lineitems?type_id=1",
                "https://lms.example/lineitems?type_id=1&limit=1",
            ),
            (
                "https://lms.example/lineitems?limit=50",
                "https://lms.example/lineitems?limit=50",
            ),
            ("not a url", "not a url"),
        ] {
            assert_eq!(with_limit(url), limited);
        }
    }
}
