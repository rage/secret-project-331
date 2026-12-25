//! Tools that this app launches, and their deployments.

use headless_lms_lti::platform::token::GRANTABLE_SCOPES;
use headless_lms_lti::platform::tool_check::{self, LtiToolCheck};
use headless_lms_lti::platform::{registration, urls};
use headless_lms_lti::state::{LtiStateStore, LtiTokenRefusal};
use headless_lms_utils::safe_fetch::AllowedTargets;
use models::lti::{
    LtiRegistrationState, LtiRole,
    lti_launches::{self, LtiRecentLaunches},
    lti_tool_deployments::{self, LtiToolDeploymentScope, LtiToolDeploymentWithPlace},
    lti_tool_registrations::{self, LtiToolRegistration, NewLtiToolRegistration},
};
use utoipa::ToSchema;

use super::{
    LtiRegistrationStateChange, authorize_admin, bad_request, changed_since_shown,
    deployment_not_found, record_change,
};
use crate::prelude::*;

/// A tool with how it has worked lately.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct LtiToolListEntry {
    #[serde(flatten)]
    pub registration: LtiToolRegistration,
    pub launches: LtiRecentLaunches,
}

/// A tool with what its page shows.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct LtiToolDetails {
    pub registration: LtiToolRegistration,
    pub deployments: Vec<LtiToolDeploymentWithPlace>,
}

/// At most one of the two; neither makes the tool available everywhere.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct NewLtiToolDeploymentPayload {
    pub organization_id: Option<Uuid>,
    pub course_id: Option<Uuid>,
}

/// What the admin of a tool copies into it.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct LtiToolSetupValues {
    pub issuer: String,
    pub client_id: String,
    /// The same wherever the tool is available.
    pub deployment_id: String,
    pub auth_url: String,
    pub token_url: String,
    /// The `aud` that most tools send in a client assertion. The issuer is accepted, too.
    pub token_audience: String,
    pub jwks_url: String,
    /// The last token request of the tool that was refused, within a week.
    pub last_token_refusal: Option<LtiTokenRefusal>,
    /// Opens the tool as a test; works only for an active tool.
    pub test_launch_url: String,
}

/// An edit, refused if the registration has changed since `updated_at`.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct LtiToolRegistrationUpdate {
    pub updated_at: DateTime<Utc>,
    pub registration: NewLtiToolRegistration,
}

/// Adds what the tool is told about people.
fn shared(change: &str, tool: &LtiToolRegistration) -> String {
    let yes_no = |is_shared| if is_shared { "yes" } else { "no" };
    let (names, emails) = (yes_no(tool.share_name), yes_no(tool.share_email));
    format!("{change}, sends names: {names}, emails: {emails}")
}

fn already_deployed() -> ControllerError {
    bad_request("The tool is already deployed there.")
}

/// The tool as it is stored, or why it cannot be.
fn checked(
    app_conf: &ApplicationConfiguration,
    typed: NewLtiToolRegistration,
) -> Result<NewLtiToolRegistration, ControllerError> {
    registration::checked_tool(typed, AllowedTargets::for_lti(&app_conf.lti_configuration))
        .map_err(bad_request)
}

/// Writes who changed the registration into the launch log.
async fn record(
    conn: &mut PgConnection,
    id: Uuid,
    user: &AuthUser,
    what: &str,
) -> Result<(), ControllerError> {
    record_change(conn, LtiRole::Platform, id, user.id, what).await
}

/// GET `/api/v0/main-frontend/lti/registrations/tools/grantable-scopes`
#[utoipa::path(
    get,
    path = "/tools/grantable-scopes",
    operation_id = "listLtiToolGrantableScopes",
    tag = "lti",
    responses((status = 200, description = "The service scopes a tool can be allowed", body = [String]))
)]
#[instrument(skip_all)]
pub async fn list_grantable_scopes(
    pool: web::Data<PgPool>,
    user: AuthUser,
) -> ControllerResult<web::Json<Vec<String>>> {
    let mut conn = pool.acquire().await?;
    let token = authorize_admin(&mut conn, &user).await?;
    token.authorized_ok(web::Json(GRANTABLE_SCOPES.map(str::to_string).to_vec()))
}

