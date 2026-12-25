//! The token endpoint.
//!
//! Registers `/token`.

use headless_lms_lti::keys::LtiSigner;
use headless_lms_lti::protocol::ags::{SCOPE_LINE_ITEM, SCOPE_LINE_ITEM_READONLY, SCOPE_SCORE};
use headless_lms_lti::protocol::claims::ClientAssertionClaims;
use headless_lms_lti::protocol::validation::{check_audience, check_times};
use serde_json::json;

use super::state::{AccessToken, state};
use super::{CLIENT_IDS, mock_url};
use crate::prelude::*;

const ASSERTION_TYPE: &str = "urn:ietf:params:oauth:client-assertion-type:jwt-bearer";
const EXPIRES_IN_SECONDS: i64 = 60 * 60;
const SCOPES: [&str; 3] = [SCOPE_LINE_ITEM, SCOPE_LINE_ITEM_READONLY, SCOPE_SCORE];

#[derive(Deserialize)]
struct TokenRequest {
    grant_type: String,
    client_assertion_type: String,
    client_assertion: String,
    scope: String,
}

/// POST `/api/v0/mock-lti-platform/token` - An access token for a signed client assertion.
#[instrument(skip_all)]
async fn post_token(
    app_conf: web::Data<ApplicationConfiguration>,
    signer: web::Data<LtiSigner>,
    request: web::Form<TokenRequest>,
) -> ControllerResult<HttpResponse> {
    let token = skip_authorize();
    if request.grant_type != "client_credentials" {
        return token.authorized_ok(oauth_error("unsupported_grant_type", "grant_type"));
    }
    if request.client_assertion_type != ASSERTION_TYPE {
        return token.authorized_ok(oauth_error("invalid_request", "client_assertion_type"));
    }
    token.authorized_ok(
        match check_assertion(&app_conf, &signer, &request.client_assertion) {
            Ok(()) => issue_token(&request.scope),
            Err(problem) => oauth_error("invalid_client", &problem),
        },
    )
}

fn issue_token(scope: &str) -> HttpResponse {
    let scopes: Vec<String> = scope
        .split_whitespace()
        .filter(|scope| SCOPES.contains(scope))
        .map(str::to_string)
        .collect();
    if scopes.is_empty() {
        return oauth_error("invalid_scope", "No scope of this platform");
    }
    let granted = scopes.join(" ");
    let access_token = Uuid::new_v4().to_string();
    state().access_tokens.insert(
        access_token.clone(),
        AccessToken {
            scopes,
            expires_at: Utc::now() + chrono::Duration::seconds(EXPIRES_IN_SECONDS),
        },
    );
    HttpResponse::Ok().json(json!({
        "access_token": access_token,
        "token_type": "Bearer",
        "expires_in": EXPIRES_IN_SECONDS,
        "scope": granted,
    }))
}

/// Returns what is wrong with an assertion that is not valid.
fn check_assertion(
    app_conf: &ApplicationConfiguration,
    signer: &LtiSigner,
    assertion: &str,
) -> Result<(), String> {
    let claims: ClientAssertionClaims = signer
        .verify(&assertion.into())
        .and_then(|payload| payload.claims())
        .map_err(|code| code.to_string())?;
    check_audience(&claims.jwt, &mock_url(app_conf, "token"))
        .and_then(|()| check_times(&claims.jwt, Utc::now().timestamp()))
        .map_err(|code| code.to_string())?;
    if claims.jwt.iss != claims.sub || !CLIENT_IDS.contains(&claims.sub.as_str()) {
        return Err("iss and sub must be the client id".to_string());
    }
    if claims.jti.is_empty() || !state().used_jtis.insert(claims.jti) {
        return Err("jti is empty or already used".to_string());
    }
    Ok(())
}

fn oauth_error(error: &str, description: &str) -> HttpResponse {
    HttpResponse::BadRequest().json(json!({ "error": error, "error_description": description }))
}

/**
Add a route for each controller in this module.

The name starts with an underline in order to appear before other functions in the module documentation.

We add the routes by calling the route method instead of using the route annotations because this method preserves the function signatures for documentation.
*/
pub fn _add_routes(cfg: &mut ServiceConfig) {
    cfg.route("/token", web::post().to(post_token));
}
