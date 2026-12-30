//! Validates a launch and dispatches it by message type and target.
//!
//! Registers `POST /launch`.

use actix_web::cookie::{Cookie, SameSite, time::Duration as CookieDuration};
use headless_lms_lti::audit::{LaunchLog, RefusedLaunch};
use headless_lms_lti::keys::{JwksClient, LtiSigner};
use headless_lms_lti::protocol::claims::ValidatedLaunch;
use headless_lms_lti::state::{LaunchTicket, LtiStateStore, PendingLaunch, Stored};
use headless_lms_lti::tool::deep_linking::{DeclinedRequest, SignedResponse};
use headless_lms_lti::tool::launch::{AcceptedLaunch, LoginState, accept_id_token, take_login};
use headless_lms_lti::tool::linking::ReturnUrl;
use headless_lms_lti::tool::messages;
use headless_lms_lti::{LtiError, LtiErrorCode, LtiResult};
use headless_lms_utils::safe_fetch::AllowedTargets;
use headless_lms_utils::stable_digest::stable_digest;
use models::lti::LtiRole;
use once_cell::sync::Lazy;
use secrecy::{ExposeSecret, SecretString};

use super::login::Placement;
use crate::controllers::lti::html;
use crate::controllers::lti::page_texts::PageTexts;
use crate::controllers::lti::refusal_quota::{client_key, signed_out_quota};
use crate::controllers::main_frontend::lti::user_links::{
    continue_error_redirect, continue_redirect,
};
use crate::domain::authentication::constant_time_eq_str;
use crate::domain::rate_limit_middleware_builder::{EndpointLimiters, RateLimit, RateLimitConfig};
use crate::prelude::*;

/// Registered at the platform as the redirect URI. Skips the global rate limit, so it needs
/// `per_ip_limit`.
pub const LAUNCH_PATH: &str = "/api/v0/lti/tool/launch";
/// Carries a refused launch's way back to the continue page.
const RETURN_COOKIE: &str = "lti_back";
const STATE_COOKIE_LIFETIME: CookieDuration =
    CookieDuration::seconds(LoginState::TTL.as_secs().cast_signed());
/// Room for a token with many roles and custom parameters.
const MAX_FORM_BYTES: usize = 256 * 1024;
/// Enough for a campus behind one address.
const UNPROVEN_REFUSALS_PER_HOUR: u64 = 250;

/// Per client address, for refusals without a valid token from a platform. Anyone can cause these,
/// and each writes to the launch log.
static UNPROVEN_REFUSAL_LIMITS: Lazy<EndpointLimiters> =
    Lazy::new(|| signed_out_quota(UNPROVEN_REFUSALS_PER_HOUR));

#[derive(Default, Deserialize)]
struct LaunchForm {
    state: Option<SecretString>,
    id_token: Option<SecretString>,
    /// Sent instead of a token when the platform refuses the login.
    error: Option<String>,
    error_description: Option<String>,
    /// Sent only by LTI 1.1 and older, which have no state. In LTI 1.3 the version is in the token.
    lti_version: Option<String>,
}

/**
POST `/api/v0/lti/tool/launch` - The platform's signed launch message. Stores the launch and sends
the browser to the continue page, or shows why the launch was refused. Never signs anyone in.
*/
#[instrument(skip_all)]
async fn launch(
    request: HttpRequest,
    form: Result<web::Form<LaunchForm>, actix_web::Error>,
    pool: web::Data<PgPool>,
    store: web::Data<LtiStateStore>,
    jwks: web::Data<JwksClient>,
    signer: web::Data<LtiSigner>,
    app_conf: web::Data<ApplicationConfiguration>,
) -> ControllerResult<HttpResponse> {
    let token = skip_authorize();
    let mut log = LaunchLog::new(LtiRole::Tool);
    // An unreadable form is refused like one without a state, so it is logged too.
    let form = form.map(web::Form::into_inner).unwrap_or_default();
    let state = form.state.clone();
    let accepted = accept(&request, form, &pool, &store, &jwks, &mut log).await;
    // Known only once the message is valid, and used also if the launch is refused after that.
    let return_url = accepted.as_ref().ok().and_then(AcceptedLaunch::return_url);
    let declined = accepted.as_ref().ok().and_then(DeclinedRequest::of);
    let opened = match accepted {
        Ok(accepted) => open(&pool, &store, &app_conf, accepted, &mut log).await,
        Err(error) => Err(error),
    };
    let mut response = match opened {
        Ok(ticket) => continue_redirect(&ticket, &app_conf)?,
        Err(error) => {
            let return_url = return_url.as_ref();
            let mut response = refuse(&request, &pool, &log, return_url, &error).await;
            if let Some(declined) = declined.filter(|_| error.rejection().is_some()) {
                match declined.sign(&signer) {
                    Ok(SignedResponse { return_url, jwt }) => {
                        response =
                            html::auto_submit_form(&return_url, &[("JWT", jwt.expose_secret())]);
                    }
                    Err(error) => error!("Declining a deep linking request failed: {error:?}"),
                }
            }
            if let Err(error) = set_return_cookie(&mut response, return_url, &app_conf) {
                error!("Keeping the way back of a refused LTI launch failed: {error}");
            }
            response
        }
    };
    if let Some(state) = state {
        remove_state_cookie(&mut response, &state, &app_conf)?;
    }
    token.authorized_ok(response)
}

