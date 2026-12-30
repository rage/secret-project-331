//! Authorized requests to platforms: access tokens by signed client assertion, the request log and
//! the request limits. Every service this app calls goes through [`PlatformClient`].

use std::num::NonZeroU32;
use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::{DateTime, Utc};
use headless_lms_base::config::LtiConfiguration;
use headless_lms_base::error::backend_error::BackendError;
use headless_lms_models::ModelError;
use headless_lms_models::lti::lti_delivery_pauses;
use headless_lms_models::lti::lti_platform_registrations::LtiPlatformRegistration;
use headless_lms_models::lti::lti_service_calls::{self, LtiPlatformService, NewLtiServiceCall};
use headless_lms_utils::cache::Cache;
use headless_lms_utils::safe_fetch::{AllowedTargets, client_for};
use headless_lms_utils::stable_digest::stable_digest;
use secrecy::{ExposeSecret, SecretString};
use serde::Deserialize;
use serde_json::Value;
use sqlx::{PgConnection, PgPool};
use url::Url;
use uuid::Uuid;

use crate::error::LtiError;
use crate::keys::LtiSigner;
use crate::protocol::ags::{SCOPE_LINE_ITEM, SCOPE_LINE_ITEM_READONLY};
use crate::protocol::claims::{Audience, ClientAssertionClaims, JwtClaims};
use crate::tool::linking::service_url_on_platform;

const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);
const MAX_TOKEN_RESPONSE_BYTES: usize = 64 * 1024;
const ASSERTION_LIFETIME: chrono::Duration = chrono::Duration::minutes(5);
/// How far back an assertion is dated, because a platform whose clock is behind refuses one from the
/// future.
const ASSERTION_BACKDATE: chrono::Duration = chrono::Duration::seconds(60);
/// A token is not used this close to its expiry.
const TOKEN_EXPIRY_MARGIN: Duration = Duration::from_secs(60);
/// For a platform that does not say. A wrong guess costs one refused request.
const DEFAULT_TOKEN_LIFETIME: Duration = Duration::from_secs(5 * 60);
const MAX_TOKEN_CACHE_TIME: Duration = Duration::from_secs(24 * 60 * 60);
/// After a 429 that does not say how long to wait.
const DEFAULT_PAUSE: chrono::Duration = chrono::Duration::minutes(1);
/// The longest wait a platform can ask for.
const MAX_PAUSE: chrono::Duration = chrono::Duration::hours(6);

/// What the platform may accept later: staff can correct what a 403 or 404 is about, a 400 or 422 can come
/// from a learner who is not enrolled yet or a course that is closed, and a 409 is about the score's
/// timestamp, which the next attempt sets anew.
const RETRYABLE_REFUSALS: [u16; 5] = [400, 403, 404, 409, 422];

/// Whatever the URL: the platform is busy, or a proxy answers because it is down or in maintenance.
const PLATFORM_FAILURES: [u16; 5] = [408, 429, 502, 503, 504];

/// Staff see this where they see why a request failed.
pub const NOT_ON_PLATFORM: &str = "The address is not on the platform's site. If the platform has moved, open the activity once from its new address";

/// Why a request to a platform brought no usable answer. Messages hold no token, score or personal
/// data, so they may be stored.
#[derive(Debug)]
pub(crate) enum RequestError {
    /// Not sent: the platform has had its share of requests, or asked us to wait.
    Postponed { until: DateTime<Utc> },
    /// The platform did not do what was asked.
    Failed(RequestFailure),
    /// Not sent: the access token may not go to this address. See [`NOT_ON_PLATFORM`].
    NotOnPlatform,
    /// Something failed on this side.
    Internal(LtiError),
}

/// What a failure is about, which decides what else is worth trying.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FailureCause {
    /// Whatever the URL, a request would fail now.
    Platform,
    /// Nothing is at the URL any more.
    NotFound,
    /// This URL or this request. It can go better later.
    Request,
    /// This request, whenever it is made.
    Final,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RequestFailure {
    pub cause: FailureCause,
    pub message: String,
    /// `None` if no answer arrived.
    pub http_status: Option<u16>,
}

