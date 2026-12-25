//! The OAuth 2.0 token endpoint for tools.
//!
//! Registers `POST /token`.

use std::sync::LazyLock;

use headless_lms_base::config::ApplicationConfiguration;
use headless_lms_lti::keys::JwksClient;
use headless_lms_lti::platform::token;
use headless_lms_lti::state::LtiStateStore;
use headless_lms_lti::{LtiError, LtiErrorCode};
use secrecy::SecretString;

use super::tool_token::check_tool_limit;
use crate::domain::error::OAuthErrorCode;
use crate::domain::oauth::helpers::{
    oauth_error, oauth_invalid_client, oauth_invalid_request, oauth_invalid_scope, ok_json_no_cache,
};
use crate::domain::oauth::token_response::TokenResponse;
use crate::domain::rate_limit_middleware_builder::{EndpointLimiters, RateLimit, RateLimitConfig};
use crate::prelude::*;

const JWT_BEARER: &str = "urn:ietf:params:oauth:client-assertion-type:jwt-bearer";

/// Some tools take a new token for every score: this lets 2,500 scores through in the five minutes
/// after an exam closes, and as many again within the hour.
pub(super) const PER_TOOL_LIMIT: RateLimitConfig = RateLimitConfig {
    per_second: None,
    per_minute: Some(1000),
    per_hour: Some(10_000),
    per_day: None,
    per_month: None,
};

/// Per tool, whatever address it calls from.
static PER_TOOL_LIMITS: LazyLock<web::Data<EndpointLimiters>> =
    LazyLock::new(|| web::Data::new(EndpointLimiters::from_config(&PER_TOOL_LIMIT)));

#[derive(Deserialize)]
struct TokenRequest {
    grant_type: Option<String>,
    client_assertion_type: Option<String>,
    client_assertion: Option<SecretString>,
    /// Optional, but must name the client that signed (RFC 7521 section 4.2).
    client_id: Option<String>,
    scope: Option<String>,
}

/**
POST `/api/v0/lti/platform/token` - An access token for the platform's services, for a tool that
proves itself with a signed assertion (LTI security framework, `client_credentials` grant).

A tool must sign a new assertion for every request, also after a 429: each one is accepted once.
*/
#[instrument(skip_all, fields(tool_registration_id))]
async fn post_token(
    form: Result<web::Form<TokenRequest>, actix_web::Error>,
    pool: web::Data<PgPool>,
    app_conf: web::Data<ApplicationConfiguration>,
    jwks_client: web::Data<JwksClient>,
    state_store: web::Data<LtiStateStore>,
    per_tool_limits: web::Data<EndpointLimiters>,
) -> ControllerResult<HttpResponse> {
    let server_token = skip_authorize();
    let request = form
        .map_err(|_| oauth_invalid_request("The request is not a valid form", None, None))?
        .into_inner();
    match request.grant_type.as_deref() {
        Some("client_credentials") => {}
        None | Some("") => {
            return Err(oauth_invalid_request("grant_type is missing", None, None));
        }
        Some(_) => {
            return Err(oauth_error(
                OAuthErrorCode::UnsupportedGrantType,
                "grant_type must be client_credentials",
                None,
                None,
            ));
        }
    }
    if request.client_assertion_type.as_deref() != Some(JWT_BEARER) {
        return Err(oauth_invalid_client(
            "A jwt-bearer client assertion is required",
        ));
    }

    let tool = token::authenticate_tool(
        &pool,
        &jwks_client,
        &state_store,
        &app_conf,
        &request.client_assertion.unwrap_or_default(),
    )
    .await
    .map_err(authentication_error)?;
    if non_empty(request.client_id.as_deref()).is_some_and(|id| id != tool.client_id) {
        return Err(authentication_error(LtiErrorCode::WrongIssuer.into()));
    }

    check_tool_limit(&per_tool_limits, tool.id)?;

    let requested = request.scope.as_deref().unwrap_or_default();
    let scopes = token::granted_scopes(&tool.allowed_scopes, requested);
    if scopes.is_empty() {
        return Err(oauth_invalid_scope(
            "None of the requested scopes is available",
        ));
    }

    let mut conn = pool.acquire().await?;
    let hmac_key = &app_conf.oauth_server_configuration.oauth_token_hmac_key;
    let access_token = token::issue(&mut conn, tool.id, &scopes, hmac_key).await?;
    server_token.authorized_ok(ok_json_no_cache(TokenResponse {
        access_token: access_token.into(),
        id_token: None,
        refresh_token: None,
        token_type: "Bearer".to_string(),
        expires_in: token::ACCESS_TOKEN_LIFETIME_SECONDS,
        scope: scopes.join(" "),
    }))
}

/// The reason goes only to the log. A failure of this server is a 500, so that the tool retries.
#[track_caller]
fn authentication_error(err: LtiError) -> ControllerError {
    match err.rejection() {
        Some(code) if code != LtiErrorCode::InternalError => {
            warn!("Refused an LTI client assertion: {code}");
            oauth_invalid_client("Client authentication failed")
        }
        _ => {
            let source: anyhow::Error = err.into();
            controller_err!(
                InternalServerError,
                "The client assertion could not be checked".to_string(),
                source
            )
        }
    }
}

/**
Add a route for each controller in this module.

The name starts with an underline in order to appear before other functions in the module documentation.

We add the routes by calling the route method instead of using the route annotations because this method preserves the function signatures for documentation.
*/
pub fn _add_routes(cfg: &mut ServiceConfig) {
    add_routes(cfg, PER_TOOL_LIMITS.clone());
}

fn add_routes(cfg: &mut ServiceConfig, per_tool_limits: web::Data<EndpointLimiters>) {
    cfg.service(
        web::resource("/token")
            .app_data(per_tool_limits)
            // Per client IP.
            .wrap(RateLimit::new(PER_TOOL_LIMIT))
            .route(web::post().to(post_token)),
    );
}

#[cfg(test)]
mod tests;
