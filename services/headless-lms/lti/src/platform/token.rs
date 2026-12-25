//! Client assertion checks and access tokens.

use chrono::{DateTime, Duration, Utc};
use headless_lms_base::config::ApplicationConfiguration;
use headless_lms_models::library::oauth::{generate_access_token, token_digest_sha256};
use headless_lms_models::lti::LtiRegistrationState;
use headless_lms_models::lti::lti_access_tokens::{self, LtiAccessToken};
use headless_lms_models::lti::lti_tool_registrations::{self, LtiToolRegistration};
use secrecy::{ExposeSecret, SecretString};
use serde::Deserialize;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::urls;
use crate::error::LtiResult;
use crate::keys::JwksClient;
use crate::protocol::ags::{SCOPE_LINE_ITEM, SCOPE_LINE_ITEM_READONLY, SCOPE_SCORE};
use crate::protocol::claims::ClientAssertionClaims;
use crate::protocol::error_code::LtiErrorCode;
use crate::protocol::external_id::ExternalId;
use crate::protocol::validation::{
    LEEWAY_SECONDS, MAX_TOKEN_AGE_SECONDS, VerifiedPayload, check_times,
};
use crate::state::LtiStateStore;

/// Every scope a tool can get. The AGS `lineitem` scope is left out on purpose: tools may not
/// create or change line items.
pub const GRANTABLE_SCOPES: [&str; 2] = [SCOPE_LINE_ITEM_READONLY, SCOPE_SCORE];

pub const ACCESS_TOKEN_LIFETIME_SECONDS: u32 = 60 * 60;

/// The scopes a tool may request: those its registration allows and this platform supports.
pub(crate) fn available_scopes(allowed: &[String]) -> Vec<&'static str> {
    GRANTABLE_SCOPES
        .into_iter()
        .filter(|scope| allowed.iter().any(|allowed| allowed == scope))
        .collect()
}

/// The available scopes among the `requested` ones, which are separated by spaces. A tool that asks to
/// change line items may at least read them, because some ask for nothing else.
pub fn granted_scopes(allowed: &[String], requested: &str) -> Vec<String> {
    available_scopes(allowed)
        .into_iter()
        .filter(|scope| {
            requested.split_whitespace().any(|requested| {
                requested == *scope
                    || (*scope == SCOPE_LINE_ITEM_READONLY && requested == SCOPE_LINE_ITEM)
            })
        })
        .map(str::to_string)
        .collect()
}

/// The tool that signed the assertion. Uses up the assertion, so a second call with it is refused.
/// Holds no database connection while the tool's keys are fetched. Records `tool_registration_id` in
/// the current span, so that a refusal can be traced to the tool.
pub async fn authenticate_tool(
    pool: &PgPool,
    jwks_client: &JwksClient,
    state_store: &LtiStateStore,
    app_conf: &ApplicationConfiguration,
    assertion: &SecretString,
) -> LtiResult<LtiToolRegistration> {
    let client_id = claimed_client_id(assertion)?;
    let tool = {
        let mut conn = pool.acquire().await?;
        lti_tool_registrations::get_by_client_id(&mut conn, &client_id).await?
    }
    .ok_or(LtiErrorCode::UnknownRegistration)?;
    tracing::Span::current().record("tool_registration_id", tracing::field::display(tool.id));
    let checked = check_tool_assertion(jwks_client, state_store, app_conf, &tool, assertion).await;
    if let Err(error) = &checked
        && let Some(code) = error.rejection()
        && code != LtiErrorCode::InternalError
    {
        state_store.remember_token_refusal(tool.id, code).await;
    }
    checked.map(|()| tool)
}

async fn check_tool_assertion(
    jwks_client: &JwksClient,
    state_store: &LtiStateStore,
    app_conf: &ApplicationConfiguration,
    tool: &LtiToolRegistration,
    assertion: &SecretString,
) -> LtiResult<()> {
    if tool.state != LtiRegistrationState::Active {
        return Err(LtiErrorCode::RegistrationInactive.into());
    }

    let payload = jwks_client.verify(&tool.into(), assertion).await?;
    let now = Utc::now().timestamp();
    let audiences = [urls::issuer(app_conf), urls::token(app_conf)];
    let claims = check_assertion(&payload, &tool.client_id, &audiences, now)?;

    let unusable_from = unusable_from(&claims)?;
    state_store
        .claim_jti(tool.id, &claims.jti, unusable_from)
        .await?
        .first_or(LtiErrorCode::JtiReplayed)?;
    Ok(())
}

