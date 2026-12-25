//! Score POSTs to a platform's line items.

use headless_lms_base::error::backend_error::BackendError;
use headless_lms_models::lti::lti_platform_registrations::LtiPlatformRegistration;
use headless_lms_models::lti::lti_service_calls::LtiPlatformService;
use uuid::Uuid;

use super::token_client::{PlatformClient, PlatformRequest, RequestContent, RequestError};
use crate::error::{LtiError, LtiErrorType};
use crate::protocol::ags::{SCOPE_SCORE, SCORE_MEDIA_TYPE, Score, scores_url};

/// Sends one learner's score to the line item.
pub(crate) async fn post_score(
    client: &PlatformClient,
    registration: &LtiPlatformRegistration,
    score_id: Uuid,
    line_item_url: &str,
    score: &Score,
) -> Result<(), RequestError> {
    let body = serde_json::to_string(score).map_err(|err| {
        LtiError::new(
            LtiErrorType::Configuration,
            "Serializing a score failed",
            Some(err.into()),
        )
    })?;
    let request = PlatformRequest {
        service: LtiPlatformService::Scores,
        score_id: Some(score_id),
        content: RequestContent::Post {
            accept: "application/json",
            content_type: SCORE_MEDIA_TYPE,
            body: &body,
        },
        max_response_bytes: 0,
        body_problem: |_| None,
    };
    client
        .send_authorized(
            registration,
            &[SCOPE_SCORE],
            &scores_url(line_item_url),
            request,
        )
        .await?;
    Ok(())
}
