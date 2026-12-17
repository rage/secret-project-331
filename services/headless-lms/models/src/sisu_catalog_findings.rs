//! What the Sisu catalog checks found, with history: a finding that goes away is resolved, and one
//! that comes back opens a new row.

use std::collections::HashMap;

use utoipa::ToSchema;

use crate::course_modules::course_code_match_key;
use crate::library::sisu_catalog::checks::{CheckSpec, Finding, SisuCatalogCheck};
use crate::prelude::*;

/// One stored finding: a check that found a problem with one subject of a course code.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct SisuCatalogFinding {
    pub id: Uuid,
    pub course_code: String,
    pub check_id: SisuCatalogCheck,
    pub subject_id: String,
    pub evidence: serde_json::Value,
    pub first_seen_at: DateTime<Utc>,
    pub last_seen_at: DateTime<Utc>,
    pub resolved_at: Option<DateTime<Utc>>,
}

/// Makes the code's open findings exactly `findings`: refreshes those still found, opens new ones
/// and resolves the rest.
pub async fn sync_for_code(
    conn: &mut PgConnection,
    course_code: &str,
    findings: &[Finding],
) -> ModelResult<()> {
    let course_code = course_code_match_key(course_code);
    let checks: Vec<SisuCatalogCheck> = findings.iter().map(|finding| finding.check).collect();
    let subjects: Vec<String> = findings.iter().map(|f| f.subject_id.clone()).collect();
    let evidence: Vec<serde_json::Value> = findings.iter().map(|f| f.evidence.clone()).collect();
    let mut tx = conn.begin().await?;
    sqlx::query!(
        r#"
UPDATE sisu_catalog_findings f
SET resolved_at = now()
WHERE f.course_code = $1
  AND f.resolved_at IS NULL
  AND f.deleted_at IS NULL
  AND NOT EXISTS (
    SELECT 1
    FROM UNNEST($2::sisu_catalog_check [], $3::text []) AS found(check_id, subject_id)
    WHERE found.check_id = f.check_id
      AND found.subject_id = f.subject_id
  )
        "#,
        course_code,
        &checks as &[SisuCatalogCheck],
        &subjects,
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        r#"
INSERT INTO sisu_catalog_findings (
    course_code,
    check_id,
    subject_id,
    evidence,
    first_seen_at,
    last_seen_at
  )
SELECT $1,
  found.check_id,
  found.subject_id,
  found.evidence,
  now(),
  now()
FROM UNNEST(
    $2::sisu_catalog_check [],
    $3::text [],
    $4::jsonb []
  ) AS found(check_id, subject_id, evidence) ON CONFLICT (course_code, check_id, subject_id)
WHERE resolved_at IS NULL
  AND deleted_at IS NULL DO
UPDATE
SET evidence = EXCLUDED.evidence,
  last_seen_at = EXCLUDED.last_seen_at
        "#,
        course_code,
        &checks as &[SisuCatalogCheck],
        &subjects,
        &evidence,
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

/// The open findings of the codes, `None` for every code; with `confirmed_only`, only those of
/// confirmed checks.
pub async fn get_open(
    conn: &mut PgConnection,
    course_codes: Option<&[String]>,
    confirmed_only: bool,
) -> ModelResult<Vec<SisuCatalogFinding>> {
    let keys: Option<Vec<String>> = course_codes.map(|codes| {
        codes
            .iter()
            .map(|code| course_code_match_key(code))
            .collect()
    });
    let res = sqlx::query_as!(
        SisuCatalogFinding,
        r#"
SELECT id,
  course_code,
  check_id AS "check_id: SisuCatalogCheck",
  subject_id,
  evidence,
  first_seen_at,
  last_seen_at,
  resolved_at
FROM sisu_catalog_findings
WHERE resolved_at IS NULL
  AND (
    $1::text [] IS NULL
    OR course_code = ANY($1)
  )
  AND (
    $2::sisu_catalog_check [] IS NULL
    OR check_id = ANY($2)
  )
  AND deleted_at IS NULL
ORDER BY course_code,
  check_id,
  subject_id
        "#,
        keys.as_deref(),
        confirmed_only.then(confirmed_checks) as Option<Vec<SisuCatalogCheck>>,
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

/// The code's findings, resolved ones included, newest first.
pub async fn get_history(
    conn: &mut PgConnection,
    course_code: &str,
) -> ModelResult<Vec<SisuCatalogFinding>> {
    let res = sqlx::query_as!(
        SisuCatalogFinding,
        r#"
SELECT id,
  course_code,
  check_id AS "check_id: SisuCatalogCheck",
  subject_id,
  evidence,
  first_seen_at,
  last_seen_at,
  resolved_at
FROM sisu_catalog_findings
WHERE course_code = $1
  AND deleted_at IS NULL
ORDER BY first_seen_at DESC
        "#,
        course_code_match_key(course_code),
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

/// How often one check has fired, for judging whether it matters.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct SisuCheckCounts {
    pub check_id: SisuCatalogCheck,
    pub open_code_count: i64,
    pub ever_code_count: i64,
}

pub async fn get_check_counts(conn: &mut PgConnection) -> ModelResult<Vec<SisuCheckCounts>> {
    let res = sqlx::query_as!(
        SisuCheckCounts,
        r#"
SELECT check_id AS "check_id: SisuCatalogCheck",
  COUNT(DISTINCT course_code) FILTER (WHERE resolved_at IS NULL) AS "open_code_count!",
  COUNT(DISTINCT course_code) AS "ever_code_count!"
FROM sisu_catalog_findings
WHERE deleted_at IS NULL
GROUP BY check_id
ORDER BY check_id
        "#,
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

/// The checks that may hold up registrations; the rest only inform.
fn confirmed_checks() -> Vec<SisuCatalogCheck> {
    SisuCatalogCheck::ALL
        .into_iter()
        .filter(|check| check.is_confirmed())
        .collect()
}

/// Platform modules and live mooc.fi codes whose code has an open confirmed finding.
pub async fn get_credit_unit_ids_with_setup_problems(
    conn: &mut PgConnection,
) -> ModelResult<Vec<Uuid>> {
    let ids = sqlx::query_scalar!(
        r#"
WITH codes AS (
  SELECT DISTINCT course_code
  FROM sisu_catalog_findings
  WHERE resolved_at IS NULL
    AND check_id = ANY($1::sisu_catalog_check [])
    AND deleted_at IS NULL
)
SELECT cm.id AS "id!"
FROM course_modules cm
  JOIN codes ON codes.course_code = UPPER(TRIM(cm.uh_course_code))
WHERE cm.credit_registration_route = 'platform'
  AND cm.deleted_at IS NULL
UNION
SELECT code.id AS "id!"
FROM external_credit_target_codes code
  JOIN external_credit_targets t ON t.id = code.external_credit_target_id
  JOIN codes ON codes.course_code = UPPER(TRIM(code.uh_course_code))
WHERE t.enabled_at IS NOT NULL
  AND t.deleted_at IS NULL
  AND code.deleted_at IS NULL
        "#,
        confirmed_checks() as Vec<SisuCatalogCheck>,
    )
    .fetch_all(conn)
    .await?;
    Ok(ids)
}

/// A confirmed check with open findings on a course code: a Sisu setup problem that may hold up
/// registrations. Carries no evidence or Sisu ids, so teachers can be shown it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
pub struct SisuSetupProblem {
    pub check_id: SisuCatalogCheck,
    pub spec: CheckSpec,
    /// When the earliest of the check's open findings on the code was first seen.
    pub first_seen_at: DateTime<Utc>,
}

/// Each code's open confirmed problems, one per check in check order, keyed by the code's match
/// key. `None` reads every code.
pub async fn get_setup_problems_by_code(
    conn: &mut PgConnection,
    course_codes: Option<&[String]>,
) -> ModelResult<HashMap<String, Vec<SisuSetupProblem>>> {
    let keys: Option<Vec<String>> = course_codes.map(|codes| {
        codes
            .iter()
            .map(|code| course_code_match_key(code))
            .collect()
    });
    let rows = sqlx::query!(
        r#"
SELECT course_code,
  check_id AS "check_id: SisuCatalogCheck",
  MIN(first_seen_at) AS "first_seen_at!"
FROM sisu_catalog_findings
WHERE resolved_at IS NULL
  AND (
    $1::text [] IS NULL
    OR course_code = ANY($1)
  )
  AND check_id = ANY($2::sisu_catalog_check [])
  AND deleted_at IS NULL
GROUP BY course_code,
  check_id
ORDER BY course_code,
  check_id
        "#,
        keys.as_deref(),
        confirmed_checks() as Vec<SisuCatalogCheck>,
    )
    .fetch_all(conn)
    .await?;
    let mut by_code: HashMap<String, Vec<SisuSetupProblem>> = HashMap::new();
    for row in rows {
        by_code
            .entry(row.course_code)
            .or_default()
            .push(SisuSetupProblem {
                check_id: row.check_id,
                spec: row.check_id.spec(),
                first_seen_at: row.first_seen_at,
            });
    }
    Ok(by_code)
}

/// One module's open confirmed problems with its course code's setup in Sisu.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct ModuleSisuSetupProblems {
    pub course_module_id: Uuid,
    pub problems: Vec<SisuSetupProblem>,
}

/// The course's modules that register through the platform and whose code has open confirmed
/// problems, in module order, each with its problems in check order.
pub async fn get_setup_problems_for_course_modules(
    conn: &mut PgConnection,
    course_id: Uuid,
) -> ModelResult<Vec<ModuleSisuSetupProblems>> {
    let rows = sqlx::query!(
        r#"
SELECT cm.id AS course_module_id,
  f.check_id AS "check_id: SisuCatalogCheck",
  MIN(f.first_seen_at) AS "first_seen_at!"
FROM course_modules cm
  JOIN sisu_catalog_findings f ON f.course_code = UPPER(TRIM(cm.uh_course_code))
WHERE cm.course_id = $1
  AND cm.credit_registration_route = 'platform'
  AND cm.deleted_at IS NULL
  AND f.resolved_at IS NULL
  AND f.check_id = ANY($2::sisu_catalog_check [])
  AND f.deleted_at IS NULL
GROUP BY cm.order_number,
  cm.id,
  f.check_id
ORDER BY cm.order_number,
  cm.id,
  f.check_id
        "#,
        course_id,
        confirmed_checks() as Vec<SisuCatalogCheck>,
    )
    .fetch_all(conn)
    .await?;
    let mut modules: Vec<ModuleSisuSetupProblems> = Vec::new();
    for row in rows {
        let problem = SisuSetupProblem {
            check_id: row.check_id,
            spec: row.check_id.spec(),
            first_seen_at: row.first_seen_at,
        };
        match modules.last_mut() {
            Some(module) if module.course_module_id == row.course_module_id => {
                module.problems.push(problem)
            }
            _ => modules.push(ModuleSisuSetupProblems {
                course_module_id: row.course_module_id,
                problems: vec![problem],
            }),
        }
    }
    Ok(modules)
}
