//! Whether Sisu holds a course code for a student, for the codes no ledger row of theirs is under:
//! the equivalent older codes of a mooc.fi code, and a code's prerequisite with its equivalents.
//! Asked by resolve-enrolments; read by the prerequisite gate and when a row is resolved.

use std::collections::HashMap;

use chrono::TimeDelta;

use crate::credit_registrations::{CreditRegistrationErrorCode, RegistrationScope};
use crate::prelude::*;

/// How long an answer that Sisu does not hold a code stands before the code is asked about again.
pub const CHECK_MAX_AGE: TimeDelta = TimeDelta::days(1);

/// One student and course code that is due to be asked about.
#[derive(Debug, Clone)]
pub struct DueCodeCheck {
    pub user_id: Uuid,
    pub student_number: DbSecret,
    /// Upper-cased and trimmed, as answers are recorded under.
    pub course_code: String,
    /// The code as configured, only trimmed: what Sisu is asked about, since its codes are
    /// case-sensitive (`AYTKT21028en`).
    pub requested_course_code: String,
    /// The ledger rows that wait on the answer, for the audit log.
    pub credit_registration_ids: Vec<Uuid>,
}

/// Up to `limit` student and code pairs whose answer is missing, older than [`CHECK_MAX_AGE`]
/// without an attainment, or a refusal from before a waiting row's last move: the equivalent codes of mooc.fi rows due a resolve, first or parked
/// (as [`claim_due_for_resolve`](crate::credit_registrations::claim_due_for_resolve) takes them),
/// and the prerequisite and its equivalents of rows held in `checking_enrolment` by
/// `credit_registration_prerequisite_met`. Only students with a verified student number.
pub async fn get_due(
    conn: &mut PgConnection,
    scope: &RegistrationScope,
    limit: i64,
) -> ModelResult<Vec<DueCodeCheck>> {
    let rows = sqlx::query!(
        r#"
WITH wanted AS (
  SELECT cr.id AS credit_registration_id,
    cr.user_id,
    cr.state_entered_at,
    UPPER(TRIM(equivalent)) AS course_code,
    TRIM(equivalent) AS requested_course_code
  FROM credit_registrations cr
    JOIN credit_registration_active_units au ON au.credit_unit_id = cr.credit_unit_id
    JOIN external_credit_target_codes code ON code.id = cr.external_credit_target_code_id
    CROSS JOIN LATERAL UNNEST(code.equivalent_course_codes) AS equivalent
  WHERE cr.state IN ('ready_to_submit', 'no_usable_enrolment')
    AND cr.deleted_at IS NULL
    AND cr.superseded_by_id IS NULL
    AND cr.next_attempt_at <= now()
    AND (
      cr.enrolment_check_claimed_until IS NULL
      OR cr.enrolment_check_claimed_until <= now()
    )
    AND ($2::uuid IS NULL OR cr.external_credit_target_id = $2)
    AND ($3::uuid IS NULL OR cr.user_id = $3)
    AND (
      cardinality($4::uuid []) = 0
      OR cr.id = ANY($4::uuid [])
    )
    AND $5::uuid IS NULL
  UNION ALL
  SELECT cr.id,
    cr.user_id,
    cr.state_entered_at,
    UPPER(TRIM(prerequisite_code)),
    TRIM(prerequisite_code)
  FROM credit_registrations cr
    JOIN credit_registration_active_units au ON au.credit_unit_id = cr.credit_unit_id
    JOIN external_credit_target_codes code ON code.id = cr.external_credit_target_code_id
    JOIN external_credit_target_codes prerequisite ON prerequisite.id = code.prerequisite_code_id
    CROSS JOIN LATERAL UNNEST(
      prerequisite.uh_course_code::text || prerequisite.equivalent_course_codes
    ) AS prerequisite_code
  WHERE cr.state = 'checking_enrolment'
    AND code.prerequisite_code_id IS NOT NULL
    AND cr.deleted_at IS NULL
    AND cr.superseded_by_id IS NULL
    AND NOT credit_registration_prerequisite_met(cr)
    AND ($2::uuid IS NULL OR cr.external_credit_target_id = $2)
    AND ($3::uuid IS NULL OR cr.user_id = $3)
    AND (
      cardinality($4::uuid []) = 0
      OR cr.id = ANY($4::uuid [])
    )
    AND $5::uuid IS NULL
)
SELECT w.user_id AS "user_id!",
  vsn.student_number AS "student_number!",
  w.course_code AS "course_code!",
  MIN(w.requested_course_code) AS "requested_course_code!",
  ARRAY_AGG(DISTINCT w.credit_registration_id) AS "credit_registration_ids!"
FROM wanted w
  JOIN verified_student_numbers vsn ON vsn.user_id = w.user_id
  AND vsn.deleted_at IS NULL
WHERE NOT EXISTS (
    SELECT 1
    FROM credit_registration_sisu_code_checks c
    WHERE c.user_id = w.user_id
      AND c.course_code = w.course_code
      AND c.deleted_at IS NULL
      AND (
        c.attained_at IS NOT NULL
        OR (
          c.checked_at > now() - $6::interval
          -- A refusal from before the row's last move, such as an operator's retry after fixing
          -- the configuration, is asked again.
          AND (
            c.refusal_code IS NULL
            OR c.checked_at >= w.state_entered_at
          )
        )
      )
  )
GROUP BY w.user_id,
  vsn.student_number,
  w.course_code
ORDER BY w.user_id,
  w.course_code
LIMIT $1
        "#,
        limit,
        scope.external_credit_target_id,
        scope.user_id,
        &scope.credit_registration_ids,
        // mooc.fi rows have no course, so a course scope leaves them all out.
        scope.course_id,
        CHECK_MAX_AGE as TimeDelta,
    )
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| DueCodeCheck {
            user_id: row.user_id,
            student_number: row.student_number,
            course_code: row.course_code,
            requested_course_code: row.requested_course_code,
            credit_registration_ids: row.credit_registration_ids,
        })
        .collect())
}

