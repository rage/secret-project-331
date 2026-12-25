//! Dynamic registration started from a platform.

use actix_web::http::{
    StatusCode,
    header::{CACHE_CONTROL, ContentType, RETRY_AFTER},
};
use headless_lms_lti::tool::registration::{
    self, RegisteredPlatform, RegistrationError, RegistrationRefusal, RegistrationRequest,
};
use once_cell::sync::Lazy;
use secrecy::SecretString;

use crate::controllers::lti::html;
use crate::domain::rate_limit_middleware_builder::{EndpointLimiters, RateLimit, RateLimitConfig};
use crate::prelude::*;

/// Each attempt can make us fetch an address its sender chose.
const MAX_ATTEMPTS_PER_DRAFT_IN_HOUR: u64 = 20;
const MAX_REQUESTS_PER_IP_IN_MINUTE: u64 = 10;
const MAX_REQUESTS_PER_IP_IN_HOUR: u64 = 60;

/// Keyed by draft, so that neither new links nor more client addresses add attempts.
static ATTEMPTS: Lazy<EndpointLimiters> = Lazy::new(|| {
    EndpointLimiters::from_config(&RateLimitConfig {
        per_hour: Some(MAX_ATTEMPTS_PER_DRAFT_IN_HOUR),
        ..Default::default()
    })
});

/// Closes the platform's dialog or window. The message says nothing secret, so any opener may get it.
const CLOSE: &str =
    "(window.opener||window.parent).postMessage({subject:'org.imsglobal.lti.close'},'*')";

#[derive(Deserialize)]
struct RegisterQuery {
    #[serde(default)]
    token: SecretString,
    #[serde(default)]
    openid_configuration: String,
    registration_token: Option<SecretString>,
}

/**
GET `/api/v0/lti/tool/register` - Registers this app with the platform that opened the link of a
draft registration.

The `token` is the credential. Answers with a page for the platform's admin.
*/
#[instrument(skip_all)]
async fn register(
    query: web::Query<RegisterQuery>,
    pool: web::Data<PgPool>,
    app_conf: web::Data<ApplicationConfiguration>,
) -> ControllerResult<HttpResponse> {
    let response = match try_to_register(&pool, &app_conf, &query).await {
        Ok(response) => response,
        Err(RegistrationError::Refused(refusal)) => refusal_page(refusal),
        Err(RegistrationError::Failed(err)) => {
            error!(?err, "A dynamic registration failed");
            page(
                StatusCode::INTERNAL_SERVER_ERROR,
                "The registration failed",
                "Something went wrong on our side. Ask for a new registration link and try again.",
                false,
            )
        }
    };
    skip_authorize().authorized_ok(response)
}

async fn try_to_register(
    pool: &PgPool,
    app_conf: &ApplicationConfiguration,
    query: &RegisterQuery,
) -> Result<HttpResponse, RegistrationError> {
    let draft = {
        let mut conn = pool.acquire().await?;
        registration::get_draft(&mut conn, &query.token).await?
    };
    if let Err(retry_after) = ATTEMPTS.check_key(draft.id.to_string()) {
        warn!(draft_id = %draft.id, "Too many attempts at a dynamic registration");
        return Ok(too_many_attempts_page(retry_after));
    }
    let request = RegistrationRequest {
        openid_configuration: &query.openid_configuration,
        registration_token: query.registration_token.as_ref(),
    };
    let registered = registration::register(pool, app_conf, &draft, &query.token, request).await?;
    Ok(success_page(registered))
}

/// Stays open when the platform's admin still has something to pass on.
fn success_page(registered: RegisteredPlatform) -> HttpResponse {
    if registered.has_deployment {
        page(
            StatusCode::OK,
            "Registration received",
            "Launches work once an administrator of this service has approved the registration.",
            true,
        )
    } else {
        page(
            StatusCode::OK,
            "Registration received",
            "Your platform did not tell us a deployment ID. Send it to the administrator who gave you the registration link. Launches work once they have added it and approved the registration.",
            false,
        )
    }
}

fn refusal_page(refusal: RegistrationRefusal) -> HttpResponse {
    info!(?refusal, "Refused a dynamic registration");
    page(
        StatusCode::BAD_REQUEST,
        "The registration failed",
        explanation(refusal),
        false,
    )
}

fn too_many_attempts_page(retry_after: std::time::Duration) -> HttpResponse {
    let mut response = page(
        StatusCode::TOO_MANY_REQUESTS,
        "Too many attempts",
        "This registration was tried too many times. Wait a few minutes and start it again in your platform with the same link.",
        false,
    );
    response
        .headers_mut()
        .insert(RETRY_AFTER, retry_after.as_secs().max(1).into());
    response
}

fn explanation(refusal: RegistrationRefusal) -> &'static str {
    match refusal {
        RegistrationRefusal::LinkInvalid => {
            "The registration link does not work: it was already used, has expired or was replaced by a newer one. Ask for a new one."
        }
        RegistrationRefusal::ConfigurationUnavailable => {
            "Your platform's configuration could not be read. Open the link through your platform's dynamic registration, and check that the platform can be reached from the internet over HTTPS."
        }
        RegistrationRefusal::AddressMismatch => {
            "The addresses in your platform's configuration are not valid, or not all on the same site as its issuer. Ask for the platform to be registered by hand."
        }
        RegistrationRefusal::NotAccepted => {
            "Your platform did not accept the registration. Ask for a new registration link and try again."
        }
        RegistrationRefusal::AnswerInvalid => {
            "Your platform's answer to the registration could not be understood. Remove the tool it may have added, and ask for the platform to be registered by hand."
        }
        RegistrationRefusal::AlreadyRegistered => {
            "This platform and client ID are already registered."
        }
    }
}

/// `title` and `text` are fixed texts, so nothing from the request or the platform gets in.
fn page(
    status: StatusCode,
    title: &'static str,
    text: &'static str,
    closes_itself: bool,
) -> HttpResponse {
    let close_now = if closes_itself { "close();" } else { "" };
    let body = format!(
        r#"<h1>{title}</h1>
<p>{text}</p>
<button type="button" id="close">Close</button>
<script>
(function () {{
  function close() {{ {CLOSE} }}
  document.getElementById("close").addEventListener("click", close);
  {close_now}
}})();
</script>"#
    );
    HttpResponse::build(status)
        .insert_header(ContentType::html())
        .insert_header((CACHE_CONTROL, "no-store"))
        .body(html::document("en", title, html::STYLE, &body))
}

/**
Add a route for each controller in this module.

The name starts with an underline in order to appear before other functions in the module documentation.

We add the routes by calling the route method instead of using the route annotations because this method preserves the function signatures for documentation.
*/
pub fn _add_routes(cfg: &mut ServiceConfig) {
    cfg.service(
        web::resource("/register")
            .wrap(RateLimit::new(RateLimitConfig {
                per_minute: Some(MAX_REQUESTS_PER_IP_IN_MINUTE),
                per_hour: Some(MAX_REQUESTS_PER_IP_IN_HOUR),
                ..Default::default()
            }))
            .route(web::get().to(register)),
    );
}

#[cfg(test)]
mod tests;
