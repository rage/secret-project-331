//! Every launch attempt in either role, refused ones included. Callers go through the lti crate's
//! `audit::LaunchLog`, which takes typed codes and targets.

use std::collections::HashMap;

use utoipa::ToSchema;

use super::LtiRole;
use crate::prelude::*;

/// Whether a launch was accepted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type, ToSchema)]
#[sqlx(type_name = "lti_launch_outcome", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum LtiLaunchOutcome {
    Succeeded,
    Rejected,
}

/// One launch attempt. What was not known when it was refused is `None`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct LtiLaunch {
    pub id: Uuid,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
    pub role: LtiRole,
    pub lti_platform_registration_id: Option<Uuid>,
    pub lti_platform_deployment_id: Option<Uuid>,
    pub lti_tool_registration_id: Option<Uuid>,
    pub message_type: Option<String>,
    pub target: Option<String>,
    pub outcome: LtiLaunchOutcome,
    pub error_code: Option<String>,
    pub error_detail: Option<String>,
    pub user_id: Option<Uuid>,
    pub claims: Option<serde_json::Value>,
}

/// No field may carry a name or an email.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NewLtiLaunch<'a> {
    pub role: LtiRole,
    /// A platform or a tool registration, depending on the role.
    pub registration_id: Option<Uuid>,
    /// The platform's. In the platform role we send the registration's own id.
    pub deployment_id: Option<Uuid>,
    pub message_type: Option<&'a str>,
    pub target: Option<&'a str>,
    pub outcome: LtiLaunchOutcome,
    /// Text rather than a database enum, so a new code needs no migration.
    pub error_code: Option<&'a str>,
    pub error_detail: Option<&'a str>,
    pub user_id: Option<Uuid>,
    /// Only what the lti crate's `redacted_claims` returns.
    pub claims: Option<&'a serde_json::Value>,
}

/// Inserts the attempt and returns its id.
pub async fn record(conn: &mut PgConnection, launch: NewLtiLaunch<'_>) -> ModelResult<Uuid> {
    let (platform_registration_id, tool_registration_id) = match launch.role {
        LtiRole::Tool => (launch.registration_id, None),
        LtiRole::Platform => (None, launch.registration_id),
    };
    let id = sqlx::query_scalar!(
        r#"
INSERT INTO lti_launches (
    role,
    lti_platform_registration_id,
    lti_platform_deployment_id,
    lti_tool_registration_id,
    message_type,
    target,
    outcome,
    error_code,
    error_detail,
    user_id,
    claims
  )
VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
RETURNING id
        "#,
        launch.role as LtiRole,
        platform_registration_id,
        launch.deployment_id,
        tool_registration_id,
        launch.message_type,
        launch.target,
        launch.outcome as LtiLaunchOutcome,
        launch.error_code,
        launch.error_detail,
        launch.user_id,
        launch.claims
    )
    .fetch_one(conn)
    .await?;
    Ok(id)
}

/// Sets whose launch it was, once the account is known. `false`, with nothing changed, if the row is
/// already another user's or does not exist.
pub async fn set_user(conn: &mut PgConnection, id: Uuid, user_id: Uuid) -> ModelResult<bool> {
    let updated = sqlx::query_scalar!(
        r#"
UPDATE lti_launches
SET user_id = $2
WHERE id = $1
  AND (
    user_id IS NULL
    OR user_id = $2
  )
  AND deleted_at IS NULL
RETURNING id
        "#,
        id,
        user_id
    )
    .fetch_optional(conn)
    .await?;
    Ok(updated.is_some())
}

/// The launch with this id, which is the reference id on error pages. An error if there is none.
pub async fn get_by_id(conn: &mut PgConnection, id: Uuid) -> ModelResult<LtiLaunch> {
    let res = sqlx::query_as!(
        LtiLaunch,
        r#"
SELECT *
FROM lti_launches
WHERE id = $1
  AND deleted_at IS NULL
        "#,
        id
    )
    .fetch_one(conn)
    .await?;
    Ok(res)
}

