//! The course codes the `sisu-catalog` phase checks, and when each is due.

use headless_lms_utils::hashed_slot::hashed_slot;
use utoipa::ToSchema;

use crate::course_modules::course_code_match_key;
use crate::library::credit_registration::payload::attainment_language;
use crate::library::sisu_catalog::checks::{
    ACTIVE_TRACKED_REALISATION_WINDOW, CreditUnitFacts, SisuCatalogCheck,
};
use crate::prelude::*;
use chrono::TimeDelta;

/// Codes something is happening on are checked daily, the rest weekly.
const BUSY_INTERVAL: TimeDelta = TimeDelta::days(1);
const QUIET_INTERVAL: TimeDelta = TimeDelta::days(7);
/// One grid point a day per code, at a time of day fixed per code.
const SLOT_STEP: TimeDelta = TimeDelta::days(1);
/// Keeps the codes' check times apart from their enrolment list fetch times, which hash the bare
/// code.
const SLOT_KEY_PREFIX: &str = "sisu-catalog:";
/// After a failed check: an hour, four hours, then daily.
const FAILURE_BACKOFF_SECS: [i64; 3] = [3_600, 4 * 3_600, 24 * 3_600];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, sqlx::Type, ToSchema)]
#[sqlx(type_name = "sisu_catalog_check_outcome", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum SisuCatalogCheckOutcome {
    Checked,
    NotInSisu,
    CouldNotCheck,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct SisuCatalogCode {
    pub course_code: String,
    pub course_unit_group_id: Option<String>,
    pub course_unit_group_count: i32,
    pub group_resolved_at: Option<DateTime<Utc>>,
    pub course_unit_ids: Vec<String>,
    pub checked_at: Option<DateTime<Utc>>,
    pub last_outcome: Option<SisuCatalogCheckOutcome>,
    pub last_attempted_at: Option<DateTime<Utc>>,
    pub last_error: Option<String>,
    pub consecutive_failures: i32,
    pub retry_not_before: Option<DateTime<Utc>>,
    pub check_requested_at: Option<DateTime<Utc>>,
    pub documents_fetched_last_check: i32,
    pub documents_reused_last_check: i32,
    /// Something is happening on the code: rows moving or needing attention, an open confirmed
    /// finding, or a realisation in use. Such codes are checked daily.
    pub is_busy: bool,
}

impl SisuCatalogCode {
    /// When the code is next checked: at once if a new realisation was seen or it was never
    /// checked, else at the code's daily slot a day or a week after the last attempt, but never
    /// before a failure's backoff ends.
    pub fn next_check_at(&self, now: DateTime<Utc>) -> DateTime<Utc> {
        let is_requested = self
            .check_requested_at
            .is_some_and(|requested| self.last_attempted_at.is_none_or(|last| requested > last));
        let scheduled = match self.last_attempted_at {
            _ if is_requested => now,
            None => now,
            Some(last) => {
                let interval = if self.is_busy {
                    BUSY_INTERVAL
                } else {
                    QUIET_INTERVAL
                };
                hashed_slot(
                    &format!("{SLOT_KEY_PREFIX}{}", self.course_code),
                    last + interval - SLOT_STEP + TimeDelta::seconds(1),
                    SLOT_STEP,
                )
            }
        };
        match self.retry_not_before {
            Some(retry) if retry > scheduled => retry,
            _ => scheduled,
        }
    }

    pub fn is_due(&self, now: DateTime<Utc>) -> bool {
        self.next_check_at(now) <= now
    }
}

