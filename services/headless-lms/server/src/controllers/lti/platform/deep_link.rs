//! Content returned by a tool.
//!
//! Registers `/deep-link/...`.

use actix_web::http::header::{CACHE_CONTROL, ContentType, REFERRER_POLICY};
use headless_lms_lti::LtiErrorCode;
use headless_lms_lti::keys::JwksClient;
use headless_lms_lti::platform::deep_link::{self, ReturnedContent};
use headless_lms_lti::platform::launch;
use headless_lms_lti::state::LtiStateStore;
use headless_lms_utils::strings::escape_html;
use once_cell::sync::Lazy;
use secrecy::{ExposeSecret, SecretString};

use super::auth::{repost_form, signed_in_user};
use crate::controllers::lti::html;
use crate::controllers::lti::page_texts::PageTexts;
use crate::controllers::lti::refusal_quota::{client_key, signed_out_quota, too_many_requests};
use crate::domain::rate_limit_middleware_builder::{EndpointLimiters, RateLimitConfig};
use crate::prelude::*;

const TOKEN_FIELD: &str = "JWT";
/// Room for the most items a response may have.
const MAX_FORM_BYTES: usize = 512 * 1024;
const SIGNED_OUT_REFUSALS_PER_HOUR: u64 = 30;

/// Per client address. Anyone can cause these refusals, and each writes to the launch log.
static SIGNED_OUT_LIMITS: Lazy<EndpointLimiters> =
    Lazy::new(|| signed_out_quota(SIGNED_OUT_REFUSALS_PER_HOUR));

/// Per user, because every refused response adds a row to the launch log.
static SIGNED_IN_LIMITS: Lazy<EndpointLimiters> = Lazy::new(|| {
    EndpointLimiters::from_config(&RateLimitConfig {
        per_minute: Some(60),
        per_hour: Some(600),
        ..Default::default()
    })
});

#[derive(Deserialize)]
struct ReturnParameters {
    /// The tool's signed response.
    #[serde(rename = "JWT")]
    token: SecretString,
    /// Set by our own page (`reposted`), so that a response is never posted again twice.
    reposted: Option<String>,
}

type ReturnContext = (
    web::Data<PgPool>,
    web::Data<LtiStateStore>,
    web::Data<JwksClient>,
    web::Data<ApplicationConfiguration>,
);

/**
POST `/api/v0/lti/platform/deep-link/return` - Takes what a teacher picked in a tool, creates its
links and hands their ids to the editor around the frame.

The tool's site posts here, so the `SameSite=Strict` session cookie is missing. As in the auth
endpoint, the first answer is then a page that posts the same response here from our own site.
*/
#[instrument(skip_all)]
async fn return_content(
    http_request: HttpRequest,
    user: Result<AuthUser, ControllerError>,
    (pool, store, jwks_client, app_conf): ReturnContext,
    parameters: Result<web::Form<ReturnParameters>, actix_web::Error>,
) -> ControllerResult<HttpResponse> {
    // `deep_link::receive` checks that the user can edit the course.
    let token = skip_authorize();
    let texts = PageTexts::of(&http_request);
    let parameters = parameters.ok().map(web::Form::into_inner);
    let user_id = signed_in_user(user)?;
    if user_id.is_none() {
        if let Some(ReturnParameters {
            token: response,
            reposted: None,
        }) = &parameters
        {
            return token.authorized_ok(repost_form(
                &deep_link::return_url(&app_conf),
                vec![(TOKEN_FIELD, response.expose_secret())],
            )?);
        }
        if let Err(retry_after) = SIGNED_OUT_LIMITS.check_key(client_key(&http_request)) {
            return token.authorized_ok(too_many_requests(
                texts,
                LtiErrorCode::NotSignedIn,
                retry_after,
            ));
        }
    }
    if let Some(user_id) = user_id
        && let Err(retry_after) = SIGNED_IN_LIMITS.check_key(user_id.to_string())
    {
        return token.authorized_ok(too_many_requests(
            texts,
            LtiErrorCode::TooManyRequests,
            retry_after,
        ));
    }
    let result = match parameters {
        Some(parameters) => {
            deep_link::receive(
                &pool,
                &jwks_client,
                &store,
                &app_conf,
                user_id,
                &parameters.token,
            )
            .await?
        }
        None => {
            let mut conn = pool.acquire().await?;
            Err(launch::refuse_unreadable(&mut conn, user_id).await)
        }
    };
    token.authorized_ok(match result {
        Ok(content) => relay_page(texts, &content)?,
        Err(refused) => html::error_page(texts, refused.code, refused.reference_id),
    })
}

/// The page that gives the result to the editor. Only a page of this origin can read the message.
/// The result is an attribute and never part of the script, because a tool wrote some of it.
fn relay_page(
    texts: &PageTexts,
    content: &ReturnedContent,
) -> Result<HttpResponse, ControllerError> {
    let result = escape_html(&serde_json::to_string(content)?);
    let title = escape_html(if content.link_ids.is_empty() {
        texts.nothing_selected
    } else {
        texts.selection_received
    });
    let language = html::language_attributes(texts.language, texts.is_right_to_left);
    let close_page = escape_html(texts.close_page);
    let outside_editor = escape_html(texts.outside_editor);
    let style = html::STYLE;
    let body = format!(
        r#"<!DOCTYPE html>
<html lang="{language}">
<head>
<meta charset="utf-8">
<title>{title}</title>
<style>{style}</style>
</head>
<body data-content="{result}">
<p id="received">{title} {close_page}</p>
<p id="outside-editor" hidden>{outside_editor}</p>
<script>
if (parent === window) {{
  document.getElementById("received").hidden = true
  document.getElementById("outside-editor").hidden = false
}} else parent.postMessage(
  {{ type: "lti-deep-linking-content", content: JSON.parse(document.body.dataset.content) }},
  location.origin
)
</script>
</body>
</html>
"#
    );
    Ok(HttpResponse::Ok()
        .insert_header(ContentType::html())
        .insert_header((CACHE_CONTROL, "no-store"))
        .insert_header((REFERRER_POLICY, "strict-origin"))
        .body(body))
}

/**
Add a route for each controller in this module.

The name starts with an underline in order to appear before other functions in the module documentation.

We add the routes by calling the route method instead of using the route annotations because this method preserves the function signatures for documentation.
*/
pub fn _add_routes(cfg: &mut ServiceConfig) {
    cfg.service(
        web::resource("/deep-link/return")
            .app_data(web::FormConfig::default().limit(MAX_FORM_BYTES))
            .route(web::post().to(return_content)),
    );
}

#[cfg(test)]
#[path = "deep_link_tests.rs"]
mod tests;
