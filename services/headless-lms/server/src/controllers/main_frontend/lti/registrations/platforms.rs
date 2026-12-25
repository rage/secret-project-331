//! Platforms that launch this app, their drafts and their deployments.

use std::collections::HashMap;

use headless_lms_lti::platform::registration;
use headless_lms_lti::tool::registration::new_registration_link;
use headless_lms_utils::safe_fetch::AllowedTargets;
use headless_lms_utils::strings::non_empty_trimmed;
use models::lti::{
    LtiRegistrationState, LtiRole,
    lti_delivery_pauses::{self, PlatformPause},
    lti_launches::{self, LtiRecentLaunches},
    lti_platform_deployments::{self, LtiPlatformDeployment},
    lti_platform_registrations::{self, LtiPlatformRegistration, NewLtiPlatformRegistration},
};
use models::secret::OutboundSecret;
use utoipa::ToSchema;

use super::{
    LtiRegistrationStateChange, authorize_admin, bad_request, changed_since_shown,
    deployment_not_found, record_change,
};
use crate::domain::error::missing_controller_error;
use crate::prelude::*;

/// A platform with how it has worked lately.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct LtiPlatformListEntry {
    #[serde(flatten)]
    pub registration: LtiPlatformRegistration,
    pub launches: LtiRecentLaunches,
    pub sending_pause: Option<PlatformPause>,
}

/// A platform with what its page shows.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct LtiPlatformDetails {
    pub registration: LtiPlatformRegistration,
    pub deployments: Vec<LtiPlatformDeployment>,
    pub sending_pause: Option<PlatformPause>,
}

/// The pauses of the platforms that have one now.
async fn sending_pauses(
    conn: &mut PgConnection,
) -> Result<HashMap<Uuid, PlatformPause>, ControllerError> {
    let paused = lti_delivery_pauses::get_paused_platforms(conn).await?;
    let paused = paused
        .into_iter()
        .map(|pause| (pause.registration_id, pause));
    Ok(paused.collect())
}

/// A deployment to accept launches from.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct NewLtiPlatformDeploymentPayload {
    /// The platform's own id.
    pub deployment_id: String,
    pub name: Option<String>,
}

/// What the admin of a platform copies into it.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct LtiPlatformSetupValues {
    pub login_url: String,
    pub launch_url: String,
    pub deep_linking_url: String,
    pub jwks_url: String,
    /// The custom parameter that picks what a link opens.
    pub custom_parameter: String,
}

/// A platform registration that the platform itself will fill in.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct LtiPlatformDraftPayload {
    pub name: String,
    /// The platform's other sites, which its configuration may name.
    #[serde(default)]
    pub extra_origins: Vec<String>,
}

/// An edit of a draft, refused if it has changed since `updated_at` or is no longer a draft.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct LtiPlatformDraftUpdate {
    pub updated_at: DateTime<Utc>,
    pub draft: LtiPlatformDraftPayload,
}

/// What the platform's admin opens.
#[derive(Clone, Serialize, Deserialize, ToSchema)]
pub struct LtiPlatformRegistrationLink {
    #[schema(value_type = String)]
    pub url: OutboundSecret,
    pub expires_at: DateTime<Utc>,
}

/// An edit, refused if the registration has changed since `updated_at`.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct LtiPlatformRegistrationUpdate {
    pub updated_at: DateTime<Utc>,
    pub registration: NewLtiPlatformRegistration,
}

impl From<LtiPlatformDraftPayload> for NewLtiPlatformRegistration {
    fn from(draft: LtiPlatformDraftPayload) -> Self {
        Self {
            name: draft.name,
            extra_origins: draft.extra_origins,
            ..Default::default()
        }
    }
}

fn targets(app_conf: &ApplicationConfiguration) -> AllowedTargets {
    AllowedTargets::for_lti(&app_conf.lti_configuration)
}

/// Writes who changed the registration into the launch log.
async fn record(
    conn: &mut PgConnection,
    id: Uuid,
    user: &AuthUser,
    what: &str,
) -> Result<(), ControllerError> {
    record_change(conn, LtiRole::Tool, id, user.id, what).await
}