/// Sisu's answer about one student and course code, for [`record_all`].
#[derive(Debug, Clone)]
pub struct SisuCodeAnswer {
    pub user_id: Uuid,
    pub course_code: String,
    pub reading: SisuCodeReading,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SisuCodeReading {
    Attained,
    NotAttained,
    /// The lookup said nothing about the student's attainments, such as for a code Sisu does not
    /// know.
    Refused(CreditRegistrationErrorCode),
}

/// Records Sisu's answers. `attained_at` is kept once set.
pub async fn record_all(conn: &mut PgConnection, answers: &[SisuCodeAnswer]) -> ModelResult<()> {
    let user_ids: Vec<Uuid> = answers.iter().map(|answer| answer.user_id).collect();
    let course_codes: Vec<String> = answers
        .iter()
        .map(|answer| answer.course_code.clone())
        .collect();
    let is_attained: Vec<bool> = answers
        .iter()
        .map(|answer| answer.reading == SisuCodeReading::Attained)
        .collect();
    let refusal_codes: Vec<Option<CreditRegistrationErrorCode>> = answers
        .iter()
        .map(|answer| match answer.reading {
            SisuCodeReading::Refused(code) => Some(code),
            SisuCodeReading::Attained | SisuCodeReading::NotAttained => None,
        })
        .collect();
    sqlx::query!(
        r#"
INSERT INTO credit_registration_sisu_code_checks (
    user_id,
    course_code,
    checked_at,
    attained_at,
    refusal_code
  )
-- ON CONFLICT cannot update one row twice, so a pair answered twice keeps the attained answer,
-- then an answer over a refusal.
SELECT DISTINCT ON (answer.user_id, UPPER(TRIM(answer.course_code))) answer.user_id,
  UPPER(TRIM(answer.course_code)),
  now(),
  CASE
    WHEN answer.is_attained THEN now()
  END,
  answer.refusal_code
FROM UNNEST(
    $1::uuid [],
    $2::text [],
    $3::boolean [],
    $4::credit_registration_error_code []
  ) AS answer(user_id, course_code, is_attained, refusal_code)
ORDER BY answer.user_id,
  UPPER(TRIM(answer.course_code)),
  answer.is_attained DESC,
  answer.refusal_code NULLS FIRST ON CONFLICT (user_id, course_code, deleted_at) DO
UPDATE
SET checked_at = EXCLUDED.checked_at,
  attained_at = COALESCE(
    credit_registration_sisu_code_checks.attained_at,
    EXCLUDED.attained_at
  ),
  refusal_code = CASE
    WHEN credit_registration_sisu_code_checks.attained_at IS NULL THEN EXCLUDED.refusal_code
  END
        "#,
        &user_ids,
        &course_codes,
        &is_attained,
        &refusal_codes as &[Option<CreditRegistrationErrorCode>],
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// What Sisu is known to hold of a ledger row's equivalent codes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EquivalentHolding {
    /// Sisu holds this equivalent code, which counts as holding the row's own.
    Held { course_code: String },
    /// Every equivalent was asked about recently and none is held.
    NotHeld,
    /// Sisu refused to look up this equivalent code, so whether it is held cannot be known until
    /// the configuration is fixed.
    Refused {
        course_code: String,
        code: CreditRegistrationErrorCode,
    },
    /// Some equivalent has not been asked about recently, so the row cannot be resolved yet.
    Unchecked,
}

/// [`EquivalentHolding`] for each of the rows whose code has equivalent codes; rows without any
/// are left out.
pub async fn get_equivalent_holdings(
    conn: &mut PgConnection,
    credit_registration_ids: &[Uuid],
) -> ModelResult<HashMap<Uuid, EquivalentHolding>> {
    let rows = sqlx::query!(
        r#"
SELECT cr.id,
  (
    SELECT MIN(c.course_code)
    FROM credit_registration_sisu_code_checks c
    WHERE c.user_id = cr.user_id
      AND c.deleted_at IS NULL
      AND c.attained_at IS NOT NULL
      AND c.course_code IN (
        SELECT UPPER(TRIM(equivalent))
        FROM UNNEST(code.equivalent_course_codes) AS equivalent
      )
  ) AS held_course_code,
  refused.course_code AS "refused_course_code?",
  refused.refusal_code AS "refusal_code?: CreditRegistrationErrorCode",
  EXISTS (
    SELECT 1
    FROM UNNEST(code.equivalent_course_codes) AS equivalent
    WHERE NOT EXISTS (
        SELECT 1
        FROM credit_registration_sisu_code_checks c
        WHERE c.user_id = cr.user_id
          AND c.deleted_at IS NULL
          AND c.course_code = UPPER(TRIM(equivalent))
          AND c.checked_at > now() - $2::interval
          AND (
            c.refusal_code IS NULL
            OR c.checked_at >= cr.state_entered_at
          )
      )
  ) AS "has_unchecked!"
FROM credit_registrations cr
  JOIN external_credit_target_codes code ON code.id = cr.external_credit_target_code_id
  LEFT JOIN LATERAL (
    SELECT c.course_code,
      c.refusal_code
    FROM credit_registration_sisu_code_checks c
    WHERE c.user_id = cr.user_id
      AND c.deleted_at IS NULL
      AND c.refusal_code IS NOT NULL
      AND c.checked_at > now() - $2::interval
      AND c.checked_at >= cr.state_entered_at
      AND c.course_code IN (
        SELECT UPPER(TRIM(equivalent))
        FROM UNNEST(code.equivalent_course_codes) AS equivalent
      )
    ORDER BY c.course_code
    LIMIT 1
  ) refused ON TRUE
WHERE cr.id = ANY($1)
  AND cardinality(code.equivalent_course_codes) > 0
        "#,
        credit_registration_ids,
        CHECK_MAX_AGE as TimeDelta,
    )
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| {
            let holding = match (
                row.held_course_code,
                row.refused_course_code,
                row.refusal_code,
            ) {
                (Some(course_code), _, _) => EquivalentHolding::Held { course_code },
                (None, Some(course_code), Some(code)) => {
                    EquivalentHolding::Refused { course_code, code }
                }
                _ if row.has_unchecked => EquivalentHolding::Unchecked,
                _ => EquivalentHolding::NotHeld,
            };
            (row.id, holding)
        })
        .collect())
}
