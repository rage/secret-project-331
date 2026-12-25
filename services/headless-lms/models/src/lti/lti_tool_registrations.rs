//! External tools this app launches.

use std::collections::BTreeMap;

use utoipa::ToSchema;

use super::LtiRegistrationState;
use crate::prelude::*;

/// A tool, how to launch it and what it may receive.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct LtiToolRegistration {
    pub id: Uuid,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
    pub name: String,
    pub state: LtiRegistrationState,
    pub client_id: String,
    pub login_url: String,
    pub target_link_uri: String,
    /// `None` when the tool has no content picker.
    pub deep_linking_url: Option<String>,
    pub redirect_uris: Vec<String>,
    pub jwks_url: Option<String>,
    /// Wins over `jwks_url`.
    pub public_key_pem: Option<String>,
    pub allowed_scopes: Vec<String>,
    pub share_name: bool,
    pub share_email: bool,
    /// Lets the tool's frame ask for the microphone, the camera and the screen.
    pub allow_media_capture: bool,
    /// An object of strings.
    pub custom_parameters: serde_json::Value,
    pub operator_name: Option<String>,
    pub privacy_policy_url: Option<String>,
}

/// What an admin decides. The client id is chosen once, in [`insert`], and the state changes on its own.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct NewLtiToolRegistration {
    pub name: String,
    pub login_url: String,
    pub target_link_uri: String,
    pub deep_linking_url: Option<String>,
    pub redirect_uris: Vec<String>,
    /// Exactly one of this and `public_key_pem`.
    pub jwks_url: Option<String>,
    pub public_key_pem: Option<String>,
    pub allowed_scopes: Vec<String>,
    pub share_name: bool,
    pub share_email: bool,
    /// Lets the tool's frame ask for the microphone, the camera and the screen.
    pub allow_media_capture: bool,
    /// Sent in every launch.
    pub custom_parameters: BTreeMap<String, String>,
    /// Who runs the tool, as the notice to learners names them.
    pub operator_name: Option<String>,
    pub privacy_policy_url: Option<String>,
}

/// Adds a tool. `client_id` is ours to choose and must never have been used, even by a deleted tool.
pub async fn insert(
    conn: &mut PgConnection,
    pkey_policy: PKeyPolicy<Uuid>,
    client_id: &str,
    state: LtiRegistrationState,
    new: &NewLtiToolRegistration,
) -> ModelResult<LtiToolRegistration> {
    let res = sqlx::query_as!(
        LtiToolRegistration,
        r#"
INSERT INTO lti_tool_registrations (
    id,
    client_id,
    name,
    state,
    login_url,
    target_link_uri,
    deep_linking_url,
    redirect_uris,
    jwks_url,
    public_key_pem,
    allowed_scopes,
    share_name,
    share_email,
    custom_parameters,
    operator_name,
    privacy_policy_url,
    allow_media_capture
  )
VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17)
RETURNING *
        "#,
        pkey_policy.into_uuid(),
        client_id,
        new.name,
        state as LtiRegistrationState,
        new.login_url,
        new.target_link_uri,
        new.deep_linking_url,
        &new.redirect_uris,
        new.jwks_url,
        new.public_key_pem,
        &new.allowed_scopes,
        new.share_name,
        new.share_email,
        serde_json::to_value(&new.custom_parameters)?,
        new.operator_name,
        new.privacy_policy_url,
        new.allow_media_capture
    )
    .fetch_one(conn)
    .await?;
    Ok(res)
}