/// GET `/api/v0/main-frontend/lti/registrations/platforms`
#[utoipa::path(
    get,
    path = "/platforms",
    operation_id = "listLtiPlatformRegistrations",
    tag = "lti",
    responses((status = 200, description = "Platform registrations", body = Vec<LtiPlatformListEntry>))
)]
#[instrument(skip_all)]
pub async fn list_platforms(
    pool: web::Data<PgPool>,
    user: AuthUser,
) -> ControllerResult<web::Json<Vec<LtiPlatformListEntry>>> {
    let mut conn = pool.acquire().await?;
    let token = authorize_admin(&mut conn, &user).await?;
    let platforms = lti_platform_registrations::get_all(&mut conn).await?;
    let launches = lti_launches::get_recent_by_registration(&mut conn, LtiRole::Tool).await?;
    let mut pauses = sending_pauses(&mut conn).await?;
    let platforms = platforms
        .into_iter()
        .map(|registration| LtiPlatformListEntry {
            launches: launches.get(&registration.id).copied().unwrap_or_default(),
            sending_pause: pauses.remove(&registration.id),
            registration,
        })
        .collect();
    token.authorized_ok(web::Json(platforms))
}

/// POST `/api/v0/main-frontend/lti/registrations/platforms`
#[utoipa::path(
    post,
    path = "/platforms",
    operation_id = "createLtiPlatformRegistration",
    tag = "lti",
    request_body = NewLtiPlatformRegistration,
    responses((status = 200, description = "Created platform registration", body = LtiPlatformRegistration))
)]
#[instrument(skip_all)]
pub async fn create_platform(
    payload: web::Json<NewLtiPlatformRegistration>,
    pool: web::Data<PgPool>,
    app_conf: web::Data<ApplicationConfiguration>,
    user: AuthUser,
) -> ControllerResult<web::Json<LtiPlatformRegistration>> {
    let mut conn = pool.acquire().await?;
    let token = authorize_admin(&mut conn, &user).await?;
    let new = registration::checked_platform(payload.into_inner(), targets(&app_conf))
        .map_err(bad_request)?;
    let state = LtiRegistrationState::Active;
    let platform =
        lti_platform_registrations::insert(&mut conn, PKeyPolicy::Generate, state, &new).await?;
    record(
        &mut conn,
        platform.id,
        &user,
        "platform registration created",
    )
    .await?;
    token.authorized_ok(web::Json(platform))
}

/// POST `/api/v0/main-frontend/lti/registrations/platforms/drafts`
#[utoipa::path(
    post,
    path = "/platforms/drafts",
    operation_id = "createLtiPlatformDraft",
    tag = "lti",
    request_body = LtiPlatformDraftPayload,
    responses((status = 200, description = "Created draft registration", body = LtiPlatformRegistration))
)]
#[instrument(skip_all)]
pub async fn create_platform_draft(
    payload: web::Json<LtiPlatformDraftPayload>,
    pool: web::Data<PgPool>,
    app_conf: web::Data<ApplicationConfiguration>,
    user: AuthUser,
) -> ControllerResult<web::Json<LtiPlatformRegistration>> {
    let mut conn = pool.acquire().await?;
    let token = authorize_admin(&mut conn, &user).await?;
    let new = registration::checked_draft(payload.into_inner().into(), targets(&app_conf))
        .map_err(bad_request)?;
    let state = LtiRegistrationState::Pending;
    let platform =
        lti_platform_registrations::insert(&mut conn, PKeyPolicy::Generate, state, &new).await?;
    record(&mut conn, platform.id, &user, "platform draft created").await?;
    token.authorized_ok(web::Json(platform))
}