/// Checks that the platform sent the message, in answer to a login of this browser.
async fn accept(
    request: &HttpRequest,
    form: LaunchForm,
    pool: &PgPool,
    store: &LtiStateStore,
    jwks: &JwksClient,
    log: &mut LaunchLog,
) -> LtiResult<AcceptedLaunch> {
    let Some(state) = form.state else {
        return Err(match form.lti_version {
            Some(version) => LtiErrorCode::UnsupportedVersion.because(format!(
                "The platform sent a launch of the version {version}"
            )),
            None => LtiErrorCode::StateMissing.into(),
        });
    };
    // Spends the state whatever comes next, so nothing can be tried twice with it.
    let login = take_login(store, &state, log).await?;
    if !is_same_browser(request, &state) {
        return Err(LtiErrorCode::StateMismatch.into());
    }
    let Some(id_token) = form.id_token else {
        let Some(error) = form.error else {
            return Err(LtiErrorCode::MalformedToken.into());
        };
        let description = form.error_description.unwrap_or_default();
        return Err(LtiErrorCode::PlatformRefused.because(format!(
            "The platform answered with the error {error}: {description}"
        )));
    };
    accept_id_token(pool, jwks, &login, &id_token, log).await
}

/// Stores an accepted launch. Returns its ticket for the continue page.
async fn open(
    pool: &PgPool,
    store: &LtiStateStore,
    app_conf: &ApplicationConfiguration,
    accepted: AcceptedLaunch,
    log: &mut LaunchLog,
) -> LtiResult<LaunchTicket> {
    let allowed_targets = AllowedTargets::for_lti(&app_conf.lti_configuration);
    // A refusal rolls everything back and is logged outside the transaction.
    let mut tx = pool.begin().await?;
    let content = messages::open(&mut tx, &accepted, allowed_targets, log).await?;
    let sub = accepted.launch.connectable_sub().cloned();
    let ValidatedLaunch {
        roles,
        locale,
        identity,
        redacted_claims,
        ..
    } = accepted.launch;
    log.claims = Some(redacted_claims);
    let launch_id = log.record_accepted(&mut tx).await?;
    // Before the write to Redis, because simultaneous launches of the link wait for its row.
    tx.commit().await?;

    store
        .put_pending_launch(&PendingLaunch {
            launch_id,
            registration_id: accepted.registration.id,
            deployment_id: accepted.deployment_id,
            sub,
            content,
            roles,
            locale,
            from_frame: accepted.from_frame,
            platform_name: accepted.registration.name,
            identity,
        })
        .await
}

/// Logs a refused login or launch and shows the learner why. Over [`UNPROVEN_REFUSAL_LIMITS`] the
/// page has no reference, because nothing is logged.
pub(super) async fn refuse(
    request: &HttpRequest,
    pool: &PgPool,
    log: &LaunchLog,
    return_url: Option<&ReturnUrl>,
    error: &LtiError,
) -> HttpResponse {
    // The learner gets the page even if the refusal could not be logged.
    let launch_id = if may_log_refusal(request, log) {
        async { log.record_refused(&mut *pool.acquire().await?, error).await }
            .await
            .inspect_err(|error| error!("Logging a refused LTI launch failed: {error:?}"))
            .ok()
    } else {
        None
    };
    let RefusedLaunch { code, reference_id } = RefusedLaunch::new(error, launch_id);
    // The page of the frontend cannot be framed, lacks the new-window hint of a state mismatch, and would
    // turn a failure of ours into a success status.
    let needs_plain_page = Placement::of(request) != Placement::Window
        || matches!(
            code,
            LtiErrorCode::StateMismatch | LtiErrorCode::InternalError
        );
    if needs_plain_page {
        html::error_page_with_return(PageTexts::of(request), code, reference_id, return_url)
    } else {
        continue_error_redirect(code, reference_id)
    }
}