/// Replaces every field but the client id and the state. `None` if the row is gone or its `updated_at`
/// is no longer `shown`.
pub async fn update(
    conn: &mut PgConnection,
    id: Uuid,
    shown: DateTime<Utc>,
    new: &NewLtiToolRegistration,
) -> ModelResult<Option<LtiToolRegistration>> {
    let res = sqlx::query_as!(
        LtiToolRegistration,
        r#"
UPDATE lti_tool_registrations
SET name = $3,
  login_url = $4,
  target_link_uri = $5,
  deep_linking_url = $6,
  redirect_uris = $7,
  jwks_url = $8,
  public_key_pem = $9,
  allowed_scopes = $10,
  share_name = $11,
  share_email = $12,
  allow_media_capture = $13,
  custom_parameters = $14,
  operator_name = $15,
  privacy_policy_url = $16
WHERE id = $1
  AND updated_at = $2
  AND deleted_at IS NULL
RETURNING *
        "#,
        id,
        shown,
        new.name,
        new.login_url,
        new.target_link_uri,
        new.deep_linking_url,
        &new.redirect_uris,
        new.jwks_url,
        new.public_key_pem,
        &new.allowed_scopes,
        new.share_name,
        new.share_email,
        new.allow_media_capture,
        serde_json::to_value(&new.custom_parameters)?,
        new.operator_name,
        new.privacy_policy_url
    )
    .fetch_optional(conn)
    .await?;
    Ok(res)
}

/// The registration in any state. An error if there is none.
pub async fn get_by_id(conn: &mut PgConnection, id: Uuid) -> ModelResult<LtiToolRegistration> {
    let res = sqlx::query_as!(
        LtiToolRegistration,
        r#"
SELECT *
FROM lti_tool_registrations
WHERE id = $1
  AND deleted_at IS NULL
        "#,
        id
    )
    .fetch_one(conn)
    .await?;
    Ok(res)
}

/// In any state: the caller must refuse a registration that is not active.
pub async fn get_by_client_id(
    conn: &mut PgConnection,
    client_id: &str,
) -> ModelResult<Option<LtiToolRegistration>> {
    let res = sqlx::query_as!(
        LtiToolRegistration,
        r#"
SELECT *
FROM lti_tool_registrations
WHERE client_id = $1
  AND deleted_at IS NULL
        "#,
        client_id
    )
    .fetch_optional(conn)
    .await?;
    Ok(res)
}

/// The registrations in any state, by name.
pub async fn get_all(conn: &mut PgConnection) -> ModelResult<Vec<LtiToolRegistration>> {
    let res = sqlx::query_as!(
        LtiToolRegistration,
        r#"
SELECT *
FROM lti_tool_registrations
WHERE deleted_at IS NULL
ORDER BY name, id
        "#
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

/// Activates or deactivates the tool. An error if there is no such registration.
pub async fn set_state(
    conn: &mut PgConnection,
    id: Uuid,
    state: LtiRegistrationState,
) -> ModelResult<LtiToolRegistration> {
    let res = sqlx::query_as!(
        LtiToolRegistration,
        r#"
UPDATE lti_tool_registrations
SET state = $2
WHERE id = $1
  AND deleted_at IS NULL
RETURNING *
        "#,
        id,
        state as LtiRegistrationState
    )
    .fetch_one(conn)
    .await?;
    Ok(res)
}

/// Activates the row only as it was at `shown`; `None` if it is gone or has changed.
pub async fn activate(
    conn: &mut PgConnection,
    id: Uuid,
    shown: DateTime<Utc>,
) -> ModelResult<Option<LtiToolRegistration>> {
    let res = sqlx::query_as!(
        LtiToolRegistration,
        r#"
UPDATE lti_tool_registrations
SET state = 'active'
WHERE id = $1
  AND updated_at = $2
  AND deleted_at IS NULL
RETURNING *
        "#,
        id,
        shown
    )
    .fetch_optional(conn)
    .await?;
    Ok(res)
}

/// Deletes the tool: it cannot be launched or send scores any more. Its placements stay. Does nothing if it
/// is already deleted.
pub async fn delete(conn: &mut PgConnection, id: Uuid) -> ModelResult<()> {
    sqlx::query!(
        r#"
UPDATE lti_tool_registrations
SET deleted_at = now()
WHERE id = $1
  AND deleted_at IS NULL
        "#,
        id
    )
    .execute(conn)
    .await?;
    Ok(())
}
