//! Requests made to platforms, for diagnostics. No bodies: they name users and their scores.

use utoipa::ToSchema;

use crate::prelude::*;

/// The service of a platform that a request was for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type, ToSchema)]
#[sqlx(type_name = "lti_platform_service", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum LtiPlatformService {
    Token,
    LineItems,
    Scores,
}

/// One request to a platform and how it was answered.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct LtiServiceCall {
    pub id: Uuid,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
    pub lti_platform_registration_id: Uuid,
    pub lti_score_id: Option<Uuid>,
    pub service: LtiPlatformService,
    pub http_method: String,
    pub url: String,
    /// `None` when no answer arrived.
    pub http_status: Option<i32>,
    pub duration_ms: i32,
    pub succeeded: bool,
    pub error_message: Option<String>,
    pub started_at: DateTime<Utc>,
}

/// No field may carry a score or personal data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NewLtiServiceCall<'a> {
    pub lti_platform_registration_id: Uuid,
    pub lti_score_id: Option<Uuid>,
    pub service: LtiPlatformService,
    pub http_method: &'a str,
    pub url: &'a str,
    pub http_status: Option<i32>,
    pub duration_ms: i32,
    pub succeeded: bool,
    pub error_message: Option<&'a str>,
    pub started_at: DateTime<Utc>,
}

/// Logs a request. The URL and the error must not hold secrets or personal data: admins read them.
pub async fn insert(
    conn: &mut PgConnection,
    new: NewLtiServiceCall<'_>,
) -> ModelResult<LtiServiceCall> {
    let res = sqlx::query_as!(
        LtiServiceCall,
        r#"
INSERT INTO lti_service_calls (
    lti_platform_registration_id,
    lti_score_id,
    service,
    http_method,
    url,
    http_status,
    duration_ms,
    succeeded,
    error_message,
    started_at
  )
VALUES (
    $1,
    -- Deleting the user's account during the request removes the score's row.
    (SELECT id FROM lti_scores WHERE id = $2),
    $3,
    $4,
    $5,
    $6,
    $7,
    $8,
    $9,
    $10
  )
RETURNING *
        "#,
        new.lti_platform_registration_id,
        new.lti_score_id,
        new.service as LtiPlatformService,
        new.http_method,
        new.url,
        new.http_status,
        new.duration_ms,
        new.succeeded,
        new.error_message,
        new.started_at
    )
    .fetch_one(conn)
    .await?;
    Ok(res)
}

/// When the `count`th latest request of the last minute was made, `None` if there were fewer.
pub async fn get_start_of_nth_latest_in_last_minute(
    conn: &mut PgConnection,
    registration_id: Uuid,
    count: u32,
) -> ModelResult<Option<DateTime<Utc>>> {
    let res = sqlx::query_scalar!(
        r#"
SELECT started_at
FROM lti_service_calls
WHERE lti_platform_registration_id = $1
  AND started_at > now() - interval '1 minute'
  AND deleted_at IS NULL
ORDER BY started_at DESC
OFFSET $2
LIMIT 1
        "#,
        registration_id,
        i64::from(count) - 1
    )
    .fetch_optional(conn)
    .await?;
    Ok(res)
}

/// Addresses of a platform's services, as launches have told them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ServiceUrls {
    pub line_items_url: Option<String>,
    /// The scopes offered to the link that gave `line_items_url`.
    pub line_items_scopes: Option<Vec<String>>,
    pub line_item_url: Option<String>,
    /// The scopes offered to the link that gave `line_item_url`.
    pub line_item_scopes: Option<Vec<String>>,
}

/// The latest known address of each service, which can come from different links.
pub async fn get_latest_service_urls(
    conn: &mut PgConnection,
    registration_id: Uuid,
) -> ModelResult<ServiceUrls> {
    let res = sqlx::query_as!(
        ServiceUrls,
        r#"
WITH links AS (
  SELECT rl.line_items_url,
    COALESCE(rl.line_item_url, rl.named_line_item_url) AS line_item_url,
    rl.ags_scopes,
    rl.updated_at
  FROM lti_platform_resource_links rl
    JOIN lti_platform_deployments pd ON pd.id = rl.lti_platform_deployment_id
    AND pd.deleted_at IS NULL
  WHERE pd.lti_platform_registration_id = $1
    AND rl.deleted_at IS NULL
)
SELECT container.line_items_url AS "line_items_url?",
  container.ags_scopes AS "line_items_scopes?",
  item.line_item_url AS "line_item_url?",
  item.ags_scopes AS "line_item_scopes?"
FROM (
    SELECT 1
  ) AS always
  LEFT JOIN (
    SELECT line_items_url,
      ags_scopes
    FROM links
    WHERE line_items_url IS NOT NULL
    ORDER BY updated_at DESC
    LIMIT 1
  ) AS container ON TRUE
  LEFT JOIN (
    SELECT line_item_url,
      ags_scopes
    FROM links
    WHERE line_item_url IS NOT NULL
    ORDER BY updated_at DESC
    LIMIT 1
  ) AS item ON TRUE
        "#,
        registration_id
    )
    .fetch_one(conn)
    .await?;
    Ok(res)
}