/// GET `/api/v0/main-frontend/lti/registrations/tools`
#[utoipa::path(
    get,
    path = "/tools",
    operation_id = "listLtiToolRegistrations",
    tag = "lti",
    responses((status = 200, description = "Tool registrations", body = Vec<LtiToolListEntry>))
)]
#[instrument(skip_all)]
pub async fn list_tools(
    pool: web::Data<PgPool>,
    user: AuthUser,
) -> ControllerResult<web::Json<Vec<LtiToolListEntry>>> {
    let mut conn = pool.acquire().await?;
    let token = authorize_admin(&mut conn, &user).await?;
    let tools = lti_tool_registrations::get_all(&mut conn).await?;
    let launches = lti_launches::get_recent_by_registration(&mut conn, LtiRole::Platform).await?;
    let tools = tools
        .into_iter()
        .map(|registration| LtiToolListEntry {
            launches: launches.get(&registration.id).copied().unwrap_or_default(),
            registration,
        })
        .collect();
    token.authorized_ok(web::Json(tools))
}

/// POST `/api/v0/main-frontend/lti/registrations/tools`
#[utoipa::path(
    post,
    path = "/tools",
    operation_id = "createLtiToolRegistration",
    tag = "lti",
    request_body = NewLtiToolRegistration,
    responses((status = 200, description = "Created tool registration", body = LtiToolRegistration))
)]
#[instrument(skip_all)]
pub async fn create_tool(
    payload: web::Json<NewLtiToolRegistration>,
    pool: web::Data<PgPool>,
    app_conf: web::Data<ApplicationConfiguration>,
    user: AuthUser,
) -> ControllerResult<web::Json<LtiToolRegistration>> {
    let mut conn = pool.acquire().await?;
    let token = authorize_admin(&mut conn, &user).await?;
    let new = checked(&app_conf, payload.into_inner())?;
    let tool = lti_tool_registrations::insert(
        &mut conn,
        PKeyPolicy::Generate,
        &Uuid::new_v4().to_string(),
        LtiRegistrationState::Active,
        &new,
    )
    .await?;
    record(
        &mut conn,
        tool.id,
        &user,
        &shared("tool registration created", &tool),
    )
    .await?;
    token.authorized_ok(web::Json(tool))
}

/// GET `/api/v0/main-frontend/lti/registrations/tools/{id}`
#[utoipa::path(
    get,
    path = "/tools/{id}",
    operation_id = "getLtiToolRegistration",
    tag = "lti",
    params(("id" = Uuid, Path, description = "Tool registration id")),
    responses((status = 200, description = "Tool registration", body = LtiToolDetails))
)]
#[instrument(skip_all, fields(id = ?id))]
pub async fn get_tool(
    id: web::Path<Uuid>,
    pool: web::Data<PgPool>,
    user: AuthUser,
) -> ControllerResult<web::Json<LtiToolDetails>> {
    let mut conn = pool.acquire().await?;
    let token = authorize_admin(&mut conn, &user).await?;
    let registration = lti_tool_registrations::get_by_id(&mut conn, *id).await?;
    let deployments = lti_tool_deployments::get_by_registration_with_places(&mut conn, *id).await?;
    token.authorized_ok(web::Json(LtiToolDetails {
        registration,
        deployments,
    }))
}

/// PUT `/api/v0/main-frontend/lti/registrations/tools/{id}`
#[utoipa::path(
    put,
    path = "/tools/{id}",
    operation_id = "updateLtiToolRegistration",
    tag = "lti",
    params(("id" = Uuid, Path, description = "Tool registration id")),
    request_body = LtiToolRegistrationUpdate,
    responses((status = 200, description = "Updated tool registration", body = LtiToolRegistration))
)]
#[instrument(skip_all, fields(id = ?id))]
pub async fn update_tool(
    id: web::Path<Uuid>,
    payload: web::Json<LtiToolRegistrationUpdate>,
    pool: web::Data<PgPool>,
    app_conf: web::Data<ApplicationConfiguration>,
    user: AuthUser,
) -> ControllerResult<web::Json<LtiToolRegistration>> {
    let mut conn = pool.acquire().await?;
    let token = authorize_admin(&mut conn, &user).await?;
    let payload = payload.into_inner();
    let new = checked(&app_conf, payload.registration)?;
    let tool = lti_tool_registrations::update(&mut conn, *id, payload.updated_at, &new)
        .await?
        .ok_or_else(changed_since_shown)?;
    record(
        &mut conn,
        *id,
        &user,
        &shared("tool registration edited", &tool),
    )
    .await?;
    token.authorized_ok(web::Json(tool))
}

