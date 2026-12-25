//! The OIDC authorization endpoint tools redirect to.
//!
//! Registers `GET` and `POST /auth`.

use headless_lms_lti::LtiErrorCode;
use headless_lms_lti::keys::LtiSigner;
use headless_lms_lti::platform::launch::{self, AuthRequest};
use headless_lms_lti::platform::urls;
use headless_lms_lti::state::LtiStateStore;

use once_cell::sync::Lazy;

use crate::controllers::lti::html;
use crate::controllers::lti::page_texts::PageTexts;
use crate::controllers::lti::refusal_quota::{client_key, signed_out_quota, too_many_requests};
use crate::domain::error::as_controller_error;
use crate::domain::rate_limit_middleware_builder::{EndpointLimiters, RateLimitConfig};
use crate::prelude::*;

pub(super) const REPOSTED_FIELD: &str = "reposted";
const SIGNED_OUT_REFUSALS_PER_HOUR: u64 = 30;

/// Per client address. Anyone can cause these refusals, and each writes to the launch log. A launch
/// that works is never counted, so a class behind one address is not held up.
static SIGNED_OUT_LIMITS: Lazy<EndpointLimiters> =
    Lazy::new(|| signed_out_quota(SIGNED_OUT_REFUSALS_PER_HOUR));

/// Per signed-in user, for the same reason. Counts every request, because a refusal is logged before
/// it is known here; twice as many as the launches a user may start.
static SIGNED_IN_LIMITS: Lazy<EndpointLimiters> = Lazy::new(|| {
    EndpointLimiters::from_config(&RateLimitConfig {
        per_minute: Some(60),
        per_hour: Some(600),
        ..Default::default()
    })
});

#[derive(Deserialize)]
struct AuthParameters {
    #[serde(flatten)]
    request: AuthRequest,
    /// Set by our own page ([`REPOSTED_FIELD`]), so that a request is never posted again twice.
    reposted: Option<String>,
}

/**
GET and POST `/api/v0/lti/platform/auth` - Answers a tool's authentication request with a form that
posts the signed `id_token` to the tool.

The tool's site sends the browser here, so the `SameSite=Strict` session cookie is missing. The
first answer is then a page that posts the same parameters here again, now from our own site.
*/
#[instrument(skip_all)]
async fn get_auth(
    http_request: HttpRequest,
    parameters: Result<web::Query<AuthParameters>, actix_web::Error>,
    user: Result<AuthUser, ControllerError>,
    context: AuthContext,
) -> ControllerResult<HttpResponse> {
    let parameters = parameters.ok().map(web::Query::into_inner);
    answer(&http_request, parameters, user, context).await
}

#[instrument(skip_all)]
async fn post_auth(
    http_request: HttpRequest,
    user: Result<AuthUser, ControllerError>,
    context: AuthContext,
    parameters: Result<web::Form<AuthParameters>, actix_web::Error>,
) -> ControllerResult<HttpResponse> {
    let parameters = parameters.ok().map(web::Form::into_inner);
    answer(&http_request, parameters, user, context).await
}

type AuthContext = (
    web::Data<PgPool>,
    web::Data<LtiStateStore>,
    web::Data<LtiSigner>,
    web::Data<ApplicationConfiguration>,
);

/// `parameters` is `None` if the request could not be read, for example with a repeated parameter.
async fn answer(
    http_request: &HttpRequest,
    parameters: Option<AuthParameters>,
    user: Result<AuthUser, ControllerError>,
    (pool, store, signer, app_conf): AuthContext,
) -> ControllerResult<HttpResponse> {
    let token = skip_authorize();
    let texts = PageTexts::of(http_request);
    let user_id = signed_in_user(user)?;
    if let Some(user_id) = user_id {
        if let Err(retry_after) = SIGNED_IN_LIMITS.check_key(user_id.to_string()) {
            return token.authorized_ok(too_many_requests(
                texts,
                LtiErrorCode::TooManyRequests,
                retry_after,
            ));
        }
    } else {
        if let Some(AuthParameters {
            request,
            reposted: None,
        }) = &parameters
        {
            return token.authorized_ok(repost_form(&urls::auth(&app_conf), request.fields())?);
        }
        if let Err(retry_after) = SIGNED_OUT_LIMITS.check_key(client_key(http_request)) {
            return token.authorized_ok(too_many_requests(
                texts,
                LtiErrorCode::NotSignedIn,
                retry_after,
            ));
        }
    }
    let mut conn = pool.acquire().await?;
    let result = match parameters {
        Some(AuthParameters { request, .. }) => {
            launch::authorize(&mut conn, &store, &signer, &app_conf, user_id, request).await
        }
        None => Err(launch::refuse_unreadable(&mut conn, user_id).await),
    };
    token.authorized_ok(match result {
        Ok(response) => html::auto_submit_form(&response.redirect_uri, &response.fields()),
        Err(refused) => html::error_page(texts, refused.code, refused.reference_id),
    })
}

/// `None` without a usable session. Any other failure to read the user stays an error.
pub(super) fn signed_in_user(
    user: Result<AuthUser, ControllerError>,
) -> Result<Option<Uuid>, ControllerError> {
    match user {
        Ok(user) => Ok(Some(user.id)),
        Err(error)
            if matches!(
                error.error_type(),
                ControllerErrorType::Unauthorized | ControllerErrorType::NotFound
            ) =>
        {
            Ok(None)
        }
        Err(error) => Err(error),
    }
}

/// The page that posts `fields` to `address`, an endpoint of ours, once more and marked as reposted.
pub(super) fn repost_form(
    address: &str,
    mut fields: Vec<(&str, &str)>,
) -> Result<HttpResponse, ControllerError> {
    let own_url = Url::parse(address).map_err(as_controller_error(
        ControllerErrorType::InternalServerError,
        "BASE_URL is not a URL",
    ))?;
    fields.push((REPOSTED_FIELD, "1"));
    Ok(html::auto_submit_form(&own_url, &fields))
}

/**
Add a route for each controller in this module.

The name starts with an underline in order to appear before other functions in the module documentation.

We add the routes by calling the route method instead of using the route annotations because this method preserves the function signatures for documentation.
*/
pub fn _add_routes(cfg: &mut ServiceConfig) {
    cfg.service(
        web::resource("/auth")
            .route(web::get().to(get_auth))
            .route(web::post().to(post_auth)),
    );
}

#[cfg(test)]
mod tests;