impl RequestFailure {
    /// Whether the platform said no, rather than failed.
    pub(crate) fn is_refusal(&self) -> bool {
        self.http_status.is_some_and(is_refusal)
    }

    /// The platform's answer to a score. A refusal that is about the whole platform is of the access token,
    /// and says nothing about the score.
    pub(crate) fn answer_to_score(&self) -> Option<u16> {
        let is_about_token = self.cause == FailureCause::Platform && self.is_refusal();
        self.http_status.filter(|_| !is_about_token)
    }
}

impl From<LtiError> for RequestError {
    fn from(err: LtiError) -> Self {
        Self::Internal(err)
    }
}

impl From<ModelError> for RequestError {
    #[track_caller]
    fn from(err: ModelError) -> Self {
        Self::Internal(err.into())
    }
}

impl From<sqlx::Error> for RequestError {
    #[track_caller]
    fn from(err: sqlx::Error) -> Self {
        Self::Internal(err.into())
    }
}

/// A request to one of a platform's services, without its address.
#[derive(Clone, Copy)]
pub(crate) struct PlatformRequest<'a> {
    pub service: LtiPlatformService,
    /// The row of `lti_scores` it is made for, if any.
    pub score_id: Option<Uuid>,
    pub content: RequestContent<'a>,
    /// A longer body is refused. 0 leaves the body unread.
    pub max_response_bytes: usize,
    /// Why the body of a successful answer cannot be used, for the request log.
    pub body_problem: fn(&[u8]) -> Option<String>,
}

#[derive(Clone, Copy)]
pub(crate) enum RequestContent<'a> {
    Get {
        accept: &'a str,
    },
    Post {
        accept: &'a str,
        content_type: &'a str,
        body: &'a str,
    },
}

/// Any answer, whatever its status.
struct PlatformResponse {
    status: u16,
    retry_after: Option<DateTime<Utc>>,
    body: Vec<u8>,
}

/// Whether the status says no, rather than to try again later.
fn is_refusal(status: u16) -> bool {
    (400..500).contains(&status) && ![408, 429].contains(&status)
}

/// What an answer that is not a success is about. A 401 to a new token can come from a web server that
/// drops the header for one service only.
fn cause_of(status: u16) -> FailureCause {
    match status {
        404 => FailureCause::NotFound,
        status if PLATFORM_FAILURES.contains(&status) => FailureCause::Platform,
        status if status == 401 || !is_refusal(status) => FailureCause::Request,
        status if RETRYABLE_REFUSALS.contains(&status) => FailureCause::Request,
        _ => FailureCause::Final,
    }
}

impl PlatformResponse {
    fn is_success(&self) -> bool {
        (200..300).contains(&self.status)
    }
}

struct AccessToken {
    secret: SecretString,
    is_cached: bool,
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: SecretString,
    /// Seconds. Some platforms send them as text.
    expires_in: Option<Value>,
}

impl TokenResponse {
    /// The error leaves out the parse error, which may quote the token.
    fn parse(body: &[u8]) -> Result<Self, String> {
        serde_json::from_slice(body)
            .map_err(|_| "The token endpoint's answer is not a token response".to_string())
    }

    /// How long the platform says the token works, if it says so readably.
    fn lifetime(&self) -> Option<Duration> {
        let seconds = match self.expires_in.as_ref()? {
            Value::Number(seconds) => seconds.as_f64()?,
            Value::String(seconds) => seconds.trim().parse().ok()?,
            Value::Null | Value::Bool(_) | Value::Array(_) | Value::Object(_) => return None,
        };
        Duration::try_from_secs_f64(seconds).ok()
    }
}

/// The error codes of RFC 6749 5.2. Anything else in an error answer is not repeated.
#[derive(Deserialize)]
struct TokenErrorResponse {
    error: String,
}

