//! `id_token` validation, and the checks that other signed messages share with it.

use chrono::Utc;
use jsonwebtoken::errors::ErrorKind;
use jsonwebtoken::jwk::{AlgorithmParameters, Jwk, JwkSet, KeyAlgorithm, PublicKeyUse};
use jsonwebtoken::{Algorithm, DecodingKey, Header, Validation};
use secrecy::{ExposeSecret, SecretString};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use super::claims::{JwtClaims, LTI_VERSION, LaunchClaims, ValidatedLaunch};
use super::error_code::LtiErrorCode;
use super::message_type::LtiMessageType;
use super::redaction::redacted_claims;

/// How far the two systems' clocks may differ.
pub(crate) const LEEWAY_SECONDS: i64 = 60;
/// How old a token may be, whatever its `exp` says.
pub(crate) const MAX_TOKEN_AGE_SECONDS: i64 = 60 * 60;

/// What a valid token must carry.
#[derive(Debug, Clone, Copy)]
pub struct Expected<'a> {
    pub issuer: &'a str,
    pub client_id: &'a str,
    /// The nonce issued at login. Single use is the state store's job.
    pub nonce: &'a SecretString,
    /// The deployment ids known under the registration.
    pub deployment_ids: &'a [String],
}

/// The payload of a token whose signature was right. It says that the owner of the key wrote it, and
/// nothing about who that is or whom it is for.
#[derive(Clone, PartialEq, Eq)]
pub struct VerifiedPayload(Value);

impl VerifiedPayload {
    /// Reads typed claims. Logs which claim failed, but not its value.
    pub fn claims<T: DeserializeOwned>(&self) -> Result<T, LtiErrorCode> {
        serde_path_to_error::deserialize(&self.0).map_err(|error| {
            let reason = error.inner().to_string();
            let missing = reason.strip_prefix("missing field ").unwrap_or_default();
            tracing::warn!(at = %error.path(), missing, "A claim of an LTI message could not be read");
            LtiErrorCode::InvalidClaims
        })
    }

    pub(crate) fn as_value(&self) -> &Value {
        &self.0
    }

    /// The untyped claims, which can name a person.
    pub fn into_value(self) -> Value {
        self.0
    }

    #[cfg(test)]
    pub(crate) fn unsigned(claims: Value) -> Self {
        Self(claims)
    }
}

/// Without the claims, which can name a person.
impl std::fmt::Debug for VerifiedPayload {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("VerifiedPayload(..)")
    }
}

/// Checks `iss`, `aud`, `azp`, `exp`, `iat`, `nonce`, deployment and version of an `id_token`. Pure:
/// the caller has resolved the keys and consumes the nonce.
pub fn validate_payload(
    payload: &VerifiedPayload,
    expected: &Expected<'_>,
) -> Result<ValidatedLaunch, LtiErrorCode> {
    validate_payload_at(payload, expected, Utc::now().timestamp())
}

fn validate_payload_at(
    payload: &VerifiedPayload,
    expected: &Expected<'_>,
    now: i64,
) -> Result<ValidatedLaunch, LtiErrorCode> {
    let jwt: JwtClaims = payload.claims()?;
    if jwt.iss != expected.issuer {
        return Err(LtiErrorCode::WrongIssuer);
    }
    check_audience(&jwt, expected.client_id)?;
    check_times(&jwt, now)?;
    let nonce = expected.nonce.expose_secret();
    if nonce.is_empty() || jwt.nonce.as_deref() != Some(nonce) {
        return Err(LtiErrorCode::NonceMismatch);
    }

    let head: MessageHead = payload.claims()?;
    if head.version != LTI_VERSION {
        return Err(LtiErrorCode::UnsupportedVersion);
    }
    match head.message_type.parse()? {
        LtiMessageType::ResourceLinkRequest | LtiMessageType::DeepLinkingRequest => {}
        // A tool sends it to a platform.
        LtiMessageType::DeepLinkingResponse => return Err(LtiErrorCode::UnsupportedMessageType),
    }
    if !expected.deployment_ids.contains(&head.deployment_id) {
        return Err(LtiErrorCode::UnknownDeployment);
    }

    // Any text of the message may be stored or looked up, and Postgres takes no NUL.
    if has_nul(payload.as_value()) {
        return Err(LtiErrorCode::InvalidClaims);
    }
    let claims: LaunchClaims = payload.claims()?;
    if missing_claim(&claims).is_some() {
        return Err(LtiErrorCode::InvalidClaims);
    }
    Ok(into_validated(claims))
}

/// The `kid` a token claims, for resolving keys before validation. Nothing is verified.
pub fn key_id(token: &SecretString) -> Result<String, LtiErrorCode> {
    decode_header(token)?.kid.ok_or(LtiErrorCode::UnknownKey)
}

/// Checks the RS256 signature against the key that the token's `kid` names, and nothing else.
/// Returns the payload.
pub fn verify_signature(
    token: &SecretString,
    keys: &JwkSet,
) -> Result<VerifiedPayload, LtiErrorCode> {
    let kid = key_id(token)?;
    let jwk = keys
        .keys
        .iter()
        .find(|jwk| jwk.common.key_id.as_ref() == Some(&kid) && is_rs256_key(jwk))
        .ok_or(LtiErrorCode::UnknownKey)?;
    decode_with_key(token, jwk)
}

/// Like [`verify_signature`] with the one key a registration has pasted in, whatever `kid` the
/// token names, if any.
pub(crate) fn verify_signature_with_key(
    token: &SecretString,
    key: &Jwk,
) -> Result<VerifiedPayload, LtiErrorCode> {
    decode_header(token)?;
    decode_with_key(token, key)
}