/// Creates and stores an access token. Only its digest is kept, so this is the one time it is
/// readable.
pub async fn issue(
    conn: &mut PgConnection,
    tool_registration_id: Uuid,
    scopes: &[String],
    token_hmac_key: &SecretString,
) -> LtiResult<SecretString> {
    let token = SecretString::from(generate_access_token());
    lti_access_tokens::insert(
        conn,
        &token_digest_sha256(token.expose_secret(), token_hmac_key),
        tool_registration_id,
        scopes,
        Utc::now() + Duration::seconds(ACCESS_TOKEN_LIFETIME_SECONDS.into()),
    )
    .await?;
    Ok(token)
}

/// The stored token with the scopes its tool may still use; `None` if it is unknown or expired, or
/// its tool is not active.
pub async fn find(
    conn: &mut PgConnection,
    token: &SecretString,
    token_hmac_key: &SecretString,
) -> LtiResult<Option<LtiAccessToken>> {
    let digest = token_digest_sha256(token.expose_secret(), token_hmac_key);
    Ok(lti_access_tokens::get_valid(conn, &digest).await?)
}

/// The `sub` of an assertion whose signature is not checked yet, for finding the keys.
fn claimed_client_id(assertion: &SecretString) -> Result<ExternalId, LtiErrorCode> {
    #[derive(Deserialize)]
    struct Unverified {
        sub: String,
    }
    let claims: Unverified =
        jsonwebtoken::dangerous::insecure_decode_claims(assertion.expose_secret())
            .map_err(|_| LtiErrorCode::InvalidClaims)?;
    ExternalId::try_from(claims.sub).map_err(|_| LtiErrorCode::UnknownRegistration)
}

/// Every check of a verified payload but the one for replay. `iss` and `sub` must both be the client
/// id, and `aud` only one of `audiences`, because a second could be another receiver.
fn check_assertion(
    payload: &VerifiedPayload,
    client_id: &str,
    audiences: &[String],
    now: i64,
) -> Result<ClientAssertionClaims, LtiErrorCode> {
    let claims: ClientAssertionClaims = payload.claims()?;
    if claims.jwt.iss != client_id || claims.sub != client_id {
        return Err(LtiErrorCode::WrongIssuer);
    }
    if !matches!(claims.jwt.aud.as_slice(), [audience] if audiences.contains(audience)) {
        return Err(LtiErrorCode::WrongAudience);
    }
    check_times(&claims.jwt, now)?;
    // `nbf` is optional; one that is not a number is refused as well.
    let latest_start = (now + LEEWAY_SECONDS) as f64;
    if payload
        .as_value()
        .get("nbf")
        .is_some_and(|nbf| nbf.as_f64().is_none_or(|nbf| nbf > latest_start))
    {
        return Err(LtiErrorCode::ClockSkew);
    }
    if claims.jti.is_empty() {
        return Err(LtiErrorCode::InvalidClaims);
    }
    Ok(claims)
}

/// When the time checks start to refuse the assertion. Bounds how long its `jti` is remembered,
/// whatever `exp` says.
fn unusable_from(claims: &ClientAssertionClaims) -> Result<DateTime<Utc>, LtiErrorCode> {
    let too_old = claims.jwt.iat.saturating_add(MAX_TOKEN_AGE_SECONDS);
    DateTime::from_timestamp(claims.jwt.exp.min(too_old), 0).ok_or(LtiErrorCode::InvalidClaims)
}

#[cfg(test)]
mod tests {
    use headless_lms_base::config::LtiConfiguration;
    use serde_json::{Value, json};

    use super::*;
    use crate::keys::LtiSigner;

    const NOW: i64 = 1_800_000_000;
    const ISSUER: &str = "https://platform.example";
    const TOKEN_URL: &str = "https://platform.example/api/v0/lti/platform/token";

    fn check_claims(claims: &Value) -> Result<ClientAssertionClaims, LtiErrorCode> {
        check_assertion(
            &VerifiedPayload::unsigned(claims.clone()),
            "tool",
            &[ISSUER, TOKEN_URL].map(str::to_string),
            NOW,
        )
    }

    fn claims() -> Value {
        json!({
            "iss": "tool", "sub": "tool", "aud": TOKEN_URL,
            "iat": NOW, "exp": NOW + 60, "jti": "id",
        })
    }

    fn signer() -> LtiSigner {
        LtiSigner::from_config(&LtiConfiguration::mock_conf()).unwrap()
    }

    /// The result with one claim replaced, or removed when `value` is null.
    fn check(claim: &str, value: Value) -> Result<ClientAssertionClaims, LtiErrorCode> {
        let mut claims = claims();
        if value.is_null() {
            claims.as_object_mut().unwrap().remove(claim);
        } else {
            claims[claim] = value;
        }
        check_claims(&claims)
    }

