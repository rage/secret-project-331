//! Deployment ids under a platform registration.

use utoipa::ToSchema;

use crate::prelude::*;

/// One place in the platform where this app has been installed. Launches from others are refused.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct LtiPlatformDeployment {
    pub id: Uuid,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
    pub lti_platform_registration_id: Uuid,
    /// The platform's own id, not this row's.
    pub deployment_id: String,
    pub name: Option<String>,
}

/// The unique index that allows a platform's deployment id once under its registration.
pub const DEPLOYMENT_CONSTRAINT: &str = "lti_platform_deployments_registration_deployment";

/// Lets launches from the deployment in. A `DatabaseConstraint` error naming [`DEPLOYMENT_CONSTRAINT`]
/// means that the registration already has it.
pub async fn insert(
    conn: &mut PgConnection,
    pkey_policy: PKeyPolicy<Uuid>,
    registration_id: Uuid,
    deployment_id: &str,
    name: Option<&str>,
) -> ModelResult<LtiPlatformDeployment> {
    let res = sqlx::query_as!(
        LtiPlatformDeployment,
        r#"
INSERT INTO lti_platform_deployments (
    id,
    lti_platform_registration_id,
    deployment_id,
    name
  )
VALUES ($1, $2, $3, $4)
RETURNING *
        "#,
        pkey_policy.into_uuid(),
        registration_id,
        deployment_id,
        name
    )
    .fetch_one(conn)
    .await?;
    Ok(res)
}

/// The live row. An error if there is none. `id` is ours, not the platform's.
pub async fn get_by_id(conn: &mut PgConnection, id: Uuid) -> ModelResult<LtiPlatformDeployment> {
    let res = sqlx::query_as!(
        LtiPlatformDeployment,
        r#"
SELECT *
FROM lti_platform_deployments
WHERE id = $1
  AND deleted_at IS NULL
        "#,
        id
    )
    .fetch_one(conn)
    .await?;
    Ok(res)
}

/// `deployment_id` is the platform's own id from the launch claim.
pub async fn get_by_registration_and_deployment_id(
    conn: &mut PgConnection,
    registration_id: Uuid,
    deployment_id: &str,
) -> ModelResult<Option<LtiPlatformDeployment>> {
    let res = sqlx::query_as!(
        LtiPlatformDeployment,
        r#"
SELECT *
FROM lti_platform_deployments
WHERE lti_platform_registration_id = $1
  AND deployment_id = $2
  AND deleted_at IS NULL
        "#,
        registration_id,
        deployment_id
    )
    .fetch_optional(conn)
    .await?;
    Ok(res)
}

/// The deployments that a launch from the platform may name, oldest first.
pub async fn get_by_registration(
    conn: &mut PgConnection,
    registration_id: Uuid,
) -> ModelResult<Vec<LtiPlatformDeployment>> {
    let res = sqlx::query_as!(
        LtiPlatformDeployment,
        r#"
SELECT *
FROM lti_platform_deployments
WHERE lti_platform_registration_id = $1
  AND deleted_at IS NULL
ORDER BY created_at
        "#,
        registration_id
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

/// Deletes the deployment: launches from it are refused from now on. Does nothing if it is already deleted.
pub async fn delete(conn: &mut PgConnection, id: Uuid) -> ModelResult<()> {
    sqlx::query!(
        r#"
UPDATE lti_platform_deployments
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