const TOKEN_ERROR_CODES: [&str; 6] = [
    "invalid_request",
    "invalid_client",
    "invalid_grant",
    "unauthorized_client",
    "unsupported_grant_type",
    "invalid_scope",
];

/// Calls platforms' services as the tool they registered.
pub struct PlatformClient {
    pool: PgPool,
    cache: Cache,
    signer: Arc<LtiSigner>,
    allowed_targets: AllowedTargets,
    requests_per_minute: NonZeroU32,
    ignores_pauses: bool,
    pub(super) request_timeout: Duration,
}

impl PlatformClient {
    /// A client for every registered platform. `signer` must hold the key that the platforms know.
    pub fn new(
        pool: PgPool,
        cache: Cache,
        signer: Arc<LtiSigner>,
        config: &LtiConfiguration,
    ) -> Self {
        Self {
            pool,
            cache,
            signer,
            allowed_targets: AllowedTargets::for_lti(config),
            requests_per_minute: config.syncer_requests_per_minute,
            ignores_pauses: false,
            request_timeout: REQUEST_TIMEOUT,
        }
    }

    /// Also asks a platform that is paused, to find out whether it works again. The request limit holds.
    pub(super) fn ignoring_pauses(mut self) -> Self {
        self.ignores_pauses = true;
        self
    }

    /// Until when the platform may not be sent requests; `None` if it may be now.
    pub(crate) async fn blocked_until(
        &self,
        conn: &mut PgConnection,
        registration_id: Uuid,
    ) -> Result<Option<DateTime<Utc>>, LtiError> {
        let paused_until = if self.ignores_pauses {
            None
        } else {
            lti_delivery_pauses::get_platform_pause(conn, registration_id).await?
        };
        let throttled_until = lti_service_calls::get_start_of_nth_latest_in_last_minute(
            conn,
            registration_id,
            self.requests_per_minute.get(),
        )
        .await?
        .map(|started_at| started_at + chrono::Duration::minutes(1));
        Ok(paused_until.max(throttled_until))
    }

    /// The parsed address if the platform's access token may be sent there.
    pub(super) fn url_on_platform(
        &self,
        registration: &LtiPlatformRegistration,
        url: &str,
    ) -> Option<Url> {
        service_url_on_platform(url, registration, self.allowed_targets)
    }

    /// Sends the request with an access token for `scopes`, and once more with a new token if a
    /// cached one is refused. Returns the body of a successful answer. Everything that is sent with a
    /// token goes through here, where the address is checked against the registration.
    pub(crate) async fn send_authorized(
        &self,
        registration: &LtiPlatformRegistration,
        scopes: &[&str],
        url: &str,
        request: PlatformRequest<'_>,
    ) -> Result<Vec<u8>, RequestError> {
        // Before a token is asked for. The registration may have changed since the address was stored.
        let url = self
            .url_on_platform(registration, url)
            .ok_or(RequestError::NotOnPlatform)?;
        let mut token = self
            .access_token(registration, scopes, request.score_id)
            .await?;
        let mut response = self
            .send(registration.id, &url, request, Some(&token.secret))
            .await?;
        if response.status == 401 {
            self.forget_token(registration, scopes).await;
            if token.is_cached {
                token = self
                    .access_token(registration, scopes, request.score_id)
                    .await?;
                response = self
                    .send(registration.id, &url, request, Some(&token.secret))
                    .await?;
                if response.status == 401 {
                    self.forget_token(registration, scopes).await;
                }
            }
        }
        if response.is_success() {
            return Ok(response.body);
        }
        if response.status == 403 && token.is_cached {
            // It may lack a scope that staff have added since. A new token would not.
            self.forget_token(registration, scopes).await;
        }
        let message = format!("The platform answered {}", response.status);
        Err(RequestError::Failed(RequestFailure {
            cause: cause_of(response.status),
            message,
            http_status: Some(response.status),
        }))
    }

