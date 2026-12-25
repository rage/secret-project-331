//! Platforms, and links on them, that get no scores for a while because they keep failing or have asked to
//! wait. A `None` link means the whole platform.

use utoipa::ToSchema;

use crate::prelude::*;

/// Until when the platform may get no requests. `None` if it may get them now.
pub async fn get_platform_pause(
    conn: &mut PgConnection,
    registration_id: Uuid,
) -> ModelResult<Option<DateTime<Utc>>> {
    let res = sqlx::query_scalar!(
        r#"
SELECT paused_until AS "paused_until!"
FROM lti_delivery_pauses
WHERE lti_platform_registration_id = $1
  AND lti_platform_resource_link_id IS NULL
  AND paused_until > now()
        "#,
        registration_id
    )
    .fetch_optional(conn)
    .await?;
    Ok(res)
}

/// Scores are not sent to a platform that keeps failing, except one now and then.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[schema(as = LtiSendingPause)]
pub struct PlatformPause {
    #[serde(skip)]
    pub registration_id: Uuid,
    /// When requests are tried again.
    pub paused_until: DateTime<Utc>,
    pub failing_since: Option<DateTime<Utc>>,
    pub consecutive_failures: i32,
}

/// Every platform that may get no requests now.
pub async fn get_paused_platforms(conn: &mut PgConnection) -> ModelResult<Vec<PlatformPause>> {
    let res = sqlx::query_as!(
        PlatformPause,
        r#"
SELECT lti_platform_registration_id AS registration_id,
  paused_until AS "paused_until!",
  failing_since,
  failure_count AS consecutive_failures
FROM lti_delivery_pauses
WHERE lti_platform_resource_link_id IS NULL
  AND paused_until > now()
        "#
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

/// Returns the number of failures in a row.
pub async fn add_failure(
    conn: &mut PgConnection,
    registration_id: Uuid,
    resource_link_id: Option<Uuid>,
) -> ModelResult<i32> {
    let res = sqlx::query_scalar!(
        "
INSERT INTO lti_delivery_pauses AS p (
    lti_platform_registration_id,
    lti_platform_resource_link_id,
    failure_count,
    failing_since
  )
VALUES ($1, $2, 1, now())
ON CONFLICT (lti_platform_registration_id, lti_platform_resource_link_id) DO UPDATE
SET failure_count = p.failure_count + 1,
  failing_since = COALESCE(p.failing_since, now())
RETURNING failure_count
        ",
        registration_id,
        resource_link_id
    )
    .fetch_one(conn)
    .await?;
    Ok(res)
}

/// Does not shorten a longer pause.
pub async fn pause(
    conn: &mut PgConnection,
    registration_id: Uuid,
    resource_link_id: Option<Uuid>,
    until: DateTime<Utc>,
) -> ModelResult<()> {
    sqlx::query!(
        "
INSERT INTO lti_delivery_pauses AS p (
    lti_platform_registration_id,
    lti_platform_resource_link_id,
    paused_until
  )
VALUES ($1, $2, $3)
ON CONFLICT (lti_platform_registration_id, lti_platform_resource_link_id) DO UPDATE
SET paused_until = GREATEST(p.paused_until, EXCLUDED.paused_until)
        ",
        registration_id,
        resource_link_id,
        until
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// The platform works, and so does the link if one is given.
pub async fn end(
    conn: &mut PgConnection,
    registration_id: Uuid,
    resource_link_id: Option<Uuid>,
) -> ModelResult<()> {
    sqlx::query!(
        "
DELETE FROM lti_delivery_pauses
WHERE lti_platform_registration_id = $1
  AND (
    lti_platform_resource_link_id IS NULL
    OR lti_platform_resource_link_id = $2
  )
        ",
        registration_id,
        resource_link_id
    )
    .execute(conn)
    .await?;
    Ok(())
}