    #[test]
    fn a_valid_assertion_passes() {
        let checked = check_claims(&claims()).unwrap();
        assert_eq!((checked.sub.as_str(), checked.jti.as_str()), ("tool", "id"));
        assert!(check("aud", json!(ISSUER)).is_ok());
        assert!(check("aud", json!([TOKEN_URL])).is_ok());
    }

    #[test]
    fn issuer_and_subject_must_both_be_the_client_id() {
        for claim in ["iss", "sub"] {
            let refused = check(claim, json!("other"));
            assert_eq!(refused, Err(LtiErrorCode::WrongIssuer), "{claim}");
        }
    }

    #[test]
    fn the_audience_is_one_value_the_issuer_or_the_token_endpoint() {
        for aud in [
            json!("https://platform.example/"),
            json!("https://other.example/token"),
            json!(format!("{TOKEN_URL}/")),
            json!([ISSUER, TOKEN_URL]),
            json!([]),
        ] {
            let refused = check("aud", aud.clone());
            assert_eq!(refused, Err(LtiErrorCode::WrongAudience), "{aud}");
        }
    }

    #[test]
    fn expired_and_wrongly_dated_assertions_are_refused() {
        assert_eq!(
            check("exp", json!(NOW - 60)),
            Err(LtiErrorCode::TokenExpired)
        );
        for iat in [NOW + 61, NOW - MAX_TOKEN_AGE_SECONDS - 1] {
            assert_eq!(check("iat", json!(iat)), Err(LtiErrorCode::ClockSkew));
        }
    }

    #[test]
    fn an_assertion_is_refused_before_its_nbf() {
        assert!(check("nbf", json!(NOW + LEEWAY_SECONDS)).is_ok());
        for nbf in [json!(NOW + LEEWAY_SECONDS + 1), json!("soon")] {
            assert_eq!(check("nbf", nbf), Err(LtiErrorCode::ClockSkew));
        }
    }

    #[test]
    fn every_claim_is_required() {
        for claim in ["iss", "sub", "aud", "iat", "exp", "jti"] {
            let refused = check(claim, Value::Null);
            assert_eq!(refused, Err(LtiErrorCode::InvalidClaims), "{claim}");
        }
        assert_eq!(check("jti", json!("")), Err(LtiErrorCode::InvalidClaims));
    }

    #[test]
    fn a_jti_is_remembered_only_while_the_assertion_is_usable() {
        let until = |exp: i64| unusable_from(&check("exp", json!(exp)).unwrap()).unwrap();
        assert_eq!(until(NOW + 60).timestamp(), NOW + 60);
        assert_eq!(until(i64::MAX).timestamp(), NOW + MAX_TOKEN_AGE_SECONDS);
    }

    #[test]
    fn the_client_id_is_read_before_verification() {
        let read = |sub: &str| claimed_client_id(&signer().sign(&json!({ "sub": sub })).unwrap());
        assert_eq!(read("tool").as_deref(), Ok("tool"));
        assert_eq!(read("to\0ol"), Err(LtiErrorCode::UnknownRegistration));
        assert_eq!(
            claimed_client_id(&"a.b".into()),
            Err(LtiErrorCode::InvalidClaims)
        );
    }

    #[test]
    fn scopes_are_the_intersection_of_requested_allowed_and_supported() {
        const READ: &str = SCOPE_LINE_ITEM_READONLY;
        for (allowed, requested, granted) in [
            (
                vec![SCOPE_SCORE, READ],
                SCOPE_SCORE.to_string(),
                vec![SCOPE_SCORE],
            ),
            (
                vec![SCOPE_SCORE, READ],
                format!("{SCOPE_SCORE} {READ} {SCOPE_SCORE}"),
                vec![READ, SCOPE_SCORE],
            ),
            // Asking to change line items gives the right to read them, if the tool has it.
            (vec![READ], SCOPE_LINE_ITEM.to_string(), vec![READ]),
            (vec![SCOPE_SCORE], SCOPE_LINE_ITEM.to_string(), vec![]),
            (vec![SCOPE_LINE_ITEM], SCOPE_LINE_ITEM.to_string(), vec![]),
            (vec![SCOPE_SCORE], READ.to_string(), vec![]),
            (vec![SCOPE_SCORE], String::new(), vec![]),
        ] {
            let allowed: Vec<String> = allowed.into_iter().map(str::to_string).collect();
            assert_eq!(granted_scopes(&allowed, &requested), granted, "{requested}");
        }
    }
}