    /// Gets a token from the platform even if one is cached.
    pub(crate) async fn request_new_token(
        &self,
        registration: &LtiPlatformRegistration,
        scopes: &[&str],
    ) -> Result<(), RequestError> {
        self.forget_token(registration, scopes).await;
        self.access_token(registration, scopes, None).await?;
        Ok(())
    }

    async fn access_token(
        &self,
        registration: &LtiPlatformRegistration,
        scopes: &[&str],
        score_id: Option<Uuid>,
    ) -> Result<AccessToken, RequestError> {
        let key = token_key(registration, scopes);
        if let Some(token) = self.cache.get_json::<SecretString, _>(key.as_str()).await {
            return Ok(AccessToken {
                secret: token,
                is_cached: true,
            });
        }

        let endpoints = registration.endpoints()?;
        let unusable = |message: &str| {
            RequestError::Failed(RequestFailure {
                cause: FailureCause::Platform,
                message: message.to_string(),
                http_status: None,
            })
        };
        let token_url = endpoints
            .auth_token_url
            .ok_or_else(|| unusable("The platform has no access token URL"))?;
        let now = Utc::now();
        let assertion = self.signer.sign(&ClientAssertionClaims {
            jwt: JwtClaims {
                iss: endpoints.client_id.clone(),
                aud: Audience::One(
                    registration
                        .token_audience
                        .clone()
                        .unwrap_or_else(|| token_url.clone()),
                ),
                azp: None,
                exp: (now + ASSERTION_LIFETIME).timestamp(),
                iat: (now - ASSERTION_BACKDATE).timestamp(),
                nonce: None,
            },
            sub: endpoints.client_id,
            jti: Uuid::new_v4().to_string(),
        })?;
        let body: SecretString = url::form_urlencoded::Serializer::new(String::new())
            .append_pair("grant_type", "client_credentials")
            .append_pair(
                "client_assertion_type",
                "urn:ietf:params:oauth:client-assertion-type:jwt-bearer",
            )
            .append_pair("client_assertion", assertion.expose_secret())
            .append_pair("scope", &scopes.join(" "))
            .finish()
            .into();
        let request = PlatformRequest {
            service: LtiPlatformService::Token,
            score_id,
            content: RequestContent::Post {
                accept: "application/json",
                content_type: "application/x-www-form-urlencoded",
                body: body.expose_secret(),
            },
            max_response_bytes: MAX_TOKEN_RESPONSE_BYTES,
            body_problem: |body| TokenResponse::parse(body).err(),
        };
        let url = Url::parse(&token_url)
            .map_err(|_| unusable("The address of the token endpoint is not valid"))?;
        let response = self.send(registration.id, &url, request, None).await?;
        // Scores need another scope, so a platform that does not allow this one still works. If it refuses
        // the client itself, the scores' own token shows that.
        let is_for_line_items = [SCOPE_LINE_ITEM, SCOPE_LINE_ITEM_READONLY]
            .iter()
            .any(|scope| scopes.contains(scope));
        let failure = |message| {
            RequestError::Failed(RequestFailure {
                cause: if is_for_line_items && is_refusal(response.status) {
                    FailureCause::Request
                } else {
                    FailureCause::Platform
                },
                message,
                http_status: Some(response.status),
            })
        };
        if !response.is_success() {
            let code = serde_json::from_slice::<TokenErrorResponse>(&response.body)
                .ok()
                .map(|body| body.error)
                .filter(|error| TOKEN_ERROR_CODES.contains(&error.as_str()));
            let shown_code = code
                .as_ref()
                .map(|code| format!(" ({code})"))
                .unwrap_or_default();
            let message = format!(
                "The token endpoint answered {}{shown_code}",
                response.status
            );
            return Err(failure(message));
        }
        let token = TokenResponse::parse(&response.body).map_err(failure)?;
        let cache_for = token
            .lifetime()
            .unwrap_or(DEFAULT_TOKEN_LIFETIME)
            .saturating_sub(TOKEN_EXPIRY_MARGIN)
            .min(MAX_TOKEN_CACHE_TIME);
        if !cache_for.is_zero() {
            self.cache
                .cache_json(key.as_str(), &token.access_token.expose_secret(), cache_for)
                .await;
        }
        Ok(AccessToken {
            secret: token.access_token,
            is_cached: false,
        })
    }

