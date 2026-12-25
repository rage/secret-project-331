//! Receives the content the user picked in the tool.
//!
//! Registers `/deep-link-return/{session}`.

use actix_web::http::StatusCode;
use actix_web::http::header::ContentType;
use headless_lms_lti::keys::LtiSigner;
use headless_lms_lti::protocol::claims::LTI_VERSION;
use headless_lms_lti::protocol::deep_linking::DeepLinkingResponseClaims;
use headless_lms_lti::protocol::message_type::LtiMessageType;
use headless_lms_lti::protocol::validation::{check_audience, check_times};
use headless_lms_utils::secret_string::expose_option;
use headless_lms_utils::strings::escape_html;
use serde_json::Value;

use super::state::state;
use super::{DEPLOYMENT_ID, ISSUER, mock_url};
use crate::prelude::*;

/// The `data` of the request, which the tool must send back.
pub const DATA: &str = "mock-deep-linking-data";

#[derive(Deserialize)]
struct DeepLinkingReturn {
    #[serde(rename = "JWT")]
    jwt: String,
}

/// Where the tool sends the picked content of the session.
pub fn return_url(app_conf: &ApplicationConfiguration, session: &str) -> String {
    mock_url(app_conf, &format!("deep-link-return/{session}"))
}

/// POST `/api/v0/mock-lti-platform/deep-link-return/{session}` - Records a valid response.
#[instrument(skip_all)]
async fn receive_response(
    signer: web::Data<LtiSigner>,
    session: web::Path<String>,
    form: web::Form<DeepLinkingReturn>,
) -> ControllerResult<HttpResponse> {
    let mut state = state();
    let session = state.session(&session);
    let client_id = session
        .last_launch
        .as_ref()
        .map(|launch| launch.client_id.as_str());
    let response = match check_response(&signer, client_id, &form.jwt) {
        Ok(claims) => {
            session.deep_linking_responses.push(claims);
            html_page(StatusCode::OK, "Content received", "")
        }
        Err(problem) => html_page(StatusCode::BAD_REQUEST, "Content refused", &problem),
    };
    skip_authorize().authorized_ok(response)
}

/// Returns the claims as received, or what is wrong with them.
fn check_response(
    signer: &LtiSigner,
    client_id: Option<&str>,
    token: &str,
) -> Result<Value, String> {
    let client_id = client_id.ok_or("The session has no launch")?;
    let payload = signer
        .verify(&token.into())
        .map_err(|code| code.to_string())?;
    let claims: DeepLinkingResponseClaims = payload.claims().map_err(|code| code.to_string())?;
    check_audience(&claims.jwt, ISSUER)
        .and_then(|()| check_times(&claims.jwt, Utc::now().timestamp()))
        .map_err(|code| code.to_string())?;
    let expected = [
        ("iss", claims.jwt.iss.as_str(), client_id),
        (
            "message_type",
            claims.message_type.as_str(),
            LtiMessageType::DeepLinkingResponse.as_str(),
        ),
        ("version", &claims.version, LTI_VERSION),
        ("deployment_id", &claims.deployment_id, DEPLOYMENT_ID),
        (
            "data",
            expose_option(&claims.data).unwrap_or_default(),
            DATA,
        ),
    ];
    match expected
        .into_iter()
        .find(|(_, received, expected)| received != expected)
    {
        Some((name, _, value)) => Err(format!("{name} must be {value}")),
        None => Ok(payload.into_value()),
    }
}

fn html_page(status: StatusCode, heading: &str, text: &str) -> HttpResponse {
    let text = escape_html(text);
    HttpResponse::build(status)
        .insert_header(ContentType::html())
        .body(format!(
            r#"<!DOCTYPE html>
<html lang="en">
<head><meta charset="utf-8"><title>{heading}</title></head>
<body><main><h1>{heading}</h1><p>{text}</p></main></body>
</html>
"#
        ))
}

/**
Add a route for each controller in this module.

The name starts with an underline in order to appear before other functions in the module documentation.

We add the routes by calling the route method instead of using the route annotations because this method preserves the function signatures for documentation.
*/
pub fn _add_routes(cfg: &mut ServiceConfig) {
    cfg.route(
        "/deep-link-return/{session}",
        web::post().to(receive_response),
    );
}
