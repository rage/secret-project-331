/*!
Handlers for HTTP requests to `/api/v0/main-frontend/lti/user-links`.

The continue page, where a launch from another platform meets the learner's own session. The account
links made there are listed and removed in [`account_links`].

[`continue_redirect`] sends the browser to the page with a one-time code in the URL and a separate random
secret in an HttpOnly cookie. Only a browser that has both can use the launch: whoever finds the code in a
log or a copied address can neither use nor spend it, and a code sent to someone else cannot tie the
sender's platform user to the receiver's account. Both work for half an hour from the launch, until it opens
content or is refused.
*/

use actix_web::cookie::{Cookie, SameSite, time::Duration as CookieDuration};
use actix_web::http::header;
use headless_lms_lti::LtiErrorCode;
use headless_lms_lti::state::{LaunchTicket, LtiStateStore, PENDING_LAUNCH_TTL};
use headless_lms_lti::tool::continue_launch::{self, LtiContinueStep, LtiSignUpPrefill};
use headless_lms_utils::stable_digest::stable_digest;
use secrecy::{ExposeSecret, SecretString};
use utoipa::{OpenApi, ToSchema};

use crate::domain::error::as_controller_error;
use crate::domain::oauth::redirects::pct_encode;
use crate::domain::rate_limit_middleware_builder::{RateLimit, RateLimitConfig, RateLimitKey};
use crate::prelude::*;

mod account_links;

#[derive(OpenApi)]
#[openapi(paths(
    open_lti_launch,
    look_at_lti_launch,
    confirm_lti_link,
    get_lti_sign_up_prefill,
    account_links::get_own_lti_links,
    account_links::remove_own_lti_link,
    account_links::get_lti_links_of_user,
    account_links::remove_lti_link_of_user,
    account_links::find_lti_links
))]
pub(crate) struct MainFrontendLtiUserLinksApiDoc;

/// Must match `ltiContinueRoute` of the frontend.
const CONTINUE_PAGE: &str = "/lti/continue";

const LAUNCH_COOKIE_PATH: &str = "/api/v0/main-frontend/lti/user-links";
/// Per address, for what needs no session. Coarse, because a class shares one address behind a campus
/// NAT.
const ANONYMOUS_REQUESTS_PER_MINUTE: u64 = 600;
const CONTINUES_PER_MINUTE: u64 = 30;
const LAUNCH_COOKIE_LIFETIME: CookieDuration =
    CookieDuration::seconds(PENDING_LAUNCH_TTL.as_secs().cast_signed());

/// Sends the browser that made a launch to the continue page. `ticket` is from
/// `LtiStateStore::put_pending_launch`. The answer must be to a top-level navigation: browsers drop
/// the cookie inside another site's frame.
pub fn continue_redirect(
    ticket: &LaunchTicket,
    app_conf: &ApplicationConfiguration,
) -> Result<HttpResponse, ControllerError> {
    let mut response = see_other(&format!(
        "{CONTINUE_PAGE}?code={}",
        pct_encode(ticket.code.expose_secret())
    ));
    add_cookie(&mut response, &launch_cookie(ticket, app_conf))?;
    Ok(response)
}

/// Sends the browser to the continue page to show why a launch was refused, in the learner's language.
pub fn continue_error_redirect(code: LtiErrorCode, reference_id: Option<Uuid>) -> HttpResponse {
    let reference = reference_id
        .map(|id| format!("&reference={id}"))
        .unwrap_or_default();
    let problem = code.problem().as_str();
    see_other(&format!(
        "{CONTINUE_PAGE}?error={code}{reference}&problem={problem}"
    ))
}

fn see_other(location: &str) -> HttpResponse {
    HttpResponse::SeeOther()
        .insert_header((header::LOCATION, location))
        .insert_header((header::CACHE_CONTROL, "no-store"))
        .finish()
}

/// One cookie per code, so launches in two tabs do not end each other.
fn launch_cookie_name(code: &SecretString) -> String {
    let digest = stable_digest(&[code.expose_secret().as_bytes()]);
    format!("lti_launch_{}", &digest[..16])
}

/// Lax, so that it is set on arrival from the platform.
fn launch_cookie(ticket: &LaunchTicket, app_conf: &ApplicationConfiguration) -> Cookie<'static> {
    Cookie::build(
        launch_cookie_name(&ticket.code),
        ticket.browser_secret.expose_secret().to_string(),
    )
    .path(LAUNCH_COOKIE_PATH)
    .http_only(true)
    .secure(!app_conf.base_url.starts_with("http://"))
    .same_site(SameSite::Lax)
    .max_age(LAUNCH_COOKIE_LIFETIME)
    .finish()
}