    async fn forget_token(&self, registration: &LtiPlatformRegistration, scopes: &[&str]) {
        self.cache.invalidate(token_key(registration, scopes)).await;
    }

    /// Sends one request within the limits and logs it.
    async fn send(
        &self,
        registration_id: Uuid,
        url: &Url,
        request: PlatformRequest<'_>,
        token: Option<&SecretString>,
    ) -> Result<PlatformResponse, RequestError> {
        // Not held during the request, which may take long.
        let mut conn = self.pool.acquire().await?;
        if let Some(until) = self.blocked_until(&mut conn, registration_id).await? {
            return Err(RequestError::Postponed { until });
        }
        drop(conn);

        let started_at = Utc::now();
        let timer = Instant::now();
        let result = self.exchange(url, request, token).await;
        let duration = timer.elapsed();

        let (http_status, error_message) = match &result {
            Ok(response) if response.is_success() => (
                Some(response.status),
                (request.body_problem)(&response.body),
            ),
            Ok(response) => (
                Some(response.status),
                Some(format!("The platform answered {}", response.status)),
            ),
            Err(message) => (None, Some(message.clone())),
        };
        let call = NewLtiServiceCall {
            lti_platform_registration_id: registration_id,
            lti_score_id: request.score_id,
            service: request.service,
            http_method: match request.content {
                RequestContent::Get { .. } => "GET",
                RequestContent::Post { .. } => "POST",
            },
            url: &loggable_url(url),
            http_status: http_status.map(i32::from),
            duration_ms: i32::try_from(duration.as_millis()).unwrap_or(i32::MAX),
            succeeded: error_message.is_none(),
            error_message: error_message.as_deref(),
            started_at,
        };
        // The platform has acted on the request, so a failure to log it must not repeat it.
        if let Err(err) = self.log_call(call).await {
            tracing::error!(%registration_id, "Logging an LTI service call failed: {err}");
        }

        let response = result.map_err(|message| {
            RequestError::Failed(RequestFailure {
                cause: FailureCause::Platform,
                message,
                http_status: None,
            })
        })?;
        let pause_until = match (response.status, response.retry_after) {
            (429 | 503, Some(until)) => Some(until),
            (429, None) => Some(Utc::now() + DEFAULT_PAUSE),
            _ => None,
        };
        if let Some(until) = pause_until {
            let mut conn = self.pool.acquire().await?;
            lti_delivery_pauses::pause(&mut conn, registration_id, None, until).await?;
        }
        Ok(response)
    }

    async fn log_call(&self, call: NewLtiServiceCall<'_>) -> Result<(), LtiError> {
        let mut conn = self.pool.acquire().await?;
        lti_service_calls::insert(&mut conn, call).await?;
        Ok(())
    }

