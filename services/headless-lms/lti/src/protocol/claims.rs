//! Claims of signed messages, with their full names on the wire.

use std::collections::BTreeMap;

use chrono::{DateTime, TimeDelta, Utc};
use headless_lms_utils::secret_string::serialize_exposed_option;
use secrecy::SecretString;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Number, Value};

use super::ags::AgsEndpointClaim;
use super::deep_linking::DeepLinkingSettings;
use super::external_id::ExternalId;
use super::message_type::LtiMessageType;
use super::roles::LtiClaimedRole;

/// The only supported value of the `version` claim.
pub const LTI_VERSION: &str = "1.3.0";

/// The claims of an `id_token` that passed [`super::validation::validate_payload`].
#[derive(Clone)]
pub struct ValidatedLaunch {
    pub message_type: LtiMessageType,
    pub deployment_id: String,
    /// `None` for an anonymous launch. See [`Self::connectable_sub`].
    pub sub: Option<ExternalId>,
    pub roles: Vec<LtiClaimedRole>,
    /// Always present in a resource link request.
    pub resource_link: Option<ResourceLinkClaim>,
    pub context: Option<ContextClaim>,
    pub custom: BTreeMap<String, String>,
    /// Always http or https, so it is safe to link to.
    pub return_url: Option<String>,
    /// The language the platform showed. Unchecked text.
    pub locale: Option<String>,
    /// The platform's own display name, if it sent one.
    pub platform_name: Option<String>,
    pub identity: ClaimedIdentity,
    /// Always present in a deep linking request, with an http or https return URL.
    pub deep_linking_settings: Option<DeepLinkingSettings>,
    /// Where to send scores.
    pub ags: Option<AgsEndpointClaim>,
    /// For the launch log, see [`super::redaction::redacted_claims`].
    pub redacted_claims: Value,
}

impl ValidatedLaunch {
    /// The platform's user, unless there is nobody to connect an account to: the launch is anonymous or
    /// by a user that the platform made up for a preview.
    pub fn connectable_sub(&self) -> Option<&ExternalId> {
        self.sub
            .as_ref()
            .filter(|_| !LtiClaimedRole::has_test_user(&self.roles))
    }
}

/// The claims every signed message shares.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JwtClaims {
    pub iss: String,
    pub aud: Audience,
    /// Required when `aud` names anyone but the receiver.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub azp: Option<String>,
    #[serde(deserialize_with = "numeric_date")]
    pub exp: i64,
    #[serde(deserialize_with = "numeric_date")]
    pub iat: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nonce: Option<String>,
}

impl JwtClaims {
    /// The `iat` for a message signed now: some receivers refuse one that is ahead of their clock.
    pub(crate) fn issued_at(now: DateTime<Utc>) -> i64 {
        (now - TimeDelta::seconds(5)).timestamp()
    }
}

/// `aud`, which may be one string or an array.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Audience {
    One(String),
    Many(Vec<String>),
}

impl Audience {
    pub(crate) fn as_slice(&self) -> &[String] {
        match self {
            Self::One(audience) => std::slice::from_ref(audience),
            Self::Many(audiences) => audiences,
        }
    }
}

/// The claims of a tool's `client_assertion` to the token endpoint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientAssertionClaims {
    /// `iss` is the client id and `aud` the token endpoint.
    #[serde(flatten)]
    pub jwt: JwtClaims,
    /// The client id.
    pub sub: String,
    pub jti: String,
}

