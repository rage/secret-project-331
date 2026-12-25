//! Stable codes for every rejection, used in the launch log, on error pages and in tests.

use std::fmt::Display;

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

// `$code` is a `tt` because utoipa does not see a serde rename passed on as a `literal`.
macro_rules! lti_error_codes {
    ($($(#[doc = $doc:literal])+ $variant:ident => $code:tt,)+) => {
        /// Why an LTI message was refused. Codes are stored and shown to users: never rename one.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
        pub enum LtiErrorCode {
            $($(#[doc = $doc])+ #[serde(rename = $code)] $variant,)+
        }

        impl LtiErrorCode {
            pub const ALL: &'static [Self] = &[$(Self::$variant,)+];

            /// The code as it is stored and shown. Must stay the same: the launch log has old ones.
            pub fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $code,)+
                }
            }
        }
    };
}

lti_error_codes! {
    /// No registration has this issuer and client id.
    UnknownRegistration => "unknown_registration",
    /// The registration is pending or deactivated.
    RegistrationInactive => "registration_inactive",
    /// The deployment id is not known under the registration.
    UnknownDeployment => "unknown_deployment",
    /// The other system's key set could not be fetched or parsed.
    KeySetUnreachable => "key_set_unreachable",
    /// The token has no `kid`, or the key set has no key for it. Never with a pasted public key.
    UnknownKey => "unknown_key",
    /// The token is not a well-formed JWT with the expected algorithm.
    MalformedToken => "malformed_token",
    /// The signature does not verify.
    BadSignature => "bad_signature",
    /// `iss` is not the expected issuer.
    WrongIssuer => "wrong_issuer",
    /// `aud` or `azp` does not name the expected client.
    WrongAudience => "wrong_audience",
    /// `exp` has passed.
    TokenExpired => "token_expired",
    /// `iat` is too far from this server's clock.
    ClockSkew => "clock_skew",
    /// `nonce` is missing or not the one issued.
    NonceMismatch => "nonce_mismatch",
    /// `nonce` was already used.
    NonceReplayed => "nonce_replayed",
    /// `jti` was already used.
    JtiReplayed => "jti_replayed",
    /// `state` is missing, unknown or expired.
    StateMissing => "state_missing",
    /// `state` belongs to another browser.
    StateMismatch => "state_mismatch",
    /// The one-time code of the continue page is unknown, used or expired.
    LaunchExpired => "launch_expired",
    /// The platform answered the login with an error instead of a token.
    PlatformRefused => "platform_refused",
    /// The LTI version is not 1.3.0.
    UnsupportedVersion => "unsupported_version",
    /// The message type is not handled.
    UnsupportedMessageType => "unsupported_message_type",
    /// A required claim is missing or has the wrong shape.
    InvalidClaims => "invalid_claims",
    /// `custom.target` is missing or not a valid target.
    InvalidTarget => "invalid_target",
    /// The target does not exist or is deleted.
    TargetNotFound => "target_not_found",
    /// The target is not published to this registration.
    TargetNotPublished => "target_not_published",
    /// The account and the external identity are already linked to others.
    AccountConflict => "account_conflict",
    /// `login_hint` does not match the signed-in user.
    LoginHintMismatch => "login_hint_mismatch",
    /// `redirect_uri` is not registered for the tool.
    RedirectUriMismatch => "redirect_uri_mismatch",
    /// The launch record in `lti_message_hint` is unknown or expired.
    UnknownLaunch => "unknown_launch",
    /// The deep linking `data` value is missing, unknown, expired or used.
    InvalidDeepLinkingData => "invalid_deep_linking_data",
    /// More content items were returned than were asked for or can be added at once.
    TooManyItems => "too_many_items",
    /// Nobody is signed in here.
    NotSignedIn => "not_signed_in",
    /// The tool is not deployed for the course, or no longer is.
    ToolNotAvailable => "tool_not_available",
    /// The sender goes over a rate limit.
    TooManyRequests => "too_many_requests",
    /// Something failed on this server.
    InternalError => "internal_error",
}

/// What a learner can do about a refusal. Many codes share one; the code itself is for support.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum LtiProblem {
    /// Used or too old: open the link again.
    Expired,
    /// The platform answered with an error: log in there again.
    PlatformRefused,
    /// The two systems do not know each other.
    NotConnected,
    /// Missing, or not available from there.
    Content,
    /// The wrong account, or none.
    Account,
    /// The other system sent something wrong.
    InvalidRequest,
    /// Wait a while.
    TooManyRequests,
    /// Our own failure.
    Internal,
}