fn launch_cookie_removal(code: &SecretString) -> Cookie<'static> {
    let mut cookie = Cookie::build(launch_cookie_name(code), "")
        .path(LAUNCH_COOKIE_PATH)
        .finish();
    cookie.make_removal();
    cookie
}

fn add_cookie(response: &mut HttpResponse, cookie: &Cookie<'_>) -> Result<(), ControllerError> {
    response.add_cookie(cookie).map_err(as_controller_error(
        ControllerErrorType::InternalServerError,
        "Failed to set the launch cookie",
    ))
}

/// The code with what this browser got together with it, if anything. Only the store can tell if it is right.
fn ticket_of(request: &HttpRequest, code: &SecretString) -> Option<LaunchTicket> {
    let cookie = request.cookie(&launch_cookie_name(code))?;
    Some(LaunchTicket {
        code: code.clone(),
        browser_secret: cookie.value().into(),
    })
}

/// Answers with the step, and forgets the ticket if the launch is over.
fn step_response(
    step: &LtiContinueStep,
    code: &SecretString,
) -> Result<HttpResponse, ControllerError> {
    let mut response = HttpResponse::Ok()
        .insert_header((header::CACHE_CONTROL, "no-store"))
        .json(step);
    if step.ends_launch() {
        add_cookie(&mut response, &launch_cookie_removal(code))?;
    }
    Ok(response)
}

/// Names a waiting launch. It is found only in the browser that made it.
#[derive(Debug, Deserialize, Clone, ToSchema)]
pub struct LtiLaunchCodePayload {
    /// The one-time code from the page's URL.
    #[schema(value_type = String)]
    pub code: SecretString,
}

/// The learner's answer that the account and the platform's user belong together.
#[derive(Debug, Deserialize, Clone, ToSchema)]
pub struct ConfirmLtiLinkPayload {
    /// The one-time code from the page's URL.
    #[schema(value_type = String)]
    pub code: SecretString,
    /// The account the learner saw. If another one is signed in by now, nothing is linked and that
    /// account is asked instead.
    pub user_id: Uuid,
}

/**
POST `/api/v0/main-frontend/lti/user-links/continue` - Takes a launch as far as it goes without asking:
opens the target if the signed-in account is linked, and otherwise says what to show.

Spends the code once the content opens or is refused.
*/
#[instrument(skip_all)]
#[utoipa::path(
    post,
    path = "/continue",
    operation_id = "openLtiLaunch",
    tag = "lti-user-links",
    request_body = LtiLaunchCodePayload,
    responses(
        (status = 200, description = "What to do next", body = LtiContinueStep),
        (status = 401, description = "Nobody is signed in")
    )
)]
pub async fn open_lti_launch(
    request: HttpRequest,
    pool: web::Data<PgPool>,
    store: web::Data<LtiStateStore>,
    user: AuthUser,
    payload: web::Json<LtiLaunchCodePayload>,
) -> ControllerResult<HttpResponse> {
    let token = skip_authorize();
    let ticket = ticket_of(&request, &payload.code);
    let step = continue_launch::proceed(&pool, &store, ticket.as_ref(), user.id, false).await?;
    token.authorized_ok(step_response(&step, &payload.code)?)
}

/**
POST `/api/v0/main-frontend/lti/user-links/continue/signed-out` - What a launch offers someone who is not
signed in: to sign in, and to read without that if anyone may read the content.

Spends the code only if it refuses the launch.
*/
#[instrument(skip_all)]
#[utoipa::path(
    post,
    path = "/continue/signed-out",
    operation_id = "lookAtLtiLaunch",
    tag = "lti-user-links",
    request_body = LtiLaunchCodePayload,
    responses((status = 200, description = "What to do next", body = LtiContinueStep))
)]
pub async fn look_at_lti_launch(
    request: HttpRequest,
    pool: web::Data<PgPool>,
    store: web::Data<LtiStateStore>,
    payload: web::Json<LtiLaunchCodePayload>,
) -> ControllerResult<HttpResponse> {
    let token = skip_authorize();
    let step = match ticket_of(&request, &payload.code) {
        Some(ticket) => continue_launch::before_sign_in(&pool, &store, &ticket).await?,
        None => LtiContinueStep::SignIn { reading: None },
    };
    token.authorized_ok(step_response(&step, &payload.code)?)
}