/// Removes at most `limit` launches made before `cutoff`, soft deleted ones included.
pub async fn delete_older_than(
    conn: &mut PgConnection,
    cutoff: DateTime<Utc>,
    limit: i64,
) -> ModelResult<u64> {
    let res = sqlx::query!(
        r#"
DELETE FROM lti_launches
WHERE id IN (
    SELECT id
    FROM lti_launches
    WHERE created_at < $1
    LIMIT $2 FOR UPDATE SKIP LOCKED
  )
        "#,
        cutoff,
        limit
    )
    .execute(conn)
    .await?;
    Ok(res.rows_affected())
}

/// Changes when the launch was made.
///
/// Only for test setup: the log tells when launches really happened.
pub async fn set_created_at_for_testing(
    conn: &mut PgConnection,
    id: Uuid,
    created_at: DateTime<Utc>,
) -> ModelResult<()> {
    sqlx::query!(
        "UPDATE lti_launches SET created_at = $2 WHERE id = $1",
        id,
        created_at
    )
    .execute(conn)
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_helper::*;

    pub(super) fn rejected(registration_id: Option<Uuid>) -> NewLtiLaunch<'static> {
        NewLtiLaunch {
            role: LtiRole::Tool,
            registration_id,
            deployment_id: None,
            message_type: None,
            target: None,
            outcome: LtiLaunchOutcome::Rejected,
            error_code: Some("unknown_deployment"),
            error_detail: None,
            user_id: None,
            claims: None,
        }
    }

    #[tokio::test]
    async fn the_role_decides_which_registration_is_stored() {
        insert_data!(:tx, :user);
        let platform = insert_lti_platform_registration(tx.as_mut()).await.id;
        let tool = insert_lti_tool_registration(tx.as_mut()).await.id;
        let rejected = NewLtiLaunch {
            error_detail: Some("deployment 5"),
            ..rejected(Some(platform))
        };
        let id = record(tx.as_mut(), rejected).await.unwrap();
        let row = get_by_id(tx.as_mut(), id).await.unwrap();
        assert_eq!(row.lti_platform_registration_id, Some(platform));
        assert_eq!(row.lti_tool_registration_id, None);
        assert_eq!(row.error_code.as_deref(), Some("unknown_deployment"));
        assert_eq!(row.claims, None);

        let claims = serde_json::json!({ "sub": "42" });
        let succeeded = NewLtiLaunch {
            role: LtiRole::Platform,
            registration_id: Some(tool),
            outcome: LtiLaunchOutcome::Succeeded,
            error_code: None,
            error_detail: None,
            user_id: Some(user),
            claims: Some(&claims),
            ..rejected
        };
        let id = record(tx.as_mut(), succeeded).await.unwrap();
        let row = get_by_id(tx.as_mut(), id).await.unwrap();
        assert_eq!(row.lti_platform_registration_id, None);
        assert_eq!(row.lti_tool_registration_id, Some(tool));
        assert_eq!(row.user_id, Some(user));
        assert_eq!(row.claims, Some(claims));
    }

    #[tokio::test]
    async fn an_attempt_without_a_known_registration_is_stored() {
        insert_data!(:tx);
        let launch = NewLtiLaunch {
            error_code: Some("unknown_registration"),
            ..rejected(None)
        };
        record(tx.as_mut(), launch).await.unwrap();
    }

    #[tokio::test]
    async fn the_user_of_a_launch_is_set_once() {
        insert_data!(:tx, user: first);
        insert_data!(tx: tx; user: second);
        let registration = insert_lti_platform_registration(tx.as_mut()).await.id;
        let launch = NewLtiLaunch {
            outcome: LtiLaunchOutcome::Succeeded,
            error_code: None,
            ..rejected(Some(registration))
        };
        let id = record(tx.as_mut(), launch).await.unwrap();
        let other_id = record(tx.as_mut(), launch).await.unwrap();

        for (user, expected) in [(first, true), (first, true), (second, false)] {
            assert_eq!(set_user(tx.as_mut(), id, user).await.unwrap(), expected);
            let row = get_by_id(tx.as_mut(), id).await.unwrap();
            assert_eq!(row.user_id, Some(first));
        }
        let other = get_by_id(tx.as_mut(), other_id).await.unwrap();
        assert_eq!(other.user_id, None);
        let unknown = set_user(tx.as_mut(), Uuid::new_v4(), first).await.unwrap();
        assert!(!unknown);
    }
}

