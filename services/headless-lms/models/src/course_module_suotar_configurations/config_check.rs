//! The configuration check: what it reads about each module with a course code, and what it
//! concluded.

use crate::prelude::*;

/// Everything the per-module configuration check reads, gathered in one query so validating every
/// module costs one pass rather than a fan-out per module.
#[derive(Debug, Clone, PartialEq)]
pub struct SuotarModuleConfigFacts {
    pub course_module_id: Uuid,
    pub course_id: Uuid,
    pub uh_course_code: Option<String>,
    pub ects_credits: Option<f32>,
    /// Suotar's verdict on the current course code from the last check; `None` if there is none or
    /// the code has changed since.
    pub stored_course_code_allowed: Option<bool>,
    pub stored_course_code_rejection: Option<String>,
}

/// The configuration facts of every module with a course code, optionally narrowed to one course. Paused
/// modules are included: a paused module's configuration is exactly what an operator is about to
/// fix.
pub async fn get_config_facts_for_modules_with_course_code(
    conn: &mut PgConnection,
    course_id: Option<Uuid>,
) -> ModelResult<Vec<SuotarModuleConfigFacts>> {
    let res = sqlx::query_as!(
        SuotarModuleConfigFacts,
        r#"
SELECT cm.id AS "course_module_id!",
  cm.course_id AS "course_id!",
  cm.uh_course_code,
  cm.ects_credits,
  CASE
    WHEN c.checked_course_code = TRIM(cm.uh_course_code) THEN c.course_code_allowed
  END AS "stored_course_code_allowed?",
  CASE
    WHEN c.checked_course_code = TRIM(cm.uh_course_code) THEN c.course_code_rejection
  END AS "stored_course_code_rejection?"
FROM course_modules cm
  LEFT JOIN course_module_suotar_configurations c ON c.course_module_id = cm.id
  AND c.deleted_at IS NULL
WHERE cm.deleted_at IS NULL
  AND TRIM(cm.uh_course_code) <> ''
  AND cm.credit_registration_route = 'platform'
  AND ($1::uuid IS NULL OR cm.course_id = $1)
ORDER BY cm.course_id,
  cm.order_number
        "#,
        course_id,
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

/// Modules with a course code and mooc.fi codes the last check found broken. Unchecked ones are
/// not counted: unknown is not a failure.
///
/// Counts the stored message, not the boolean, so the tab badge matches the Courses tab's
/// "misconfigured" tile: the boolean covers only the course code, while [`check_module_config`]
/// also reports missing credits, a missing enrolment link and a double-enabled registration path.
///
/// [`check_module_config`]:
/// crate::library::credit_registration::config_validation::check_module_config
///
/// A code with an open confirmed Sisu catalog finding counts too, until someone marks it reported to
/// study services.
pub async fn count_credit_units_failing_config_check(conn: &mut PgConnection) -> ModelResult<i64> {
    let mut ids: std::collections::HashSet<Uuid> = get_module_ids_failing_config_check(conn)
        .await?
        .into_iter()
        .collect();
    ids.extend(crate::external_credit_target_codes::get_ids_failing_config_check(conn).await?);
    ids.extend(
        crate::sisu_catalog_findings::get_credit_unit_ids_with_unreported_confirmed(conn).await?,
    );
    Ok(ids.len() as i64)
}

/// The modules [`count_credit_units_failing_config_check`] counts.
pub async fn get_module_ids_failing_config_check(
    conn: &mut PgConnection,
) -> ModelResult<Vec<Uuid>> {
    let ids = sqlx::query_scalar!(
        r#"
SELECT conf.course_module_id
FROM course_module_suotar_configurations conf
  JOIN course_modules cm ON cm.id = conf.course_module_id AND cm.deleted_at IS NULL
WHERE TRIM(cm.uh_course_code) <> ''
  AND cm.credit_registration_route = 'platform'
  AND conf.deleted_at IS NULL
  AND conf.config_checked_at IS NOT NULL
  AND conf.config_check_message IS NOT NULL
        "#,
    )
    .fetch_all(conn)
    .await?;
    Ok(ids)
}

/// What one configuration check concluded. `None` means the check could not reach an answer, which
/// the dashboard renders as "unknown" rather than as a failure.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SuotarConfigCheck {
    pub course_code_allowed: Option<bool>,
    /// The course code `course_code_allowed` is about; `None` along with it.
    pub checked_course_code: Option<String>,
    pub course_code_rejection: Option<String>,
    /// Every problem found, in one line for the Courses tab. `None` means the module is fine.
    pub message: Option<String>,
}

/// Stamps the check result on the module, creating the configuration row for a module that has
/// none: a module with a course code and no configuration is itself one of the problems being reported.
///
/// Resurrects a soft-deleted row for the same reason [`ensure_exists`](super::ensure_exists) does:
/// `ON CONFLICT` can only infer against `uq_course_module_suotar_configurations`, so an insert
/// beside one is impossible.
pub async fn record_config_check(
    conn: &mut PgConnection,
    course_module_id: Uuid,
    check: &SuotarConfigCheck,
) -> ModelResult<()> {
    sqlx::query!(
        r#"
INSERT INTO course_module_suotar_configurations (
    course_module_id,
    config_checked_at,
    course_code_allowed,
    config_check_message,
    checked_course_code,
    course_code_rejection
  )
VALUES ($1, now(), $2, $3, $4, $5) ON CONFLICT (course_module_id) DO
UPDATE
SET config_checked_at = now(),
  course_code_allowed = $2,
  config_check_message = $3,
  checked_course_code = $4,
  course_code_rejection = $5,
  deleted_at = NULL
        "#,
        course_module_id,
        check.course_code_allowed,
        check.message,
        check.checked_course_code,
        check.course_code_rejection,
    )
    .execute(conn)
    .await?;
    Ok(())
}