/// Records a code's course unit group and versions found outside a check, so the next check and
/// the next read-through reuse them. Leaves the check's own columns alone.
pub async fn record_group(
    conn: &mut PgConnection,
    course_code: &str,
    group_ids: &[String],
    course_unit_ids: &[String],
) -> ModelResult<()> {
    let course_code = course_code_match_key(course_code);
    sqlx::query!(
        r#"
INSERT INTO sisu_catalog_codes (
    course_code,
    course_unit_group_id,
    course_unit_group_count,
    group_resolved_at,
    course_unit_ids
  )
VALUES ($1, $2, $3, now(), $4) ON CONFLICT (course_code, deleted_at) DO
UPDATE
SET course_unit_group_id = EXCLUDED.course_unit_group_id,
  course_unit_group_count = EXCLUDED.course_unit_group_count,
  group_resolved_at = EXCLUDED.group_resolved_at,
  course_unit_ids = EXCLUDED.course_unit_ids
        "#,
        course_code,
        group_ids.first(),
        i32::try_from(group_ids.len()).unwrap_or(i32::MAX),
        course_unit_ids,
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// Adds a row for each code that has none.
pub async fn ensure_rows(conn: &mut PgConnection, course_codes: &[String]) -> ModelResult<()> {
    let keys: Vec<String> = course_codes
        .iter()
        .map(|code| course_code_match_key(code))
        .filter(|code| !code.is_empty())
        .collect();
    sqlx::query!(
        r#"
INSERT INTO sisu_catalog_codes (course_code)
SELECT DISTINCT UNNEST($1::text []) ON CONFLICT (course_code, deleted_at) DO NOTHING
        "#,
        &keys,
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// The codes in `course_codes`, or every code when `None`.
pub async fn get(
    conn: &mut PgConnection,
    course_codes: Option<&[String]>,
) -> ModelResult<Vec<SisuCatalogCode>> {
    let keys: Option<Vec<String>> = course_codes.map(|codes| {
        codes
            .iter()
            .map(|code| course_code_match_key(code))
            .collect()
    });
    let confirmed: Vec<SisuCatalogCheck> = SisuCatalogCheck::ALL
        .into_iter()
        .filter(|check| check.is_confirmed())
        .collect();
    let active_window_secs = ACTIVE_TRACKED_REALISATION_WINDOW.num_seconds() as f64;
    let res = sqlx::query_as!(
        SisuCatalogCode,
        r#"
SELECT c.course_code,
  c.course_unit_group_id,
  c.course_unit_group_count,
  c.group_resolved_at,
  c.course_unit_ids,
  c.checked_at,
  c.last_outcome AS "last_outcome: SisuCatalogCheckOutcome",
  c.last_attempted_at,
  c.last_error,
  c.consecutive_failures,
  c.retry_not_before,
  c.check_requested_at,
  c.documents_fetched_last_check,
  c.documents_reused_last_check,
  (
    EXISTS (
      SELECT 1
      FROM credit_registrations cr
        LEFT JOIN course_modules cm ON cm.id = cr.course_module_id
        LEFT JOIN external_credit_target_codes tc ON tc.id = cr.external_credit_target_code_id
      WHERE UPPER(
          TRIM(
            COALESCE(cr.uh_course_code, cm.uh_course_code, tc.uh_course_code)
          )
        ) = c.course_code
        AND (
          cr.terminal_at IS NULL
          OR cr.needs_admin_attention
        )
        AND cr.superseded_by_id IS NULL
        AND cr.deleted_at IS NULL
    )
    OR EXISTS (
      SELECT 1
      FROM sisu_catalog_findings f
      WHERE f.course_code = c.course_code
        AND f.check_id = ANY($2::sisu_catalog_check [])
        AND f.resolved_at IS NULL
        AND f.deleted_at IS NULL
    )
    OR EXISTS (
      SELECT 1
      FROM sisu_tracked_realisations t
      WHERE t.course_code = c.course_code
        AND t.last_seen_at > now() - make_interval(secs => $3)
        AND t.deleted_at IS NULL
    )
  ) AS "is_busy!"
FROM sisu_catalog_codes c
WHERE (
    $1::text [] IS NULL
    OR c.course_code = ANY($1)
  )
  AND c.deleted_at IS NULL
ORDER BY c.course_code
        "#,
        keys.as_deref(),
        &confirmed as &[SisuCatalogCheck],
        active_window_secs,
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

/// What a check that got through learned about the code.
#[derive(Debug, Clone, PartialEq)]
pub struct CheckedCode {
    pub outcome: SisuCatalogCheckOutcome,
    pub course_unit_group_id: Option<String>,
    pub course_unit_group_count: i32,
    /// Set when the search ran this time.
    pub group_resolved_at: Option<DateTime<Utc>>,
    pub course_unit_ids: Vec<String>,
    pub documents_fetched: i32,
    pub documents_reused: i32,
}

/// Records a check that ended checked or not_in_sisu, and clears the failure ladder.
pub async fn record_checked(
    conn: &mut PgConnection,
    course_code: &str,
    attempted_at: DateTime<Utc>,
    checked: &CheckedCode,
) -> ModelResult<()> {
    sqlx::query!(
        r#"
UPDATE sisu_catalog_codes
SET last_outcome = $2,
  checked_at = now(),
  course_unit_group_id = $3,
  group_resolved_at = COALESCE($4, group_resolved_at),
  course_unit_ids = $5,
  documents_fetched_last_check = $6,
  documents_reused_last_check = $7,
  course_unit_group_count = $8,
  last_error = NULL,
  consecutive_failures = 0,
  retry_not_before = NULL,
  check_requested_at = NULL,
  last_attempted_at = $9
WHERE course_code = $1
  AND deleted_at IS NULL
        "#,
        course_code_match_key(course_code),
        checked.outcome as SisuCatalogCheckOutcome,
        checked.course_unit_group_id,
        checked.group_resolved_at,
        &checked.course_unit_ids,
        checked.documents_fetched,
        checked.documents_reused,
        checked.course_unit_group_count,
        attempted_at,
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// Records a check that could not finish, and backs the code off.
pub async fn record_could_not_check(
    conn: &mut PgConnection,
    course_code: &str,
    attempted_at: DateTime<Utc>,
    error: &str,
) -> ModelResult<()> {
    sqlx::query!(
        r#"
UPDATE sisu_catalog_codes
SET last_outcome = 'could_not_check',
  last_attempted_at = $4,
  last_error = $2,
  consecutive_failures = consecutive_failures + 1,
  retry_not_before = now() + (
    ($3::bigint [])[LEAST(consecutive_failures + 1, CARDINALITY($3::bigint []))] * INTERVAL '1 second'
  )
WHERE course_code = $1
  AND deleted_at IS NULL
        "#,
        course_code_match_key(course_code),
        error,
        &FAILURE_BACKOFF_SECS[..],
        attempted_at,
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// What the platform-route modules on the code look like to the checks: their credits, and how
/// their completions of the last year are graded and in which languages.
pub async fn get_credit_unit_facts(
    conn: &mut PgConnection,
    course_code: &str,
) -> ModelResult<Vec<CreditUnitFacts>> {
    let rows = sqlx::query!(
        r#"
SELECT cm.id,
  cm.ects_credits,
  COUNT(cmc.id) > 0 AS "has_recent_completions!",
  COALESCE(bool_or(cmc.grade IS NOT NULL), FALSE) AS "has_numeric_grades!",
  COALESCE(
    array_agg(DISTINCT cmc.completion_language) FILTER (WHERE cmc.completion_language IS NOT NULL),
    '{}'
  ) AS "completion_languages!"
FROM course_modules cm
  LEFT JOIN course_module_completions cmc ON cmc.course_module_id = cm.id
  AND cmc.completion_date > now() - INTERVAL '365 days'
  AND cmc.passed
  AND cmc.deleted_at IS NULL
WHERE UPPER(TRIM(cm.uh_course_code)) = $1
  AND cm.credit_registration_route = 'platform'
  AND cm.deleted_at IS NULL
GROUP BY cm.id
        "#,
        course_code_match_key(course_code),
    )
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| {
            let mut attainment_languages: Vec<String> = row
                .completion_languages
                .iter()
                .map(|language| attainment_language(language))
                .filter(|language| !language.is_empty())
                .collect();
            attainment_languages.sort();
            attainment_languages.dedup();
            CreditUnitFacts {
                id: row.id,
                ects_credits: row.ects_credits,
                has_recent_completions: row.has_recent_completions,
                has_numeric_grades: row.has_numeric_grades,
                attainment_languages,
            }
        })
        .collect())
}

/// The codes whose current stored version has degree methods but none Sisu picks by itself, so a
/// degree student's attainment waits for their study plan to select one.
pub async fn get_codes_needing_study_plan(
    conn: &mut PgConnection,
    course_codes: &[String],
) -> ModelResult<std::collections::HashSet<String>> {
    use crate::library::sisu_catalog::checks::degree_method_selection;
    use crate::library::sisu_catalog::documents::{CourseUnit, parse};
    use crate::sisu_catalog_documents::{self, SisuDocumentKind};

    let today = crate::sisu_api_calls::helsinki_today(conn).await?;
    let codes = get(conn, Some(course_codes)).await?;
    let version_ids: Vec<String> = codes
        .iter()
        .flat_map(|code| code.course_unit_ids.iter().cloned())
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect();
    let versions: std::collections::HashMap<String, CourseUnit> =
        sisu_catalog_documents::get_many(conn, SisuDocumentKind::CourseUnit, &version_ids)
            .await?
            .into_iter()
            .filter_map(|stored| {
                let unit =
                    parse::<CourseUnit>("course unit", &stored.sisu_id, stored.document.as_ref()?)
                        .ok()?;
                Some((stored.sisu_id, unit))
            })
            .collect();
    let mut needing = std::collections::HashSet::new();
    for code in codes {
        // By id, so `max_by_key` breaks ties the same way whatever order the ids were stored in.
        let current = code
            .course_unit_ids
            .iter()
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .filter_map(|id| versions.get(id))
            .filter(|unit| {
                unit.code
                    .as_deref()
                    .is_some_and(|unit_code| course_code_match_key(unit_code) == code.course_code)
            })
            .max_by_key(|unit| (unit.is_valid_on(today), unit.validity_period.start_date));
        if let Some(unit) = current {
            let selection = degree_method_selection(unit);
            if selection.degree_method_count > 0 && !selection.has_unambiguous_degree_method {
                needing.insert(code.course_code);
            }
        }
    }
    Ok(needing)
}