#[derive(Debug, Clone, Default)]
pub struct LtiLaunchFilters {
    /// The launch log id, which is the reference id on the error page.
    pub id: Option<Uuid>,
    /// A platform or a tool registration.
    pub registration_id: Option<Uuid>,
    pub outcome: Option<LtiLaunchOutcome>,
    pub user_id: Option<Uuid>,
    pub created_before: Option<DateTime<Utc>>,
}

/// One launch attempt.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[schema(as = LtiLaunchEntry)]
pub struct LtiLaunchPageRow {
    /// The reference id on the learner's error page.
    pub id: Uuid,
    pub created_at: DateTime<Utc>,
    pub role: LtiRole,
    pub registration_id: Option<Uuid>,
    pub registration_name: Option<String>,
    pub deployment_id: Option<Uuid>,
    pub message_type: Option<String>,
    pub target: Option<String>,
    pub outcome: LtiLaunchOutcome,
    /// An `LtiErrorCode`, as text because the log outlives the enum's versions.
    pub error_code: Option<String>,
    pub error_detail: Option<String>,
    pub user_id: Option<Uuid>,
    /// The launch message's claims without personal fields. Absent when the message was refused.
    pub claims: Option<serde_json::Value>,
    /// Matches across all pages.
    #[serde(skip)]
    pub total_count: i64,
}

