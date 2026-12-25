/*!
Handlers for HTTP requests to `/api/v0/main-frontend/lti/registrations`.

Platform and tool registrations and their deployments, for global admins only.
*/

use headless_lms_lti::audit::LaunchLog;
use models::lti::LtiRole;
use utoipa::{OpenApi, ToSchema};

use crate::{domain::authorization::AuthorizationToken, prelude::*};

mod platforms;
#[cfg(test)]
mod tests;
mod tools;

#[derive(OpenApi)]
#[openapi(paths(
    get_settings,
    platforms::list_platforms,
    platforms::create_platform,
    platforms::create_platform_draft,
    platforms::update_platform_draft,
    platforms::create_platform_registration_link,
    platforms::get_platform_setup_values,
    platforms::get_platform,
    platforms::update_platform,
    platforms::delete_platform,
    platforms::set_platform_state,
    platforms::add_platform_deployment,
    platforms::delete_platform_deployment,
    tools::list_grantable_scopes,
    tools::list_tools,
    tools::create_tool,
    tools::get_tool,
    tools::update_tool,
    tools::delete_tool,
    tools::set_tool_state,
    tools::check_tool,
    tools::get_tool_setup_values,
    tools::add_tool_deployment,
    tools::delete_tool_deployment
))]
pub(crate) struct MainFrontendLtiRegistrationsApiDoc;

/// Activates or deactivates a registration.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, ToSchema)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum LtiRegistrationStateChange {
    /// Refused if the registration has changed since `updated_at`: an admin approves what they saw.
    Active { updated_at: DateTime<Utc> },
    /// Always possible, because it is the emergency stop.
    Inactive,
}

/// What the server's configuration turns on.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct LtiAdminSettings {
    pub tools_enabled: bool,
}

pub(crate) async fn authorize_admin(
    conn: &mut PgConnection,
    user: &AuthUser,
) -> Result<AuthorizationToken, ControllerError> {
    let token = authorize(
        conn,
        Act::Administrate,
        Some(user.id),
        Res::GlobalPermissions,
    )
    .await?;
    Ok(token)
}

/// Writes who changed a registration into the launch log.
async fn record_change(
    conn: &mut PgConnection,
    our_role: LtiRole,
    registration_id: Uuid,
    user_id: Uuid,
    what: &str,
) -> Result<(), ControllerError> {
    let change = LaunchLog {
        registration_id: Some(registration_id),
        user_id: Some(user_id),
        detail: Some(what.to_string()),
        ..LaunchLog::new(our_role)
    };
    change.record_accepted(conn).await?;
    Ok(())
}

fn bad_request(message: impl Into<String>) -> ControllerError {
    controller_err!(BadRequest, message.into())
}

fn changed_since_shown() -> ControllerError {
    controller_err!(
        Conflict,
        "The registration has changed. Reload the page and check it again.".to_string()
    )
}

fn deployment_not_found() -> ControllerError {
    controller_err!(NotFound, "Deployment not found".to_string())
}

/// GET `/api/v0/main-frontend/lti/registrations/settings`
#[utoipa::path(
    get,
    path = "/settings",
    operation_id = "getLtiAdminSettings",
    tag = "lti",
    responses((status = 200, description = "Which parts of LTI are on", body = LtiAdminSettings))
)]
#[instrument(skip_all)]
async fn get_settings(
    pool: web::Data<PgPool>,
    app_conf: web::Data<ApplicationConfiguration>,
    user: AuthUser,
) -> ControllerResult<web::Json<LtiAdminSettings>> {
    let mut conn = pool.acquire().await?;
    let token = authorize_admin(&mut conn, &user).await?;
    token.authorized_ok(web::Json(LtiAdminSettings {
        tools_enabled: app_conf.lti_configuration.tools_enabled,
    }))
}

/**
Add a route for each controller in this module.

The name starts with an underline in order to appear before other functions in the module documentation.

We add the routes by calling the route method instead of using the route annotations because this method preserves the function signatures for documentation.
*/
pub fn _add_routes(cfg: &mut ServiceConfig) {
    cfg.route("/settings", web::get().to(get_settings))
        .route("/platforms", web::get().to(platforms::list_platforms))
        .route("/platforms", web::post().to(platforms::create_platform))
        // Before `/platforms/{id}`, which would match it too.
        .route(
            "/platforms/setup-values",
            web::get().to(platforms::get_platform_setup_values),
        )
        .route(
            "/platforms/drafts",
            web::post().to(platforms::create_platform_draft),
        )
        .route("/platforms/{id}", web::get().to(platforms::get_platform))
        .route("/platforms/{id}", web::put().to(platforms::update_platform))
        .route(
            "/platforms/{id}",
            web::delete().to(platforms::delete_platform),
        )
        .route(
            "/platforms/{id}/draft",
            web::put().to(platforms::update_platform_draft),
        )
        .route(
            "/platforms/{id}/registration-link",
            web::post().to(platforms::create_platform_registration_link),
        )
        .route(
            "/platforms/{id}/state",
            web::put().to(platforms::set_platform_state),
        )
        .route(
            "/platforms/{id}/deployments",
            web::post().to(platforms::add_platform_deployment),
        )
        .route(
            "/platforms/{id}/deployments/{deployment_row_id}",
            web::delete().to(platforms::delete_platform_deployment),
        )
        // Before `/tools/{id}`, which would match it too.
        .route(
            "/tools/grantable-scopes",
            web::get().to(tools::list_grantable_scopes),
        )
        .route("/tools", web::get().to(tools::list_tools))
        .route("/tools", web::post().to(tools::create_tool))
        .route("/tools/{id}", web::get().to(tools::get_tool))
        .route("/tools/{id}", web::put().to(tools::update_tool))
        .route("/tools/{id}", web::delete().to(tools::delete_tool))
        .route("/tools/{id}/state", web::put().to(tools::set_tool_state))
        .route("/tools/{id}/check", web::post().to(tools::check_tool))
        .route(
            "/tools/{id}/setup-values",
            web::get().to(tools::get_tool_setup_values),
        )
        .route(
            "/tools/{id}/deployments",
            web::post().to(tools::add_tool_deployment),
        )
        .route(
            "/tools/{id}/deployments/{deployment_id}",
            web::delete().to(tools::delete_tool_deployment),
        );
}