/**
POST `/api/v0/main-frontend/lti/user-links/continue/confirm` - Links the signed-in account to the
platform's user, as the learner confirmed, and opens the target.
*/
#[instrument(skip_all)]
#[utoipa::path(
    post,
    path = "/continue/confirm",
    operation_id = "confirmLtiLink",
    tag = "lti-user-links",
    request_body = ConfirmLtiLinkPayload,
    responses(
        (status = 200, description = "What to do next", body = LtiContinueStep),
        (status = 401, description = "Nobody is signed in")
    )
)]
pub async fn confirm_lti_link(
    request: HttpRequest,
    pool: web::Data<PgPool>,
    store: web::Data<LtiStateStore>,
    user: AuthUser,
    payload: web::Json<ConfirmLtiLinkPayload>,
) -> ControllerResult<HttpResponse> {
    let token = skip_authorize();
    let is_confirmed = payload.user_id == user.id;
    let ticket = ticket_of(&request, &payload.code);
    let step =
        continue_launch::proceed(&pool, &store, ticket.as_ref(), user.id, is_confirmed).await?;
    token.authorized_ok(step_response(&step, &payload.code)?)
}

/**
POST `/api/v0/main-frontend/lti/user-links/continue/sign-up-prefill` - The name and email the platform
sent, for the browser that made the launch. The learner may change them, and they prove nothing: no
account is looked up by them.

Does not spend the code, which has to work after the sign-up. A POST, so that the code is not in this request's address too.
*/
#[instrument(skip_all)]
#[utoipa::path(
    post,
    path = "/continue/sign-up-prefill",
    operation_id = "getLtiSignUpPrefill",
    tag = "lti-user-links",
    request_body = LtiLaunchCodePayload,
    responses((status = 200, description = "Suggestions", body = LtiSignUpPrefill))
)]
pub async fn get_lti_sign_up_prefill(
    request: HttpRequest,
    store: web::Data<LtiStateStore>,
    payload: web::Json<LtiLaunchCodePayload>,
) -> ControllerResult<HttpResponse> {
    let token = skip_authorize();
    let launch = match ticket_of(&request, &payload.code) {
        Some(ticket) => store.peek_pending_launch(&ticket).await?,
        None => None,
    };
    let prefill = launch
        .map(continue_launch::sign_up_prefill)
        .unwrap_or_default();
    token.authorized_ok(
        HttpResponse::Ok()
            .insert_header((header::CACHE_CONTROL, "no-store"))
            .json(prefill),
    )
}

/// Every call with a wrong code adds a row to the launch log.
fn continue_rate_limit() -> RateLimit {
    RateLimit::new(RateLimitConfig {
        per_minute: Some(CONTINUES_PER_MINUTE),
        per_hour: Some(300),
        ..Default::default()
    })
    .keyed_by(RateLimitKey::User)
}

fn anonymous_rate_limit() -> RateLimit {
    RateLimit::new(RateLimitConfig {
        per_minute: Some(ANONYMOUS_REQUESTS_PER_MINUTE),
        per_hour: Some(6000),
        ..Default::default()
    })
}

/**
Add a route for each controller in this module.

The name starts with an underline in order to appear before other functions in the module documentation.

We add the routes by calling the route method instead of using the route annotations because this method preserves the function signatures for documentation.
*/
pub fn _add_routes(cfg: &mut ServiceConfig) {
    cfg.route("", web::get().to(account_links::get_own_lti_links))
        .service(
            web::resource("/continue")
                .wrap(continue_rate_limit())
                .route(web::post().to(open_lti_launch)),
        )
        .service(
            web::resource("/continue/confirm")
                .wrap(continue_rate_limit())
                .route(web::post().to(confirm_lti_link)),
        )
        .service(
            web::resource("/continue/signed-out")
                .wrap(anonymous_rate_limit())
                .route(web::post().to(look_at_lti_launch)),
        )
        .service(
            web::resource("/continue/sign-up-prefill")
                .wrap(anonymous_rate_limit())
                .route(web::post().to(get_lti_sign_up_prefill)),
        )
        .route("/search", web::get().to(account_links::find_lti_links))
        .route(
            "/users/{user_id}",
            web::get().to(account_links::get_lti_links_of_user),
        )
        .route(
            "/users/{user_id}/{link_id}",
            web::delete().to(account_links::remove_lti_link_of_user),
        )
        .route(
            "/{link_id}",
            web::delete().to(account_links::remove_own_lti_link),
        );
}

#[cfg(test)]
mod tests;