/// Newest first. Includes the launches of deleted platforms and tools, with their names.
pub async fn get_page(
    conn: &mut PgConnection,
    filters: &LtiLaunchFilters,
    limit: i64,
    offset: i64,
) -> ModelResult<Vec<LtiLaunchPageRow>> {
    let res = sqlx::query_as!(
        LtiLaunchPageRow,
        r#"
SELECT l.id AS "id!",
  l.created_at AS "created_at!",
  l.role AS "role!",
  COALESCE(l.lti_platform_registration_id, l.lti_tool_registration_id) AS "registration_id?",
  COALESCE(p.name, t.name) AS "registration_name?",
  l.lti_platform_deployment_id AS deployment_id,
  l.message_type AS "message_type?",
  l.target AS "target?",
  l.outcome AS "outcome!",
  l.error_code AS "error_code?",
  l.error_detail AS "error_detail?",
  l.user_id AS "user_id?",
  l.claims AS "claims?",
  COUNT(*) OVER () AS "total_count!"
FROM lti_launches l
  LEFT JOIN lti_platform_registrations p ON p.id = l.lti_platform_registration_id
  LEFT JOIN lti_tool_registrations t ON t.id = l.lti_tool_registration_id
WHERE l.deleted_at IS NULL
  AND ($1::uuid IS NULL OR l.id = $1)
  AND (
    $2::uuid IS NULL
    OR l.lti_platform_registration_id = $2
    OR l.lti_tool_registration_id = $2
  )
  AND ($3::lti_launch_outcome IS NULL OR l.outcome = $3)
  AND ($4::uuid IS NULL OR l.user_id = $4)
  AND ($5::timestamptz IS NULL OR l.created_at <= $5)
ORDER BY l.created_at DESC,
  l.id
LIMIT $6 OFFSET $7
        "#,
        filters.id,
        filters.registration_id,
        filters.outcome as Option<LtiLaunchOutcome>,
        filters.user_id,
        filters.created_before,
        limit,
        offset
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

/// How the launches of a registration have gone.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct LtiRecentLaunches {
    pub last_succeeded_at: Option<DateTime<Utc>>,
    pub refused_last_day: i64,
}

/// By registration: those of platforms for `LtiRole::Tool`, else those of tools. A success without a
/// message type is a change made here, such as an unlink, and does not count.
pub async fn get_recent_by_registration(
    conn: &mut PgConnection,
    role: LtiRole,
) -> ModelResult<HashMap<Uuid, LtiRecentLaunches>> {
    let rows = sqlx::query!(
        r#"
SELECT COALESCE(lti_platform_registration_id, lti_tool_registration_id) AS "registration_id!",
  MAX(created_at) FILTER (
    WHERE outcome = 'succeeded'
      AND message_type IS NOT NULL
  ) AS last_succeeded_at,
  COUNT(*) FILTER (
    WHERE outcome = 'rejected'
      AND created_at > now() - INTERVAL '1 day'
  ) AS "refused_last_day!"
FROM lti_launches
WHERE role = $1
  AND num_nonnulls(lti_platform_registration_id, lti_tool_registration_id) > 0
  AND deleted_at IS NULL
GROUP BY 1
        "#,
        role as LtiRole
    )
    .fetch_all(conn)
    .await?;
    let by_registration = rows.into_iter().map(|row| {
        let launches = LtiRecentLaunches {
            last_succeeded_at: row.last_succeeded_at,
            refused_last_day: row.refused_last_day,
        };
        (row.registration_id, launches)
    });
    Ok(by_registration.collect())
}

#[cfg(test)]
mod diagnostics_tests {
    use super::tests::rejected;
    use super::*;
    use crate::test_helper::*;

    #[tokio::test]
    async fn filters_apply_together_and_the_total_counts_every_match() {
        insert_data!(:tx, :user);
        let conn = tx.as_mut();
        let platform = insert_lti_platform_registration(conn).await.id;
        let other_platform = insert_lti_platform_registration(conn).await.id;
        let wanted = NewLtiLaunch {
            user_id: Some(user),
            ..rejected(Some(platform))
        };
        let id = record(conn, wanted).await.unwrap();
        for launch in [
            wanted,
            rejected(Some(platform)),
            NewLtiLaunch {
                registration_id: Some(other_platform),
                ..wanted
            },
            NewLtiLaunch {
                outcome: LtiLaunchOutcome::Succeeded,
                error_code: None,
                ..wanted
            },
        ] {
            record(conn, launch).await.unwrap();
        }

        let mut filters = LtiLaunchFilters {
            id: None,
            registration_id: Some(platform),
            outcome: Some(LtiLaunchOutcome::Rejected),
            user_id: Some(user),
            created_before: Some(Utc::now()),
        };
        let page = get_page(conn, &filters, 1, 1).await.unwrap();
        assert_eq!((page.len(), page[0].total_count), (1, 2));
        assert_eq!(page[0].registration_name.as_deref(), Some("Test platform"));
        filters.id = Some(id);
        let page = get_page(conn, &filters, 100, 0).await.unwrap();
        assert_eq!((page.len(), page[0].id), (1, id));
        filters.created_before = Some(Utc::now() - chrono::Duration::days(1));
        assert!(get_page(conn, &filters, 100, 0).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn recent_launches_leave_out_old_refusals_and_changes_made_here() {
        insert_data!(:tx);
        let conn = tx.as_mut();
        let platform = insert_lti_platform_registration(conn).await.id;
        let change = NewLtiLaunch {
            outcome: LtiLaunchOutcome::Succeeded,
            error_code: None,
            error_detail: Some("exam published"),
            ..rejected(Some(platform))
        };
        record(conn, change).await.unwrap();
        record(conn, rejected(Some(platform))).await.unwrap();
        let old = record(conn, rejected(Some(platform))).await.unwrap();
        set_created_at_for_testing(conn, old, Utc::now() - chrono::Duration::days(3))
            .await
            .unwrap();
        let recent = async |conn: &mut PgConnection, role| {
            let all = get_recent_by_registration(conn, role).await.unwrap();
            all.get(&platform).copied()
        };
        let refused = LtiRecentLaunches {
            last_succeeded_at: None,
            refused_last_day: 1,
        };
        assert_eq!(recent(conn, LtiRole::Tool).await, Some(refused));
        assert_eq!(recent(conn, LtiRole::Platform).await, None);

        let launch = NewLtiLaunch {
            message_type: Some("LtiResourceLinkRequest"),
            ..change
        };
        record(conn, launch).await.unwrap();
        let recent = recent(conn, LtiRole::Tool).await.unwrap();
        assert!(recent.last_succeeded_at.is_some());
    }
}