/// Gives the error page its way back. A cookie, because anyone can write the page's address.
fn set_return_cookie(
    response: &mut HttpResponse,
    return_url: Option<&ReturnUrl>,
    app_conf: &ApplicationConfiguration,
) -> Result<(), actix_web::Error> {
    let lifetime = if return_url.is_some() {
        CookieDuration::minutes(5)
    } else {
        CookieDuration::ZERO
    };
    let return_url = return_url.map(ReturnUrl::as_str).unwrap_or_default();
    let value: String = url::form_urlencoded::byte_serialize(return_url.as_bytes()).collect();
    let cookie = Cookie::build(RETURN_COOKIE, value)
        .path("/lti/continue")
        .secure(!app_conf.base_url.starts_with("http://"))
        .same_site(SameSite::Lax)
        .max_age(lifetime)
        .finish();
    Ok(response.add_cookie(&cookie)?)
}

/// Counts the refusal against the client's address unless its token was valid.
fn may_log_refusal(request: &HttpRequest, log: &LaunchLog) -> bool {
    // Known only once the token is validated.
    if log.message_type.is_some() {
        return true;
    }
    UNPROVEN_REFUSAL_LIMITS
        .check_key(client_key(request))
        .is_ok()
}

/// Whether this browser is the one that started the login. Without this, someone could make
/// another person's browser finish a launch of their own.
fn is_same_browser(request: &HttpRequest, state: &SecretString) -> bool {
    request
        .cookie(&state_cookie_name(state))
        .is_some_and(|cookie| constant_time_eq_str(cookie.value(), state.expose_secret()))
}

/// One name per login, so that launches opened side by side do not disturb each other.
fn state_cookie_name(state: &SecretString) -> String {
    format!(
        "lti_state_{}",
        &stable_digest(&[state.expose_secret().as_bytes()])[..16]
    )
}

/// Binds a login to this browser, so that only it can finish the launch.
pub(super) fn set_state_cookie(
    response: &mut HttpResponse,
    state: &SecretString,
    app_conf: &ApplicationConfiguration,
) -> Result<(), ControllerError> {
    add_state_cookie(
        response,
        state,
        state.expose_secret(),
        STATE_COOKIE_LIFETIME,
        app_conf,
    )
}

fn remove_state_cookie(
    response: &mut HttpResponse,
    state: &SecretString,
    app_conf: &ApplicationConfiguration,
) -> Result<(), ControllerError> {
    add_state_cookie(response, state, "", CookieDuration::ZERO, app_conf)
}

/// The launch is a cross-site POST, so the cookie must be `SameSite=None`. Browsers drop such
/// cookies over plain HTTP, which only development uses.
fn add_state_cookie(
    response: &mut HttpResponse,
    state: &SecretString,
    value: &str,
    lifetime: CookieDuration,
    app_conf: &ApplicationConfiguration,
) -> Result<(), ControllerError> {
    let is_insecure = app_conf.base_url.starts_with("http://");
    let same_site = if is_insecure {
        SameSite::Lax
    } else {
        SameSite::None
    };
    let cookie = Cookie::build(state_cookie_name(state), value)
        .path(LAUNCH_PATH)
        .http_only(true)
        .secure(!is_insecure)
        .same_site(same_site)
        .max_age(lifetime)
        .finish();
    response.add_cookie(&cookie).map_err(|error| {
        controller_err!(
            InternalServerError,
            "Failed to set the state cookie".to_string(),
            error
        )
    })
}

/// The only limit on `login` and `launch`, which skip the global one so that a lecture hall behind
/// one address can start its exam. Counted per worker thread.
pub(super) fn per_ip_limit() -> RateLimit {
    RateLimit::new(RateLimitConfig {
        per_minute: Some(3000),
        ..Default::default()
    })
}

/**
Add a route for each controller in this module.

The name starts with an underline in order to appear before other functions in the module documentation.

We add the routes by calling the route method instead of using the route annotations because this method preserves the function signatures for documentation.
*/
pub fn _add_routes(cfg: &mut ServiceConfig) {
    cfg.service(
        web::resource("/launch")
            .app_data(web::FormConfig::default().limit(MAX_FORM_BYTES))
            .wrap(per_ip_limit())
            .route(web::post().to(launch)),
    );
}

#[cfg(test)]
#[path = "launch_tests.rs"]
mod tests;