/// One request to a platform.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[schema(as = LtiServiceCallEntry)]
pub struct LtiServiceCallPageRow {
    pub id: Uuid,
    pub started_at: DateTime<Utc>,
    pub lti_platform_registration_id: Uuid,
    pub registration_name: String,
    pub lti_score_id: Option<Uuid>,
    /// Whose score the request was about.
    pub user_id: Option<Uuid>,
    pub service: LtiPlatformService,
    pub http_method: String,
    pub url: String,
    /// `None` when no answer arrived.
    pub http_status: Option<i32>,
    pub duration_ms: i32,
    pub succeeded: bool,
    pub error_message: Option<String>,
    /// Matches across all pages.
    #[serde(skip)]
    pub total_count: i64,
}

/// Newest first. Includes the calls to deleted platforms, with their names.
pub async fn get_page(
    conn: &mut PgConnection,
    registration_id: Option<Uuid>,
    only_failed: bool,
    limit: i64,
    offset: i64,
) -> ModelResult<Vec<LtiServiceCallPageRow>> {
    let res = sqlx::query_as!(
        LtiServiceCallPageRow,
        r#"
SELECT c.id AS "id!",
  c.started_at AS "started_at!",
  c.lti_platform_registration_id AS "lti_platform_registration_id!",
  p.name AS "registration_name!",
  c.lti_score_id AS "lti_score_id?",
  d.user_id AS "user_id?",
  c.service AS "service!",
  c.http_method AS "http_method!",
  c.url AS "url!",
  c.http_status AS "http_status?",
  c.duration_ms AS "duration_ms!",
  c.succeeded AS "succeeded!",
  c.error_message AS "error_message?",
  COUNT(*) OVER () AS "total_count!"
FROM lti_service_calls c
  JOIN lti_platform_registrations p ON p.id = c.lti_platform_registration_id
  LEFT JOIN lti_scores d ON d.id = c.lti_score_id
WHERE c.deleted_at IS NULL
  AND ($1::uuid IS NULL OR c.lti_platform_registration_id = $1)
  AND NOT (c.succeeded AND $2)
ORDER BY c.started_at DESC,
  c.id
LIMIT $3 OFFSET $4
        "#,
        registration_id,
        only_failed,
        limit,
        offset
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

/// Removes at most `limit` calls started before `cutoff`, soft deleted ones included.
pub async fn delete_older_than(
    conn: &mut PgConnection,
    cutoff: DateTime<Utc>,
    limit: i64,
) -> ModelResult<u64> {
    let res = sqlx::query!(
        r#"
DELETE FROM lti_service_calls
WHERE id IN (
    SELECT id
    FROM lti_service_calls
    WHERE started_at < $1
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

#[cfg(test)]
mod diagnostics_tests {
    use super::*;
    use crate::lti::lti_score_changes::{self, ScoreChangeKind};
    use crate::lti::{lti_platform_link_users, target::LtiTarget};
    use crate::test_helper::*;

    fn call(registration_id: Uuid) -> NewLtiServiceCall<'static> {
        NewLtiServiceCall {
            lti_platform_registration_id: registration_id,
            lti_score_id: None,
            service: LtiPlatformService::Token,
            http_method: "POST",
            url: "https://platform.example.com/token",
            http_status: Some(200),
            duration_ms: 5,
            succeeded: true,
            error_message: None,
            started_at: Utc::now(),
        }
    }

    #[tokio::test]
    async fn a_page_holds_the_requests_to_the_platform_and_the_total_counts_every_match() {
        insert_data!(:tx, :user);
        let conn = tx.as_mut();
        let registration = insert_lti_platform_registration(conn).await.id;
        let other_registration = insert_lti_platform_registration(conn).await.id;
        let exam = LtiTarget::Exam(Uuid::new_v4());
        let link = insert_lti_platform_resource_link(conn, registration, exam).await;
        lti_platform_link_users::record(conn, link.id, user, exam, true)
            .await
            .unwrap();
        lti_score_changes::link_changed(conn, link.id, Some(user), ScoreChangeKind::Changed)
            .await
            .unwrap();
        let failure = NewLtiServiceCall {
            lti_score_id: Some(merged_lti_score(conn, registration).await),
            succeeded: false,
            started_at: Utc::now() - chrono::Duration::days(3),
            ..call(registration)
        };
        let ok = insert(conn, call(registration)).await.unwrap().id;
        let failed = insert(conn, failure).await.unwrap().id;
        insert(conn, call(other_registration)).await.unwrap();

        let all = get_page(conn, Some(registration), false, 1, 0)
            .await
            .unwrap();
        assert_eq!((all.len(), all[0].id, all[0].total_count), (1, ok, 2));
        let failures = get_page(conn, Some(registration), true, 100, 0)
            .await
            .unwrap();
        assert_eq!((failures.len(), failures[0].id), (1, failed));
        assert_eq!(failures[0].user_id, Some(user));
    }
}