/// PUT `/api/v0/main-frontend/lti/registrations/platforms/{id}/draft`
#[utoipa::path(
    put,
    path = "/platforms/{id}/draft",
    operation_id = "updateLtiPlatformDraft",
    tag = "lti",
    params(("id" = Uuid, Path, description = "Platform registration id")),
    request_body = LtiPlatformDraftUpdate,
    responses((status = 200, description = "Updated draft registration", body = LtiPlatformRegistration))
)]
#[instrument(skip_all, fields(id = ?id))]
pub async fn update_platform_draft(
    id: web::Path<Uuid>,
    payload: web::Json<LtiPlatformDraftUpdate>,
    pool: web::Data<PgPool>,
    app_conf: web::Data<ApplicationConfiguration>,
    user: AuthUser,
) -> ControllerResult<web::Json<LtiPlatformRegistration>> {
    let mut conn = pool.acquire().await?;
    let token = authorize_admin(&mut conn, &user).await?;
    let payload = payload.into_inner();
    let existing = lti_platform_registrations::get_by_id(&mut conn, *id).await?;
    // This edit writes no addresses, so it would blank the ones a platform has filled in.
    if existing.state != LtiRegistrationState::Pending || existing.issuer.is_some() {
        return Err(changed_since_shown());
    }
    let new = registration::checked_draft(payload.draft.into(), targets(&app_conf))
        .map_err(bad_request)?;
    let platform = lti_platform_registrations::update(&mut conn, *id, payload.updated_at, &new)
        .await?
        .ok_or_else(changed_since_shown)?;
    record(&mut conn, *id, &user, "platform draft edited").await?;
    token.authorized_ok(web::Json(platform))
}

/// POST `/api/v0/main-frontend/lti/registrations/platforms/{id}/registration-link`
///
/// Cancels the draft's earlier link.
#[utoipa::path(
    post,
    path = "/platforms/{id}/registration-link",
    operation_id = "createLtiPlatformRegistrationLink",
    tag = "lti",
    params(("id" = Uuid, Path, description = "Platform registration id")),
    responses((status = 200, description = "A new registration link", body = LtiPlatformRegistrationLink))
)]
#[instrument(skip_all, fields(id = ?id))]
pub async fn create_platform_registration_link(
    id: web::Path<Uuid>,
    pool: web::Data<PgPool>,
    app_conf: web::Data<ApplicationConfiguration>,
    user: AuthUser,
) -> ControllerResult<web::Json<LtiPlatformRegistrationLink>> {
    let mut conn = pool.acquire().await?;
    let token = authorize_admin(&mut conn, &user).await?;
    let link = new_registration_link(&mut conn, &app_conf, *id)
        .await?
        .ok_or_else(missing_controller_error(
            ControllerErrorType::Conflict,
            "The registration no longer waits for a platform.",
        ))?;
    token.authorized_ok(web::Json(LtiPlatformRegistrationLink {
        url: link.url.into(),
        expires_at: link.expires_at,
    }))
}

/// GET `/api/v0/main-frontend/lti/registrations/platforms/setup-values`
#[utoipa::path(
    get,
    path = "/platforms/setup-values",
    operation_id = "getLtiPlatformSetupValues",
    tag = "lti",
    responses((status = 200, description = "What to copy into a platform", body = LtiPlatformSetupValues))
)]
#[instrument(skip_all)]
pub async fn get_platform_setup_values(
    pool: web::Data<PgPool>,
    app_conf: web::Data<ApplicationConfiguration>,
    user: AuthUser,
) -> ControllerResult<web::Json<LtiPlatformSetupValues>> {
    let mut conn = pool.acquire().await?;
    let token = authorize_admin(&mut conn, &user).await?;
    token.authorized_ok(web::Json(LtiPlatformSetupValues {
        login_url: registration::tool_login_url(&app_conf),
        launch_url: registration::tool_launch_url(&app_conf),
        deep_linking_url: registration::tool_deep_link_url(&app_conf),
        jwks_url: registration::tool_jwks_url(&app_conf),
        custom_parameter: "target=exam:<exam id>".to_string(),
    }))
}