/// DELETE `/api/v0/main-frontend/lti/registrations/tools/{id}`
#[utoipa::path(
    delete,
    path = "/tools/{id}",
    operation_id = "deleteLtiToolRegistration",
    tag = "lti",
    params(("id" = Uuid, Path, description = "Tool registration id")),
    responses((status = 200, description = "Deleted"))
)]
#[instrument(skip_all, fields(id = ?id))]
pub async fn delete_tool(
    id: web::Path<Uuid>,
    pool: web::Data<PgPool>,
    user: AuthUser,
) -> ControllerResult<web::Json<()>> {
    let mut conn = pool.acquire().await?;
    let token = authorize_admin(&mut conn, &user).await?;
    lti_tool_registrations::get_by_id(&mut conn, *id).await?;
    lti_tool_registrations::delete(&mut conn, *id).await?;
    record(&mut conn, *id, &user, "tool registration deleted").await?;
    token.authorized_ok(web::Json(()))
}

/// PUT `/api/v0/main-frontend/lti/registrations/tools/{id}/state`
#[utoipa::path(
    put,
    path = "/tools/{id}/state",
    operation_id = "setLtiToolRegistrationState",
    tag = "lti",
    params(("id" = Uuid, Path, description = "Tool registration id")),
    request_body = LtiRegistrationStateChange,
    responses((status = 200, description = "Activated or deactivated tool registration", body = LtiToolRegistration))
)]
#[instrument(skip_all, fields(id = ?id))]
pub async fn set_tool_state(
    id: web::Path<Uuid>,
    change: web::Json<LtiRegistrationStateChange>,
    pool: web::Data<PgPool>,
    user: AuthUser,
) -> ControllerResult<web::Json<LtiToolRegistration>> {
    let mut conn = pool.acquire().await?;
    let token = authorize_admin(&mut conn, &user).await?;
    let (tool, what) = match *change {
        LtiRegistrationStateChange::Active { updated_at } => {
            let tool = lti_tool_registrations::activate(&mut conn, *id, updated_at)
                .await?
                .ok_or_else(changed_since_shown)?;
            let what = shared("tool registration activated", &tool);
            (tool, what)
        }
        LtiRegistrationStateChange::Inactive => {
            let state = LtiRegistrationState::Inactive;
            let tool = lti_tool_registrations::set_state(&mut conn, *id, state).await?;
            (tool, "tool registration deactivated".to_string())
        }
    };
    record(&mut conn, *id, &user, &what).await?;
    token.authorized_ok(web::Json(tool))
}

/// POST `/api/v0/main-frontend/lti/registrations/tools/{id}/check` - Checks now whether the tool's
/// addresses answer.
#[utoipa::path(
    post,
    path = "/tools/{id}/check",
    operation_id = "checkLtiTool",
    tag = "lti",
    params(("id" = Uuid, Path, description = "Tool registration id")),
    responses((status = 200, description = "What the check found", body = LtiToolCheck))
)]
#[instrument(skip_all, fields(id = ?id))]
pub async fn check_tool(
    id: web::Path<Uuid>,
    pool: web::Data<PgPool>,
    app_conf: web::Data<ApplicationConfiguration>,
    user: AuthUser,
) -> ControllerResult<web::Json<LtiToolCheck>> {
    let mut conn = pool.acquire().await?;
    let token = authorize_admin(&mut conn, &user).await?;
    let tool = lti_tool_registrations::get_by_id(&mut conn, *id).await?;
    // The tool may take long to answer.
    drop(conn);
    let targets = AllowedTargets::for_lti(&app_conf.lti_configuration);
    token.authorized_ok(web::Json(tool_check::check_tool(&tool, targets).await))
}

/// GET `/api/v0/main-frontend/lti/registrations/tools/{id}/setup-values`
#[utoipa::path(
    get,
    path = "/tools/{id}/setup-values",
    operation_id = "getLtiToolSetupValues",
    tag = "lti",
    params(("id" = Uuid, Path, description = "Tool registration id")),
    responses((status = 200, description = "What to copy into the tool", body = LtiToolSetupValues))
)]
#[instrument(skip_all, fields(id = ?id))]
pub async fn get_tool_setup_values(
    id: web::Path<Uuid>,
    pool: web::Data<PgPool>,
    app_conf: web::Data<ApplicationConfiguration>,
    state_store: web::Data<LtiStateStore>,
    user: AuthUser,
) -> ControllerResult<web::Json<LtiToolSetupValues>> {
    let mut conn = pool.acquire().await?;
    let token = authorize_admin(&mut conn, &user).await?;
    let tool = lti_tool_registrations::get_by_id(&mut conn, *id).await?;
    token.authorized_ok(web::Json(LtiToolSetupValues {
        issuer: urls::issuer(&app_conf),
        deployment_id: urls::deployment_id(&tool),
        client_id: tool.client_id,
        auth_url: urls::auth(&app_conf),
        token_url: urls::token(&app_conf),
        token_audience: urls::token(&app_conf),
        jwks_url: registration::platform_jwks_url(&app_conf),
        last_token_refusal: state_store.last_token_refusal(tool.id).await,
        test_launch_url: registration::tool_test_launch_url(&app_conf, tool.id),
    }))
}

