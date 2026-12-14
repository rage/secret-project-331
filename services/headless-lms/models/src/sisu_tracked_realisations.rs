//! The Sisu realisations our students use on each course code, learned from the enrolment lists
//! and from resolved registrations. Aggregates only: nothing here identifies a student.

use utoipa::ToSchema;

use crate::course_modules::course_code_match_key;
use crate::library::credit_registration::backoff::PARTIAL_REGISTRATION_ADMIN_AFTER;
use crate::prelude::*;

/// One realisation's people in one enrolment list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedRealisation {
    pub realisation_id: String,
    pub enrolment_count: i32,
}

/// Records what one code's enrolment list showed. Realisations of the code the list no longer
/// shows keep their row with a count of zero. A realisation seen for the first time makes the code
/// due for a Sisu catalog check.
pub async fn record_listing(
    conn: &mut PgConnection,
    course_code: &str,
    listed: &[ListedRealisation],
) -> ModelResult<()> {
    let course_code = course_code_match_key(course_code);
    let ids: Vec<String> = listed.iter().map(|r| r.realisation_id.clone()).collect();
    let counts: Vec<i32> = listed.iter().map(|r| r.enrolment_count).collect();
    let mut tx = conn.begin().await?;
    sqlx::query!(
        r#"
UPDATE sisu_tracked_realisations
SET last_listed_enrolment_count = 0,
  last_listed_at = now()
WHERE course_code = $1
  AND NOT realisation_id = ANY($2)
  AND deleted_at IS NULL
        "#,
        course_code,
        &ids,
    )
    .execute(&mut *tx)
    .await?;
    let new_count = sqlx::query_scalar!(
        r#"
WITH upserted AS (
  INSERT INTO sisu_tracked_realisations (
      course_code,
      realisation_id,
      last_listed_enrolment_count,
      last_listed_at
    )
  SELECT $1,
    input.realisation_id,
    input.enrolment_count,
    now()
  FROM UNNEST($2::text [], $3::int []) AS input(realisation_id, enrolment_count) ON CONFLICT (course_code, realisation_id, deleted_at) DO
  UPDATE
  SET last_seen_at = now(),
    last_listed_enrolment_count = EXCLUDED.last_listed_enrolment_count,
    last_listed_at = EXCLUDED.last_listed_at
  RETURNING (xmax = 0) AS inserted
)
SELECT COUNT(*) FILTER (WHERE inserted) AS "count!"
FROM upserted
        "#,
        course_code,
        &ids,
        &counts,
    )
    .fetch_one(&mut *tx)
    .await?;
    if new_count > 0 {
        request_check(&mut tx, &course_code).await?;
    }
    tx.commit().await?;
    Ok(())
}

/// Records that a registration resolved onto `realisation_id`.
pub async fn record_registration_seen(
    conn: &mut PgConnection,
    course_code: &str,
    realisation_id: &str,
) -> ModelResult<()> {
    let course_code = course_code_match_key(course_code);
    if realisation_id.trim().is_empty() {
        return Ok(());
    }
    let inserted = sqlx::query_scalar!(
        r#"
INSERT INTO sisu_tracked_realisations (course_code, realisation_id)
VALUES ($1, $2) ON CONFLICT (course_code, realisation_id, deleted_at) DO
UPDATE
SET last_seen_at = now()
RETURNING (xmax = 0) AS "inserted!"
        "#,
        course_code,
        realisation_id,
    )
    .fetch_one(&mut *conn)
    .await?;
    if inserted {
        request_check(conn, &course_code).await?;
    }
    Ok(())
}

async fn request_check(conn: &mut PgConnection, course_code: &str) -> ModelResult<()> {
    sqlx::query!(
        r#"
INSERT INTO sisu_catalog_codes (course_code, check_requested_at)
VALUES ($1, now()) ON CONFLICT (course_code, deleted_at) DO
UPDATE
SET check_requested_at = now()
        "#,
        course_code,
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// A tracked realisation with how our registrations on it have gone.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct TrackedRealisation {
    pub course_code: String,
    pub realisation_id: String,
    pub first_seen_at: DateTime<Utc>,
    pub last_seen_at: DateTime<Utc>,
    pub last_listed_enrolment_count: Option<i32>,
    pub last_listed_at: Option<DateTime<Utc>>,
    pub degree_row_count: i64,
    pub open_university_row_count: i64,
    /// Rows with a full course unit attainment.
    pub registered_row_count: i64,
    /// Rows with only the assessment item attainment for longer than the admin threshold.
    pub partial_overdue_row_count: i64,
    /// Rows Sisu or Suotar refused for good, or that landed wrong.
    pub refused_row_count: i64,
}

/// Every tracked realisation of the codes, newest first within a code.
pub async fn get_for_codes(
    conn: &mut PgConnection,
    course_codes: &[String],
) -> ModelResult<Vec<TrackedRealisation>> {
    let keys: Vec<String> = course_codes
        .iter()
        .map(|code| course_code_match_key(code))
        .collect();
    let partial_after_secs = PARTIAL_REGISTRATION_ADMIN_AFTER.num_seconds() as f64;
    let res = sqlx::query_as!(
        TrackedRealisation,
        r#"
SELECT t.course_code,
  t.realisation_id,
  t.first_seen_at,
  t.last_seen_at,
  t.last_listed_enrolment_count,
  t.last_listed_at,
  COUNT(cr.id) FILTER (WHERE cr.selected_enrolment_kind = 'degree') AS "degree_row_count!",
  COUNT(cr.id) FILTER (WHERE cr.selected_enrolment_kind IS DISTINCT FROM 'degree') AS "open_university_row_count!",
  COUNT(cr.id) FILTER (
    WHERE cr.state IN ('registered', 'duplicate', 'not_improved')
  ) AS "registered_row_count!",
  COUNT(cr.id) FILTER (
    WHERE cr.state = 'partially_registered'
      AND cr.partially_registered_at < now() - make_interval(secs => $2)
  ) AS "partial_overdue_row_count!",
  COUNT(cr.id) FILTER (
    WHERE cr.state IN ('failed_permanent', 'misregistered')
  ) AS "refused_row_count!"
FROM sisu_tracked_realisations t
  LEFT JOIN credit_registrations cr ON UPPER(TRIM(cr.uh_course_code)) = t.course_code
  AND cr.selected_enrolment_realisation_id = t.realisation_id
  AND cr.superseded_by_id IS NULL
  AND cr.deleted_at IS NULL
WHERE t.course_code = ANY($1)
  AND t.deleted_at IS NULL
GROUP BY t.id
ORDER BY t.course_code,
  t.first_seen_at DESC
        "#,
        &keys,
        partial_after_secs,
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}