/// GET `/api/v0/main-frontend/lti/registrations/platforms/{id}`
#[utoipa::path(
    get,
    path = "/platforms/{id}",
    operation_id = "getLtiPlatformRegistration",
    tag = "lti",
    params(("id" = Uuid, Path, description = "Platform registration id")),
    responses((status = 200, description = "Platform registration and its deployments", body = LtiPlatformDetails))
)]
#[instrument(skip_all, fields(id = ?id))]
pub async fn get_platform(
    id: web::Path<Uuid>,
    pool: web::Data<PgPool>,
    user: AuthUser,
) -> ControllerResult<web::Json<LtiPlatformDetails>> {
    let mut conn = pool.acquire().await?;
    let token = authorize_admin(&mut conn, &user).await?;
    let registration = lti_platform_registrations::get_by_id(&mut conn, *id).await?;
    let deployments = lti_platform_deployments::get_by_registration(&mut conn, *id).await?;
    let sending_pause = sending_pauses(&mut conn).await?.remove(&*id);
    token.authorized_ok(web::Json(LtiPlatformDetails {
        registration,
        deployments,
        sending_pause,
    }))
}

/// PUT `/api/v0/main-frontend/lti/registrations/platforms/{id}`
#[utoipa::path(
    put,
    path = "/platforms/{id}",
    operation_id = "updateLtiPlatformRegistration",
    tag = "lti",
    params(("id" = Uuid, Path, description = "Platform registration id")),
    request_body = LtiPlatformRegistrationUpdate,
    responses((status = 200, description = "Updated platform registration", body = LtiPlatformRegistration))
)]
#[instrument(skip_all, fields(id = ?id))]
pub async fn update_platform(
    id: web::Path<Uuid>,
    payload: web::Json<LtiPlatformRegistrationUpdate>,
    pool: web::Data<PgPool>,
    app_conf: web::Data<ApplicationConfiguration>,
    user: AuthUser,
) -> ControllerResult<web::Json<LtiPlatformRegistration>> {
    let mut conn = pool.acquire().await?;
    let token = authorize_admin(&mut conn, &user).await?;
    let payload = payload.into_inner();
    let new = registration::checked_platform(payload.registration, targets(&app_conf))
        .map_err(bad_request)?;
    let platform = lti_platform_registrations::update(&mut conn, *id, payload.updated_at, &new)
        .await?
        .ok_or_else(changed_since_shown)?;
    record(&mut conn, *id, &user, "platform registration edited").await?;
    token.authorized_ok(web::Json(platform))
}

/// DELETE `/api/v0/main-frontend/lti/registrations/platforms/{id}`
#[utoipa::path(
    delete,
    path = "/platforms/{id}",
    operation_id = "deleteLtiPlatformRegistration",
    tag = "lti",
    params(("id" = Uuid, Path, description = "Platform registration id")),
    responses((status = 200, description = "Deleted"))
)]
#[instrument(skip_all, fields(id = ?id))]
pub async fn delete_platform(
    id: web::Path<Uuid>,
    pool: web::Data<PgPool>,
    user: AuthUser,
) -> ControllerResult<web::Json<()>> {
    let mut conn = pool.acquire().await?;
    let token = authorize_admin(&mut conn, &user).await?;
    lti_platform_registrations::get_by_id(&mut conn, *id).await?;
    lti_platform_registrations::delete(&mut conn, *id).await?;
    record(&mut conn, *id, &user, "platform registration deleted").await?;
    token.authorized_ok(web::Json(()))
}

/// PUT `/api/v0/main-frontend/lti/registrations/platforms/{id}/state`
#[utoipa::path(
    put,
    path = "/platforms/{id}/state",
    operation_id = "setLtiPlatformRegistrationState",
    tag = "lti",
    params(("id" = Uuid, Path, description = "Platform registration id")),
    request_body = LtiRegistrationStateChange,
    responses((status = 200, description = "Activated or deactivated platform registration", body = LtiPlatformRegistration))
)]
#[instrument(skip_all, fields(id = ?id))]
pub async fn set_platform_state(
    id: web::Path<Uuid>,
    change: web::Json<LtiRegistrationStateChange>,
    pool: web::Data<PgPool>,
    user: AuthUser,
) -> ControllerResult<web::Json<LtiPlatformRegistration>> {
    let mut conn = pool.acquire().await?;
    let token = authorize_admin(&mut conn, &user).await?;
    let (platform, what) = match *change {
        LtiRegistrationStateChange::Active { updated_at } => {
            let existing = lti_platform_registrations::get_by_id(&mut conn, *id).await?;
            existing.endpoints()?;
            let platform = lti_platform_registrations::activate(&mut conn, *id, updated_at)
                .await?
                .ok_or_else(changed_since_shown)?;
            (platform, "platform registration activated")
        }
        LtiRegistrationStateChange::Inactive => {
            let state = LtiRegistrationState::Inactive;
            let platform = lti_platform_registrations::set_state(&mut conn, *id, state).await?;
            (platform, "platform registration deactivated")
        }
    };
    record(&mut conn, *id, &user, what).await?;
    token.authorized_ok(web::Json(platform))
}

