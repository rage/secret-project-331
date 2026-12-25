use headless_lms_models::secret::OutboundSecret;
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct TokenResponse {
    pub access_token: OutboundSecret,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id_token: Option<OutboundSecret>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refresh_token: Option<OutboundSecret>,
    pub token_type: String,
    pub expires_in: u32,
    /// The granted scopes, which may be narrower than the requested ones (RFC 6749 §5.1).
    pub scope: String,
}
