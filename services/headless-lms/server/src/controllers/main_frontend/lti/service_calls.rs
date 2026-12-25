/*!
Handlers for HTTP requests to `/api/v0/main-frontend/lti/service-calls`.

Requests made to platforms, for global admins.
*/

use headless_lms_lti::delivery::connection_check::{self, LtiConnectionCheck};
use headless_lms_lti::delivery::token_client::PlatformClient;
use headless_lms_lti::keys::LtiSigner;
use headless_lms_models::lti::lti_platform_registrations;
use headless_lms_models::lti::lti_service_calls::{self, LtiServiceCallPageRow};
use headless_lms_utils::cache::Cache;
use utoipa::OpenApi;

use super::registrations::authorize_admin;
use crate::controllers::helpers::pagination::{Page, parse_pagination};
use crate::domain::error::missing_controller_error;
use crate::prelude::*;

const DEFAULT_LIMIT: u32 = 50;

#[derive(OpenApi)]
#[openapi(paths(list_lti_service_calls, check_lti_platform_connection))]
pub(crate) struct MainFrontendLtiServiceCallsApiDoc;

/// The filters and the page of the service call log. An absent filter leaves out nothing.
#[derive(Debug, Deserialize)]
pub struct ListLtiServiceCallsQuery {
    page: Option<u32>,
    limit: Option<u32>,
    registration_id: Option<Uuid>,
    #[serde(default)]
    only_failed: bool,
}

/**
GET `/api/v0/main-frontend/lti/service-calls` - A page of the requests made to platforms, newest
first.
*/
#[instrument(skip_all)]
#[utoipa::path(
    get,
    path = "",
    operation_id = "listLtiServiceCalls",
    tag = "lti-diagnostics",
    params(
        ("page" = Option<u32>, Query, description = "Page number, from 1"),
        ("limit" = Option<u32>, Query, description = "Rows per page"),
        ("registration_id" = Option<Uuid>, Query, description = "The platform that was called"),
        ("only_failed" = Option<bool>, Query, description = "Leaves out requests that succeeded")
    ),
    responses((status = 200, description = "A page of the call log", body = Page<LtiServiceCallPageRow>))
)]
pub async fn list_lti_service_calls(
    user: AuthUser,
    pool: web::Data<PgPool>,
    query: web::Query<ListLtiServiceCallsQuery>,
) -> ControllerResult<web::Json<Page<LtiServiceCallPageRow>>> {
    let mut conn = pool.acquire().await?;
    let token = authorize_admin(&mut conn, &user).await?;
    let pagination = parse_pagination(query.page, query.limit, DEFAULT_LIMIT)?;
    let rows = lti_service_calls::get_page(
        &mut conn,
        query.registration_id,
        query.only_failed,
        pagination.limit(),
        pagination.offset(),
    )
    .await?;
    let total_count = rows.first().map_or(0, |row| row.total_count);
    token.authorized_ok(web::Json(Page::new(pagination, rows, total_count)))
}

/**
POST `/api/v0/main-frontend/lti/service-calls/registrations/{registration_id}/check-connection` - Asks
the platform for a token and reads its line items. Changes nothing on the platform.
*/
#[instrument(skip_all, fields(registration_id = %*registration_id))]
#[utoipa::path(
    post,
    path = "/registrations/{registration_id}/check-connection",
    operation_id = "checkLtiPlatformConnection",
    tag = "lti-diagnostics",
    params(("registration_id" = Uuid, Path, description = "Platform registration id")),
    responses(
        (status = 200, description = "How each service answered", body = LtiConnectionCheck),
        (status = 404, description = "No such platform"),
        (status = 422, description = "LTI is not set up on this server")
    )
)]
pub async fn check_lti_platform_connection(
    user: AuthUser,
    pool: web::Data<PgPool>,
    cache: web::Data<Cache>,
    // Missing while LTI is not set up.
    signer: Option<web::Data<LtiSigner>>,
    app_conf: web::Data<ApplicationConfiguration>,
    registration_id: web::Path<Uuid>,
) -> ControllerResult<web::Json<LtiConnectionCheck>> {
    let mut conn = pool.acquire().await?;
    let token = authorize_admin(&mut conn, &user).await?;
    let signer = signer.ok_or_else(missing_controller_error(
        ControllerErrorType::BadRequest,
        "LTI is not set up on this server",
    ))?;
    let registration = lti_platform_registrations::get_by_id(&mut conn, *registration_id).await?;
    // Not held during the requests, which may take long.
    drop(conn);
    let client = PlatformClient::new(
        pool.as_ref().clone(),
        cache.as_ref().clone(),
        signer.into_inner(),
        &app_conf.lti_configuration,
    );
    let check = connection_check::check_connection(&pool, client, &registration).await?;
    token.authorized_ok(web::Json(check))
}

/**
Add a route for each controller in this module.

The name starts with an underline in order to appear before other functions in the module documentation.

We add the routes by calling the route method instead of using the route annotations because this method preserves the function signatures for documentation.
*/
pub fn _add_routes(cfg: &mut ServiceConfig) {
    cfg.route("", web::get().to(list_lti_service_calls)).route(
        "/registrations/{registration_id}/check-connection",
        web::post().to(check_lti_platform_connection),
    );
}