    /// The error says why no answer arrived.
    async fn exchange(
        &self,
        url: &Url,
        request: PlatformRequest<'_>,
        token: Option<&SecretString>,
    ) -> Result<PlatformResponse, String> {
        let client = client_for(url, self.allowed_targets).await.map_err(|err| {
            // The detail can name internal hosts, so staff do not see it.
            tracing::warn!(
                "A platform's address cannot be contacted: {}",
                err.message()
            );
            "The platform's address cannot be contacted".to_string()
        })?;
        let mut builder = match request.content {
            RequestContent::Get { accept } => client.get(url.clone()).header("Accept", accept),
            RequestContent::Post {
                accept,
                content_type,
                body,
            } => client
                .post(url.clone())
                .header("Accept", accept)
                .header("Content-Type", content_type)
                .body(body.to_string()),
        };
        if let Some(token) = token {
            builder = builder.bearer_auth(token.expose_secret());
        }
        let mut response = builder
            .timeout(self.request_timeout)
            .send()
            .await
            .map_err(|err| {
                if err.is_timeout() {
                    "The platform did not answer in time".to_string()
                } else if err.is_connect() {
                    "Connecting to the platform failed".to_string()
                } else {
                    "The request to the platform failed".to_string()
                }
            })?;
        let status = response.status().as_u16();
        let retry_after = response
            .headers()
            .get("Retry-After")
            .and_then(|value| value.to_str().ok())
            .and_then(|value| parse_retry_after(value, Utc::now()));
        let mut body = Vec::new();
        if request.max_response_bytes > 0 {
            while let Some(chunk) = response
                .chunk()
                .await
                .map_err(|_| "Reading the platform's answer failed".to_string())?
            {
                body.extend_from_slice(&chunk);
                if body.len() > request.max_response_bytes {
                    return Err("The platform's answer is too large".to_string());
                }
            }
        }
        Ok(PlatformResponse {
            status,
            retry_after,
            body,
        })
    }
}

/// Seconds or an HTTP date, at most [`MAX_PAUSE`] ahead.
fn parse_retry_after(value: &str, now: DateTime<Utc>) -> Option<DateTime<Utc>> {
    let value = value.trim();
    let latest = now + MAX_PAUSE;
    let until = match value.parse::<u32>() {
        Ok(seconds) => now + chrono::Duration::seconds(i64::from(seconds)),
        Err(_) => DateTime::parse_from_rfc2822(value).ok()?.to_utc(),
    };
    Some(until.min(latest))
}

/// Without the query and user info, which can hold a user's id or a password. Staff read the log.
fn loggable_url(url: &Url) -> String {
    let mut url = url.clone();
    url.set_query(None);
    url.set_fragment(None);
    // These fail only for a URL without a host, which has no user info.
    let _ = url.set_username("");
    let _ = url.set_password(None);
    url.into()
}

/// Contains everything the token was asked with, so changing the registration takes effect at once.
fn token_key(registration: &LtiPlatformRegistration, scopes: &[&str]) -> String {
    let mut scopes = scopes.to_vec();
    scopes.sort_unstable();
    let mut parts: Vec<&[u8]> = [
        &registration.client_id,
        &registration.auth_token_url,
        &registration.token_audience,
    ]
    .map(|part| part.as_deref().unwrap_or_default().as_bytes())
    .to_vec();
    parts.extend(scopes.iter().map(|scope| scope.as_bytes()));
    format!(
        "lti:platform-token:{}:{}",
        registration.id,
        stable_digest(&parts)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retry_after_is_seconds_or_a_date_and_is_capped() {
        let now: DateTime<Utc> = "2026-12-22T10:00:00Z".parse().unwrap();
        let parse = |value| parse_retry_after(value, now);
        assert_eq!(parse("120"), Some(now + chrono::Duration::minutes(2)));
        assert_eq!(
            parse("Tue, 22 Dec 2026 10:30:00 GMT"),
            Some(now + chrono::Duration::minutes(30))
        );
        assert_eq!(parse("4000000000"), Some(now + MAX_PAUSE));
        assert_eq!(
            parse("Wed, 22 Dec 2027 10:30:00 GMT"),
            Some(now + MAX_PAUSE)
        );
        assert_eq!(parse("soon"), None);
    }

    #[test]
    fn a_logged_url_has_no_query_or_user_info() {
        for (url, logged) in [
            (
                "https://user:password@lms.example.com:8443/members?cursor=user-1#user-1",
                "https://lms.example.com:8443/members",
            ),
            (
                "https://lms.example.com/scores",
                "https://lms.example.com/scores",
            ),
        ] {
            assert_eq!(loggable_url(&Url::parse(url).unwrap()), logged);
        }
    }
}
