//! The ALTCHA proof of work that the anonymous account forms require: the browser solves a challenge
//! from [`create_challenge`], and the form handler redeems the solution with [`verify_and_spend`].
//!
//! Each challenge is signed with what it is for, so a solution is accepted only by that form.
//! Exercise answers use the same challenges through [`crate::domain::answer_proof`].

use std::collections::BTreeMap;
use std::ops::RangeInclusive;

use altcha::{Challenge, CreateChallengeOptions, Payload, Solution, VerifySolutionOptions};
use base64::Engine;
use chrono::Duration;
use headless_lms_models::altcha_spent_challenges;
use secrecy::ExposeSecret;
use utoipa::ToSchema;

use crate::config::server_runtime_config;
use crate::prelude::*;

pub(crate) const ALGORITHM: &str = "PBKDF2/SHA-256";
const CHALLENGE_LIFETIME_MINUTES: i64 = 10;
/// The browser derives a key for every counter up to the secret one, so the work is the counter
/// times the cost.
const COUNTER_RANGE: RangeInclusive<u32> = 2_000..=5_000;
const TEST_MODE_COUNTER_RANGE: RangeInclusive<u32> = 1..=10;
const EXPIRED_CLEANUP_PROBABILITY: f64 = 0.01;

/// What a challenge may be redeemed for.
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone, Copy, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ChallengePurpose {
    Signup,
    PasswordReset,
}

/// What a challenge is issued for.
pub struct ChallengeContext {
    pub purpose: ChallengePurpose,
}

/// A fresh signed challenge for the form widget to solve.
pub async fn create_challenge(context: ChallengeContext) -> anyhow::Result<Challenge> {
    // Deterministic mode derives the key here, which is too slow for the async executor.
    web::block(move || create_challenge_blocking(&context)).await?
}

fn create_challenge_blocking(context: &ChallengeContext) -> anyhow::Result<Challenge> {
    let config = server_runtime_config();
    let counter_range = if config.test_mode {
        TEST_MODE_COUNTER_RANGE
    } else {
        COUNTER_RANGE
    };
    let mut data = BTreeMap::new();
    data.insert(
        "purpose".to_string(),
        serde_json::to_value(context.purpose)?,
    );
    sign_challenge(
        config.altcha_hmac_secret.expose_secret(),
        config.altcha_cost,
        rand::rng().random_range(counter_range),
        data,
        Utc::now() + Duration::minutes(CHALLENGE_LIFETIME_MINUTES),
    )
}

/// A deterministic challenge whose solution is `counter`, signed with `secret`. Derives one key at
/// `cost`, so call it off the async executor.
pub(crate) fn sign_challenge(
    secret: &str,
    cost: u32,
    counter: u32,
    data: BTreeMap<String, serde_json::Value>,
    expires_at: DateTime<Utc>,
) -> anyhow::Result<Challenge> {
    Ok(altcha::create_challenge(CreateChallengeOptions {
        algorithm: ALGORITHM.to_string(),
        cost,
        counter: Some(counter),
        data: Some(data),
        expires_at: Some(expires_at.timestamp()),
        hmac_signature_secret: Some(secret.to_string()),
        hmac_key_signature_secret: Some(key_signature_secret(secret)),
        ..Default::default()
    })?)
}

/// Signs the expected key, so a solution is checked with one HMAC instead of a key derivation.
fn key_signature_secret(secret: &str) -> String {
    format!("{secret}:key")
}

/// Accepts `payload`, the widget's base64 solution, once, for `purpose`. Errors with a generic
/// `BadRequest` when it is malformed, for another purpose, expired, wrongly solved or already
/// redeemed. Accepts the empty solution the plain-HTTP development host sends in test mode.
///
/// Call it before the handler looks at anything else, so a refusal reveals nothing about accounts.
pub async fn verify_and_spend(
    conn: &mut PgConnection,
    payload: &str,
    purpose: ChallengePurpose,
) -> Result<(), ControllerError> {
    if payload.is_empty() && server_runtime_config().test_mode {
        // Browsers refuse to solve on the plain-HTTP development host; the form sends nothing there.
        return Ok(());
    }
    let secret = server_runtime_config().altcha_hmac_secret.expose_secret();
    let (challenge, _) = decode_and_verify(payload, secret).ok_or_else(refusal)?;
    let signature = challenge.signature.clone().ok_or_else(refusal)?;
    let signed_purpose = challenge
        .parameters
        .data
        .as_ref()
        .and_then(|data| data.get("purpose"))
        .and_then(|value| serde_json::from_value::<ChallengePurpose>(value.clone()).ok());
    if signed_purpose != Some(purpose) {
        return Err(refusal());
    }
    let expires_at = challenge
        .parameters
        .expires_at
        .and_then(|timestamp| DateTime::from_timestamp(timestamp, 0))
        .ok_or_else(refusal)?;
    delete_expired_occasionally(conn).await?;
    if !altcha_spent_challenges::try_spend(conn, &signature, expires_at).await? {
        return Err(refusal());
    }
    Ok(())
}

/// Decodes the widget's base64 `payload` and checks signature, expiry and solution. `None` if any
/// fails. Cheap: the key is checked against its signature, not derived again. The challenge's signed
/// data is still the caller's to check.
pub(crate) fn decode_and_verify(payload: &str, secret: &str) -> Option<(Challenge, Solution)> {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(payload)
        .ok()?;
    let payload: Payload = serde_json::from_slice(&bytes).ok()?;
    let mut options =
        VerifySolutionOptions::new(&payload.challenge, &payload.solution, secret.to_string());
    options.hmac_key_signature_secret = Some(key_signature_secret(secret));
    let result = altcha::verify_solution(options).ok()?;
    result
        .verified
        .then_some((payload.challenge, payload.solution))
}

fn refusal() -> ControllerError {
    controller_err!(
        BadRequest,
        "Form verification failed. Please try again.".to_string()
    )
    .with_message_key(headless_lms_models::errors::MessageKey::FormVerificationFailed)
}

/// Deletes long-expired spent challenges on about one call in a hundred, so no job is needed.
pub(crate) async fn delete_expired_occasionally(conn: &mut PgConnection) -> ModelResult<()> {
    if !rand::rng().random_bool(EXPIRED_CLEANUP_PROBABILITY) {
        return Ok(());
    }
    let deleted = altcha_spent_challenges::delete_expired(conn).await?;
    info!("Deleted {deleted} expired proof-of-work challenges");
    Ok(())
}