impl LtiProblem {
    /// The name that the API gives the problem.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Expired => "expired",
            Self::PlatformRefused => "platform_refused",
            Self::NotConnected => "not_connected",
            Self::Content => "content",
            Self::Account => "account",
            Self::InvalidRequest => "invalid_request",
            Self::TooManyRequests => "too_many_requests",
            Self::Internal => "internal",
        }
    }
}

impl LtiErrorCode {
    /// What to tell the person whose launch was refused.
    pub fn problem(self) -> LtiProblem {
        match self {
            Self::TokenExpired
            | Self::NonceReplayed
            | Self::JtiReplayed
            | Self::StateMissing
            | Self::StateMismatch
            | Self::LaunchExpired
            | Self::UnknownLaunch
            | Self::InvalidDeepLinkingData => LtiProblem::Expired,
            Self::PlatformRefused => LtiProblem::PlatformRefused,
            Self::UnknownRegistration | Self::RegistrationInactive | Self::UnknownDeployment => {
                LtiProblem::NotConnected
            }
            Self::InvalidTarget
            | Self::TargetNotFound
            | Self::TargetNotPublished
            | Self::ToolNotAvailable => LtiProblem::Content,
            Self::AccountConflict | Self::LoginHintMismatch | Self::NotSignedIn => {
                LtiProblem::Account
            }
            Self::KeySetUnreachable
            | Self::UnknownKey
            | Self::MalformedToken
            | Self::BadSignature
            | Self::WrongIssuer
            | Self::WrongAudience
            | Self::ClockSkew
            // The state before it was good, so the link is neither used nor old.
            | Self::NonceMismatch
            | Self::UnsupportedVersion
            | Self::UnsupportedMessageType
            | Self::InvalidClaims
            | Self::RedirectUriMismatch
            | Self::TooManyItems => LtiProblem::InvalidRequest,
            Self::TooManyRequests => LtiProblem::TooManyRequests,
            Self::InternalError => LtiProblem::Internal,
        }
    }
}

/// A refusal as our own pages show it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct LtiRefusal {
    pub error_code: LtiErrorCode,
    pub problem: LtiProblem,
    /// The `lti_launches` row.
    pub reference_id: Uuid,
}

impl LtiRefusal {
    /// A refusal to show. `reference_id` is the row in the launch log that has the details.
    pub fn new(error_code: LtiErrorCode, reference_id: Uuid) -> Self {
        Self {
            error_code,
            problem: error_code.problem(),
            reference_id,
        }
    }
}

impl Display for LtiErrorCode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use utoipa::PartialSchema;

    use super::*;

    #[test]
    fn codes_are_the_same_as_text_and_json() {
        for code in LtiErrorCode::ALL {
            assert_eq!(serde_json::to_value(code).unwrap(), code.as_str());
            let problem = code.problem();
            assert_eq!(serde_json::to_value(problem).unwrap(), problem.as_str());
        }
    }

    #[test]
    fn the_schema_lists_the_serialized_codes() {
        let schema = serde_json::to_value(LtiErrorCode::schema()).unwrap();
        assert_eq!(
            schema["enum"],
            serde_json::to_value(LtiErrorCode::ALL).unwrap()
        );
    }
}
