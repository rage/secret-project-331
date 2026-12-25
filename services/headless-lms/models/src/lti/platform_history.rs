//! The times in all tables about one platform.

use chrono::Duration;

use crate::prelude::*;

/// Moves everything that has happened with the platform, and what is due, back by `time`, as if that
/// much time had passed. `updated_at` is always the time of the last write. A new column with a time
/// has to be added here.
///
/// Only for tests: it rewrites the logs.
pub async fn move_back_for_testing(
    conn: &mut PgConnection,
    registration_id: Uuid,
    time: Duration,
) -> ModelResult<()> {
    sqlx::query!(
        "
UPDATE lti_platform_deployments
SET created_at = created_at - $2::interval,
  deleted_at = deleted_at - $2::interval
WHERE lti_platform_registration_id = $1
        ",
        registration_id,
        time as Duration
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!(
        "
UPDATE lti_user_links
SET last_used_at = last_used_at - $2::interval,
  created_at = created_at - $2::interval,
  deleted_at = deleted_at - $2::interval
WHERE lti_platform_registration_id = $1
        ",
        registration_id,
        time as Duration
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!(
        "
UPDATE lti_exam_publications
SET created_at = created_at - $2::interval,
  deleted_at = deleted_at - $2::interval
WHERE lti_platform_registration_id = $1
        ",
        registration_id,
        time as Duration
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!(
        "
UPDATE lti_course_publications
SET created_at = created_at - $2::interval,
  deleted_at = deleted_at - $2::interval
WHERE lti_platform_registration_id = $1
        ",
        registration_id,
        time as Duration
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!(
        "
UPDATE lti_delivery_pauses
SET failing_since = failing_since - $2::interval,
  paused_until = paused_until - $2::interval,
  created_at = created_at - $2::interval
WHERE lti_platform_registration_id = $1
        ",
        registration_id,
        time as Duration
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!(
        "
UPDATE lti_service_calls
SET started_at = started_at - $2::interval,
  created_at = created_at - $2::interval,
  deleted_at = deleted_at - $2::interval
WHERE lti_platform_registration_id = $1
        ",
        registration_id,
        time as Duration
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!(
        "
UPDATE lti_launches
SET created_at = created_at - $2::interval,
  deleted_at = deleted_at - $2::interval
WHERE lti_platform_registration_id = $1
        ",
        registration_id,
        time as Duration
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!(
        "
UPDATE lti_platform_resource_links
SET line_item_checked_at = line_item_checked_at - $2::interval,
  scores_stopped_at = scores_stopped_at - $2::interval,
  created_at = created_at - $2::interval,
  deleted_at = deleted_at - $2::interval
WHERE id IN (
    SELECT rl.id
    FROM lti_platform_resource_links rl
      JOIN lti_platform_deployments pd ON pd.id = rl.lti_platform_deployment_id
    WHERE pd.lti_platform_registration_id = $1
  )
        ",
        registration_id,
        time as Duration
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!(
        "
UPDATE lti_platform_link_users
SET last_launched_at = last_launched_at - $2::interval,
  created_at = created_at - $2::interval,
  deleted_at = deleted_at - $2::interval
WHERE lti_platform_resource_link_id IN (
    SELECT rl.id
    FROM lti_platform_resource_links rl
      JOIN lti_platform_deployments pd ON pd.id = rl.lti_platform_deployment_id
    WHERE pd.lti_platform_registration_id = $1
  )
        ",
        registration_id,
        time as Duration
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!(
        "
UPDATE lti_scores
SET due_at = due_at - $2::interval,
  sent_at = sent_at - $2::interval,
  failing_since = failing_since - $2::interval,
  created_at = created_at - $2::interval
WHERE lti_platform_resource_link_id IN (
    SELECT rl.id
    FROM lti_platform_resource_links rl
      JOIN lti_platform_deployments pd ON pd.id = rl.lti_platform_deployment_id
    WHERE pd.lti_platform_registration_id = $1
  )
        ",
        registration_id,
        time as Duration
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!(
        "
UPDATE lti_score_changes
SET created_at = created_at - $2::interval
WHERE lti_platform_resource_link_id IN (
    SELECT rl.id
    FROM lti_platform_resource_links rl
      JOIN lti_platform_deployments pd ON pd.id = rl.lti_platform_deployment_id
    WHERE pd.lti_platform_registration_id = $1
  )
        ",
        registration_id,
        time as Duration
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}