/// POST `/api/v0/main-frontend/lti/registrations/tools/{id}/deployments`
#[utoipa::path(
    post,
    path = "/tools/{id}/deployments",
    operation_id = "addLtiToolDeployment",
    tag = "lti",
    params(("id" = Uuid, Path, description = "Tool registration id")),
    request_body = NewLtiToolDeploymentPayload,
    responses((status = 200, description = "Added deployment id", body = Uuid))
)]
#[instrument(skip_all, fields(id = ?id))]
pub async fn add_tool_deployment(
    id: web::Path<Uuid>,
    payload: web::Json<NewLtiToolDeploymentPayload>,
    pool: web::Data<PgPool>,
    user: AuthUser,
) -> ControllerResult<web::Json<Uuid>> {
    let mut conn = pool.acquire().await?;
    let token = authorize_admin(&mut conn, &user).await?;
    lti_tool_registrations::get_by_id(&mut conn, *id).await?;
    let scope = match (payload.organization_id, payload.course_id) {
        (None, None) => LtiToolDeploymentScope::Global,
        (Some(organization_id), None) => {
            models::organizations::get_organization(&mut conn, organization_id).await?;
            LtiToolDeploymentScope::Organization(organization_id)
        }
        (None, Some(course_id)) => {
            models::courses::get_course(&mut conn, course_id).await?;
            LtiToolDeploymentScope::Course(course_id)
        }
        _ => return Err(bad_request("Choose an organization or a course, not both.")),
    };
    let taken = lti_tool_deployments::get_by_registration(&mut conn, *id)
        .await?
        .iter()
        .any(|d| d.organization_id == payload.organization_id && d.course_id == payload.course_id);
    if taken {
        return Err(already_deployed());
    }
    let deployment = lti_tool_deployments::insert(&mut conn, PKeyPolicy::Generate, *id, scope)
        .await
        .map_err(|err| match err.error_type() {
            // Added concurrently, after the check above.
            ModelErrorType::DatabaseConstraint { constraint, .. }
                if constraint == lti_tool_deployments::PLACE_CONSTRAINT =>
            {
                already_deployed()
            }
            _ => err.into(),
        })?;
    record(
        &mut conn,
        *id,
        &user,
        &format!("deployment {} added", deployment.id),
    )
    .await?;
    token.authorized_ok(web::Json(deployment.id))
}

/// DELETE `/api/v0/main-frontend/lti/registrations/tools/{id}/deployments/{deployment_id}`
#[utoipa::path(
    delete,
    path = "/tools/{id}/deployments/{deployment_id}",
    operation_id = "deleteLtiToolDeployment",
    tag = "lti",
    params(
        ("id" = Uuid, Path, description = "Tool registration id"),
        ("deployment_id" = Uuid, Path, description = "Deployment id")
    ),
    responses((status = 200, description = "Deleted"))
)]
#[instrument(skip_all, fields(ids = ?ids))]
pub async fn delete_tool_deployment(
    ids: web::Path<(Uuid, Uuid)>,
    pool: web::Data<PgPool>,
    user: AuthUser,
) -> ControllerResult<web::Json<()>> {
    let mut conn = pool.acquire().await?;
    let token = authorize_admin(&mut conn, &user).await?;
    let (registration_id, deployment_id) = ids.into_inner();
    let deployment = lti_tool_deployments::get_by_id(&mut conn, deployment_id).await?;
    if deployment.lti_tool_registration_id != registration_id {
        return Err(deployment_not_found());
    }
    lti_tool_deployments::delete(&mut conn, deployment_id).await?;
    record(
        &mut conn,
        registration_id,
        &user,
        &format!("deployment {deployment_id} removed"),
    )
    .await?;
    token.authorized_ok(web::Json(()))
}