/// The claims of a launch `id_token` as sent. No `Debug`, because custom parameters can hold names.
#[derive(Clone, Serialize, Deserialize)]
pub struct LaunchClaims {
    #[serde(flatten)]
    pub jwt: JwtClaims,
    /// `None` for an anonymous launch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sub: Option<ExternalId>,
    #[serde(flatten)]
    pub identity: ClaimedIdentity,
    #[serde(rename = "https://purl.imsglobal.org/spec/lti/claim/message_type")]
    pub message_type: LtiMessageType,
    #[serde(rename = "https://purl.imsglobal.org/spec/lti/claim/version")]
    pub version: String,
    #[serde(rename = "https://purl.imsglobal.org/spec/lti/claim/deployment_id")]
    pub deployment_id: String,
    #[serde(
        rename = "https://purl.imsglobal.org/spec/lti/claim/target_link_uri",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub target_link_uri: Option<String>,
    /// Must be sent, even if empty, except in deep linking.
    #[serde(
        rename = "https://purl.imsglobal.org/spec/lti/claim/roles",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub roles: Option<Vec<LtiClaimedRole>>,
    #[serde(
        rename = "https://purl.imsglobal.org/spec/lti/claim/resource_link",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub resource_link: Option<ResourceLinkClaim>,
    #[serde(
        rename = "https://purl.imsglobal.org/spec/lti/claim/context",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub context: Option<ContextClaim>,
    #[serde(
        rename = "https://purl.imsglobal.org/spec/lti/claim/custom",
        default,
        deserialize_with = "custom_parameters",
        skip_serializing_if = "BTreeMap::is_empty"
    )]
    pub custom: BTreeMap<String, String>,
    #[serde(
        rename = "https://purl.imsglobal.org/spec/lti/claim/launch_presentation",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub launch_presentation: Option<LaunchPresentationClaim>,
    #[serde(
        rename = "https://purl.imsglobal.org/spec/lti/claim/tool_platform",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub tool_platform: Option<ToolPlatformClaim>,
    #[serde(
        rename = "https://purl.imsglobal.org/spec/lti-dl/claim/deep_linking_settings",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub deep_linking_settings: Option<DeepLinkingSettings>,
    #[serde(
        rename = "https://purl.imsglobal.org/spec/lti-ags/claim/endpoint",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub ags: Option<AgsEndpointClaim>,
}

/// The link that was opened. Titles can hold HTML of the other system: show them as plain text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResourceLinkClaim {
    pub id: ExternalId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// The course that the launch comes from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContextClaim {
    pub id: ExternalId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Such as [`ContextClaim::COURSE_OFFERING`]. Some platforms send short names instead of URIs.
    #[serde(rename = "type", default, skip_serializing_if = "Option::is_none")]
    pub types: Option<Vec<String>>,
}

impl ContextClaim {
    pub const COURSE_OFFERING: &'static str =
        "http://purl.imsglobal.org/vocab/lis/v2/course#CourseOffering";
}

/// How the tool is shown, and the way back.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LaunchPresentationClaim {
    /// `frame`, `iframe` or `window`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub document_target: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub locale: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub return_url: Option<String>,
}

/// The platform's description of itself. Nothing here proves which platform it is.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolPlatformClaim {
    /// A stable id of the platform instance. Required by the specification.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guid: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub product_family_code: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
}

/// Name and email as claimed. Kept in Redis for a few hours at most, never in the database or a log.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ClaimedIdentity {
    #[serde(
        default,
        serialize_with = "serialize_exposed_option",
        skip_serializing_if = "Option::is_none"
    )]
    pub name: Option<SecretString>,
    #[serde(
        default,
        serialize_with = "serialize_exposed_option",
        skip_serializing_if = "Option::is_none"
    )]
    pub given_name: Option<SecretString>,
    #[serde(
        default,
        serialize_with = "serialize_exposed_option",
        skip_serializing_if = "Option::is_none"
    )]
    pub family_name: Option<SecretString>,
    #[serde(
        default,
        serialize_with = "serialize_exposed_option",
        skip_serializing_if = "Option::is_none"
    )]
    pub email: Option<SecretString>,
}

/// Seconds since the epoch. RFC 7519 allows fractions, which are dropped.
fn numeric_date<'de, D: Deserializer<'de>>(deserializer: D) -> Result<i64, D::Error> {
    let number = Number::deserialize(deserializer)?;
    number
        .as_i64()
        .or_else(|| number.as_f64().map(|seconds| seconds as i64))
        .ok_or_else(|| serde::de::Error::custom("not a numeric date"))
}

/// Numbers and booleans become text; other non-strings are dropped, so that a parameter this app
/// does not read cannot fail a launch. An empty array is how PHP writes an empty map.
pub(crate) fn custom_parameters<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<BTreeMap<String, String>, D::Error> {
    let parameters = match Value::deserialize(deserializer)? {
        Value::Object(parameters) => parameters,
        Value::Null => return Ok(BTreeMap::new()),
        Value::Array(items) if items.is_empty() => return Ok(BTreeMap::new()),
        _ => {
            return Err(serde::de::Error::custom(
                "custom parameters are not an object",
            ));
        }
    };
    Ok(parameters
        .into_iter()
        .filter_map(|(name, value)| match value {
            Value::String(text) => Some((name, text)),
            Value::Number(number) => Some((name, number.to_string())),
            Value::Bool(flag) => Some((name, flag.to_string())),
            Value::Null | Value::Array(_) | Value::Object(_) => None,
        })
        .collect())
}
