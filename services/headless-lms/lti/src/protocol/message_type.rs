//! The `message_type` claim.

use std::fmt::Display;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::error_code::LtiErrorCode;

/// What a signed message asks for or answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
pub enum LtiMessageType {
    #[serde(rename = "LtiResourceLinkRequest")]
    ResourceLinkRequest,
    #[serde(rename = "LtiDeepLinkingRequest")]
    DeepLinkingRequest,
    #[serde(rename = "LtiDeepLinkingResponse")]
    DeepLinkingResponse,
}

impl LtiMessageType {
    /// The value of the claim.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ResourceLinkRequest => "LtiResourceLinkRequest",
            Self::DeepLinkingRequest => "LtiDeepLinkingRequest",
            Self::DeepLinkingResponse => "LtiDeepLinkingResponse",
        }
    }
}

impl Display for LtiMessageType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for LtiMessageType {
    type Err = LtiErrorCode;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        [
            Self::ResourceLinkRequest,
            Self::DeepLinkingRequest,
            Self::DeepLinkingResponse,
        ]
        .into_iter()
        .find(|message_type| message_type.as_str() == s)
        .ok_or(LtiErrorCode::UnsupportedMessageType)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn message_types_round_trip_as_text_and_json() {
        for text in [
            "LtiResourceLinkRequest",
            "LtiDeepLinkingRequest",
            "LtiDeepLinkingResponse",
        ] {
            let message_type: LtiMessageType = text.parse().unwrap();
            assert_eq!(message_type.as_str(), text);
            assert_eq!(serde_json::to_value(message_type).unwrap(), text);
        }
        assert_eq!(
            "basic-lti-launch-request".parse::<LtiMessageType>(),
            Err(LtiErrorCode::UnsupportedMessageType)
        );
    }
}