/// POST `/api/v0/main-frontend/lti/registrations/platforms/{id}/deployments`
#[utoipa::path(
    post,
    path = "/platforms/{id}/deployments",
    operation_id = "addLtiPlatformDeployment",
    tag = "lti",
    params(("id" = Uuid, Path, description = "Platform registration id")),
    request_body = NewLtiPlatformDeploymentPayload,
    responses((status = 200, description = "Added deployment", body = LtiPlatformDeployment))
)]
#[instrument(skip_all, fields(id = ?id))]
pub async fn add_platform_deployment(
    id: web::Path<Uuid>,
    payload: web::Json<NewLtiPlatformDeploymentPayload>,
    pool: web::Data<PgPool>,
    user: AuthUser,
) -> ControllerResult<web::Json<LtiPlatformDeployment>> {
    let mut conn = pool.acquire().await?;
    let token = authorize_admin(&mut conn, &user).await?;
    lti_platform_registrations::get_by_id(&mut conn, *id).await?;
    let payload = payload.into_inner();
    let Some(deployment_id) = non_empty_trimmed(&payload.deployment_id) else {
        return Err(bad_request("Deployment ID is required."));
    };
    let deployment = lti_platform_deployments::insert(
        &mut conn,
        PKeyPolicy::Generate,
        *id,
        deployment_id,
        payload.name.as_deref().and_then(non_empty_trimmed),
    )
    .await
    .map_err(|err| match err.error_type() {
        ModelErrorType::DatabaseConstraint { constraint, .. }
            if constraint == lti_platform_deployments::DEPLOYMENT_CONSTRAINT =>
        {
            bad_request("This deployment is already registered.")
        }
        _ => err.into(),
    })?;
    record(
        &mut conn,
        *id,
        &user,
        &format!("deployment {} added", deployment.deployment_id),
    )
    .await?;
    token.authorized_ok(web::Json(deployment))
}

/// DELETE `/api/v0/main-frontend/lti/registrations/platforms/{id}/deployments/{deployment_row_id}`
#[utoipa::path(
    delete,
    path = "/platforms/{id}/deployments/{deployment_row_id}",
    operation_id = "deleteLtiPlatformDeployment",
    tag = "lti",
    params(
        ("id" = Uuid, Path, description = "Platform registration id"),
        ("deployment_row_id" = Uuid, Path, description = "Deployment row id")
    ),
    responses((status = 200, description = "Deleted"))
)]
#[instrument(skip_all, fields(ids = ?ids))]
pub async fn delete_platform_deployment(
    ids: web::Path<(Uuid, Uuid)>,
    pool: web::Data<PgPool>,
    user: AuthUser,
) -> ControllerResult<web::Json<()>> {
    let mut conn = pool.acquire().await?;
    let token = authorize_admin(&mut conn, &user).await?;
    let (registration_id, deployment_row_id) = ids.into_inner();
    let deployment = lti_platform_deployments::get_by_id(&mut conn, deployment_row_id).await?;
    if deployment.lti_platform_registration_id != registration_id {
        return Err(deployment_not_found());
    }
    lti_platform_deployments::delete(&mut conn, deployment_row_id).await?;
    record(
        &mut conn,
        registration_id,
        &user,
        &format!("deployment {} removed", deployment.deployment_id),
    )
    .await?;
    token.authorized_ok(web::Json(()))
}
