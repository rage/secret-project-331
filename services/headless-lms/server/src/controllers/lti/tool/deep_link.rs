//! Returns picked content to the platform.
//!
//! Registers `POST /deep-link/submit`.
//!
//! Platforms open the picker in a frame and expect the answer from that same frame, where neither our
//! session nor our pages work. So the frame gets [`relay_page`], which has no content of ours: it opens
//! the picker in a window, waits for a one-time code from it, and posts the code to `submit`.
//! No page of this flow sends a Cross-Origin-Opener-Policy, because frame and window must reach each other.

use actix_web::http::header::{
    CACHE_CONTROL, CONTENT_SECURITY_POLICY, ContentType, REFERRER_POLICY,
};
use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use headless_lms_lti::LtiResult;
use headless_lms_lti::audit::LaunchLog;
use headless_lms_lti::keys::LtiSigner;
use headless_lms_lti::platform::registration::tool_deep_link_url;
use headless_lms_lti::protocol::message_type::LtiMessageType;
use headless_lms_lti::state::LtiStateStore;
use headless_lms_lti::tool::deep_linking::{SignedResponse, sign_response, take_submission};
use headless_lms_lti::tool::launch::LoginRequest;
use headless_lms_utils::secret_string::expose_option;
use headless_lms_utils::strings::escape_html;
use models::lti::LtiRole;
use secrecy::{ExposeSecret, SecretString};
use sha2::{Digest, Sha256};

use super::launch::{per_ip_limit, refuse};
use super::login::LOGIN_PATH;
use crate::controllers::lti::html;
use crate::controllers::lti::page_texts::PageTexts;
use crate::prelude::*;

pub const SUBMIT_PATH: &str = "/api/v0/lti/tool/deep-link/submit";
const RELAY_SCRIPT: &str = include_str!("deep_link_relay.js");

/// Whether a login is for the picker. The parameter is not signed, so it may choose the page that is
/// shown and nothing else.
pub(super) fn is_picker_login(
    parameters: &LoginRequest,
    app_conf: &ApplicationConfiguration,
) -> bool {
    parameters.target_link_uri.as_deref() == Some(tool_deep_link_url(app_conf).as_str())
}

/// The page for the platform's frame: a button that repeats the login in a new window, and the relay.
/// With `redirect`, the script first goes there if the page turns out not to be framed.
pub(super) fn relay_page(
    texts: &PageTexts,
    parameters: &LoginRequest,
    redirect: Option<&Url>,
) -> HttpResponse {
    let fields = [
        ("iss", parameters.iss.as_deref()),
        ("client_id", parameters.client_id.as_deref()),
        ("login_hint", expose_option(&parameters.login_hint)),
        (
            "lti_message_hint",
            expose_option(&parameters.lti_message_hint),
        ),
        ("target_link_uri", parameters.target_link_uri.as_deref()),
    ]
    .into_iter()
    .filter_map(|(name, value)| Some((name, value?)));
    let inputs = html::hidden_inputs(fields);
    let next = redirect
        .map(|redirect| {
            let url = escape_html(redirect.as_str());
            format!(r#"<a id="next" href="{url}" hidden></a>"#)
        })
        .unwrap_or_default();
    let [title, explanation, choosing, blocked, reopen] = [
        texts.choose_content,
        texts.choose_explanation,
        texts.choosing,
        texts.pop_up_blocked,
        texts.reopen_page,
    ]
    .map(escape_html);
    let body = format!(
        r#"{next}
<h1>{title}</h1>
<p>{explanation}</p>
<form id="open-picker" method="post" action="{LOGIN_PATH}">{inputs}<input type="hidden" name="from_frame" value="1">
<button>{title}</button>
</form>
<div role="status">
<p id="waiting" hidden>{choosing}</p>
<p id="blocked" hidden>{blocked}</p>
</div>
<p>{reopen}</p>
<form id="submit-content" method="post" action="{SUBMIT_PATH}"><input type="hidden" name="code"></form>
<script>{RELAY_SCRIPT}</script>"#
    );
    HttpResponse::Ok()
        .insert_header(ContentType::html())
        .insert_header((CACHE_CONTROL, "no-store"))
        .insert_header((REFERRER_POLICY, "strict-origin"))
        .insert_header((CONTENT_SECURITY_POLICY, relay_csp()))
        .body(html::document(
            &html::language_attributes(texts.language, texts.is_right_to_left),
            &title,
            html::STYLE,
            &body,
        ))
}

/// Only lets [`RELAY_SCRIPT`] run. Has no `form-action`, which browsers may also apply to the login's
/// redirect to the platform, and no `frame-ancestors`, because any platform may frame the page.
fn relay_csp() -> String {
    let hash = BASE64_STANDARD.encode(Sha256::digest(RELAY_SCRIPT));
    format!(
        "default-src 'none'; base-uri 'none'; style-src 'unsafe-inline'; script-src 'sha256-{hash}'"
    )
}

#[derive(Default, Deserialize)]
struct SubmitForm {
    code: SecretString,
}

/**
POST `/api/v0/lti/tool/deep-link/submit` - Exchanges the one-time code of a choice for a page that
posts the signed response to the platform.

Works without a session, because it is called from the platform's frame.
*/
#[instrument(skip_all)]
async fn submit(
    request: HttpRequest,
    form: Result<web::Form<SubmitForm>, actix_web::Error>,
    pool: web::Data<PgPool>,
    store: web::Data<LtiStateStore>,
    signer: web::Data<LtiSigner>,
) -> ControllerResult<HttpResponse> {
    let token = skip_authorize();
    // An unreadable form is refused like an unknown code, so it is logged too.
    let form = form.map(web::Form::into_inner).unwrap_or_default();
    let mut log = LaunchLog::new(LtiRole::Tool);
    let response = match respond(&pool, &store, &signer, &form.code, &mut log).await {
        Ok(SignedResponse { return_url, jwt }) => {
            html::auto_submit_form(&return_url, &[("JWT", jwt.expose_secret())])
        }
        Err(error) => refuse(&request, &pool, &log, None, &error).await,
    };
    token.authorized_ok(response)
}

async fn respond(
    pool: &PgPool,
    store: &LtiStateStore,
    signer: &LtiSigner,
    code: &SecretString,
    log: &mut LaunchLog,
) -> LtiResult<SignedResponse> {
    let submission = take_submission(store, code).await?;
    // Only now: `refuse` limits how often an unproven request is logged.
    log.message_type = Some(LtiMessageType::DeepLinkingResponse);
    log.registration_id = Some(submission.picking.registration_id);
    log.deployment_id = Some(submission.picking.deployment_id);
    let mut conn = pool.acquire().await?;
    sign_response(&mut conn, signer, &submission).await
}

/**
Add a route for each controller in this module.

The name starts with an underline in order to appear before other functions in the module documentation.

We add the routes by calling the route method instead of using the route annotations because this method preserves the function signatures for documentation.
*/
pub fn _add_routes(cfg: &mut ServiceConfig) {
    cfg.service(
        web::resource("/deep-link/submit")
            .wrap(per_ip_limit())
            .route(web::post().to(submit)),
    );
}

#[cfg(test)]
#[path = "deep_link_tests.rs"]
mod tests;