fn decode_with_key(token: &SecretString, jwk: &Jwk) -> Result<VerifiedPayload, LtiErrorCode> {
    let key = DecodingKey::from_jwk(jwk).map_err(|_| LtiErrorCode::KeySetUnreachable)?;

    // The time and audience checks need our own error codes, so the library must skip them.
    let mut validation = Validation::new(Algorithm::RS256);
    validation.required_spec_claims.clear();
    validation.validate_exp = false;
    validation.validate_aud = false;

    jsonwebtoken::decode::<Value>(token.expose_secret(), &key, &validation)
        .map(|data| VerifiedPayload(data.claims))
        .map_err(|error| match error.kind() {
            ErrorKind::InvalidSignature => LtiErrorCode::BadSignature,
            ErrorKind::InvalidRsaKey(_) | ErrorKind::InvalidKeyFormat => {
                LtiErrorCode::KeySetUnreachable
            }
            _ => LtiErrorCode::MalformedToken,
        })
}

/// Checks that the message is meant for `receiver`. Other audiences need an `azp` that names it.
pub fn check_audience(jwt: &JwtClaims, receiver: &str) -> Result<(), LtiErrorCode> {
    let audiences = jwt.aud.as_slice();
    let authorized = match &jwt.azp {
        Some(azp) => azp == receiver,
        None => audiences.iter().all(|audience| audience == receiver),
    };
    if authorized && audiences.iter().any(|audience| audience == receiver) {
        Ok(())
    } else {
        Err(LtiErrorCode::WrongAudience)
    }
}

/// Checks `exp` and `iat` against `now`, in seconds since the epoch.
pub fn check_times(jwt: &JwtClaims, now: i64) -> Result<(), LtiErrorCode> {
    if jwt.exp <= now - LEEWAY_SECONDS {
        return Err(LtiErrorCode::TokenExpired);
    }
    if jwt.iat > now + LEEWAY_SECONDS || jwt.iat < now - MAX_TOKEN_AGE_SECONDS {
        return Err(LtiErrorCode::ClockSkew);
    }
    Ok(())
}

/// What decides whether the rest of the message can be read.
#[derive(Deserialize)]
struct MessageHead {
    #[serde(rename = "https://purl.imsglobal.org/spec/lti/claim/version")]
    version: String,
    #[serde(rename = "https://purl.imsglobal.org/spec/lti/claim/message_type")]
    message_type: String,
    #[serde(rename = "https://purl.imsglobal.org/spec/lti/claim/deployment_id")]
    deployment_id: String,
}

fn decode_header(token: &SecretString) -> Result<Header, LtiErrorCode> {
    let header = jsonwebtoken::decode_header(token.expose_secret())
        .map_err(|_| LtiErrorCode::MalformedToken)?;
    // `crit` names extensions the receiver must understand, and this one knows none.
    if header.alg != Algorithm::RS256 || header.crit.is_some() {
        return Err(LtiErrorCode::MalformedToken);
    }
    Ok(header)
}

fn is_rs256_key(jwk: &Jwk) -> bool {
    matches!(jwk.algorithm, AlgorithmParameters::RSA(_))
        && matches!(jwk.common.key_algorithm, None | Some(KeyAlgorithm::RS256))
        && matches!(
            jwk.common.public_key_use,
            None | Some(PublicKeyUse::Signature)
        )
}

/// The first claim that the message type requires and the message does not have in a usable form.
pub(crate) fn missing_claim(claims: &LaunchClaims) -> Option<&'static str> {
    let required = match claims.message_type {
        LtiMessageType::ResourceLinkRequest => vec![
            ("resource_link", claims.resource_link.is_some()),
            ("roles", claims.roles.is_some()),
            ("target_link_uri", claims.target_link_uri.is_some()),
        ],
        LtiMessageType::DeepLinkingRequest => {
            let settings = claims.deep_linking_settings.as_ref();
            vec![
                ("deep_linking_settings", settings.is_some()),
                (
                    "deep_link_return_url",
                    settings.is_some_and(|it| is_web_url(&it.deep_link_return_url)),
                ),
            ]
        }
        LtiMessageType::DeepLinkingResponse => return Some("message_type"),
    };
    required
        .into_iter()
        .find_map(|(name, is_present)| (!is_present).then_some(name))
}

fn has_nul(value: &Value) -> bool {
    match value {
        Value::String(text) => text.contains('\0'),
        Value::Array(items) => items.iter().any(has_nul),
        Value::Object(fields) => fields
            .iter()
            .any(|(name, value)| name.contains('\0') || has_nul(value)),
        Value::Null | Value::Bool(_) | Value::Number(_) => false,
    }
}

/// Other schemes, such as `javascript:`, must not reach a link or a form.
fn is_web_url(text: &str) -> bool {
    url::Url::parse(text).is_ok_and(|url| matches!(url.scheme(), "http" | "https"))
}

fn into_validated(claims: LaunchClaims) -> ValidatedLaunch {
    let redacted_claims = redacted_claims(&claims);
    let presentation = claims.launch_presentation.unwrap_or_default();
    ValidatedLaunch {
        redacted_claims,
        message_type: claims.message_type,
        deployment_id: claims.deployment_id,
        sub: claims.sub,
        roles: claims.roles.unwrap_or_default(),
        resource_link: claims.resource_link,
        context: claims.context,
        custom: claims.custom,
        return_url: presentation.return_url.filter(|url| is_web_url(url)),
        locale: presentation.locale,
        platform_name: claims.tool_platform.and_then(|platform| platform.name),
        identity: claims.identity,
        deep_linking_settings: claims.deep_linking_settings,
        ags: claims.ags,
    }
}

#[cfg(test)]
mod tests;
