//! Students waiting for a student number that is linked to an older account of theirs, after an
//! admin sent them the instructions for moving it.
//!
//! A case stands until the waiting account links a student number; nobody closes it by hand. While
//! it stands, the account's rows wait on the student rather than count as Needs attention.

use utoipa::ToSchema;

use crate::credit_registrations::CreditRegistrationState;
use crate::prelude::*;

/// How sure it is that two accounts belong to one person, which decides what the instruction
/// emails may reveal.
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone, Copy, Hash, Type, ToSchema)]
#[sqlx(
    type_name = "credit_registration_same_person_confidence",
    rename_all = "snake_case"
)]
#[serde(rename_all = "snake_case")]
pub enum SamePersonConfidence {
    /// An email address in Sisu is the waiting account's address.
    Confirmed,
    /// An admin judged them to be the same person.
    StaffJudgment,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct OldAccountCase {
    pub id: Uuid,
    /// When the instructions were sent.
    pub created_at: DateTime<Utc>,
    pub credit_registration_id: Uuid,
    /// The waiting account.
    pub user_id: Uuid,
    /// The account the student number is linked to.
    pub old_user_id: Uuid,
    pub course_code: String,
    pub confidence: SamePersonConfidence,
    pub sent_by_user_id: Uuid,
}

#[derive(Debug, Clone, PartialEq)]
pub struct NewOldAccountCase<'a> {
    pub credit_registration_id: Uuid,
    pub user_id: Uuid,
    pub old_user_id: Uuid,
    pub course_code: &'a str,
    pub confidence: SamePersonConfidence,
    pub sent_by_user_id: Uuid,
}

/// Call in the transaction that queues the instruction emails and records the audit action.
pub async fn insert(conn: &mut PgConnection, new: &NewOldAccountCase<'_>) -> ModelResult<Uuid> {
    let id = sqlx::query_scalar!(
        r#"
INSERT INTO credit_registration_old_account_cases (
    credit_registration_id,
    user_id,
    old_user_id,
    course_code,
    confidence,
    sent_by_user_id
  )
VALUES ($1, $2, $3, $4, $5, $6)
RETURNING id
        "#,
        new.credit_registration_id,
        new.user_id,
        new.old_user_id,
        new.course_code,
        new.confidence as SamePersonConfidence,
        new.sent_by_user_id,
    )
    .fetch_one(conn)
    .await?;
    Ok(id)
}

/// The standing cases of these waiting accounts, newest first.
pub async fn get_standing_by_user_ids(
    conn: &mut PgConnection,
    user_ids: &[Uuid],
) -> ModelResult<Vec<OldAccountCase>> {
    let res = sqlx::query_as!(
        OldAccountCase,
        r#"
SELECT c.id,
  c.created_at,
  c.credit_registration_id,
  c.user_id,
  c.old_user_id,
  c.course_code,
  c.confidence AS "confidence: _",
  c.sent_by_user_id
FROM credit_registration_old_account_cases c
WHERE c.user_id = ANY($1)
  AND c.deleted_at IS NULL
  AND NOT EXISTS (
    SELECT 1
    FROM verified_student_numbers vsn
    WHERE vsn.user_id = c.user_id
      AND vsn.deleted_at IS NULL
  )
ORDER BY c.created_at DESC
        "#,
        user_ids,
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

/// How many waiting accounts have a standing case: the quiet count on the account-linking page.
pub async fn count_standing_accounts(conn: &mut PgConnection) -> ModelResult<i64> {
    let res = sqlx::query_scalar!(
        r#"
SELECT COUNT(DISTINCT c.user_id) AS "count!"
FROM credit_registration_old_account_cases c
WHERE c.deleted_at IS NULL
  AND NOT EXISTS (
    SELECT 1
    FROM verified_student_numbers vsn
    WHERE vsn.user_id = c.user_id
      AND vsn.deleted_at IS NULL
  )
        "#,
    )
    .fetch_one(conn)
    .await?;
    Ok(res)
}

/// The course codes of the standing cases waiting on `old_user_id`, whose enrollment lists are
/// fetched as soon as the old account lets go of the number.
pub async fn get_standing_course_codes_by_old_user(
    conn: &mut PgConnection,
    old_user_id: Uuid,
) -> ModelResult<Vec<String>> {
    let res = sqlx::query_scalar!(
        r#"
SELECT DISTINCT TRIM(c.course_code) AS "course_code!"
FROM credit_registration_old_account_cases c
WHERE c.old_user_id = $1
  AND c.deleted_at IS NULL
  AND NOT EXISTS (
    SELECT 1
    FROM verified_student_numbers vsn
    WHERE vsn.user_id = c.user_id
      AND vsn.deleted_at IS NULL
  )
        "#,
        old_user_id,
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

/// Whether `user_id` has a completion of its own that registers under `course_code`, or of the
/// credit unit `credit_unit_id`: an old account like that is a case for a human, not for the
/// instruction emails.
pub async fn has_completion_of_course(
    conn: &mut PgConnection,
    user_id: Uuid,
    credit_unit_id: Uuid,
    course_code: &str,
) -> ModelResult<bool> {
    let res = sqlx::query_scalar!(
        r#"
SELECT EXISTS (
    SELECT 1
    FROM credit_registration_subjects subj
    WHERE subj.user_id = $1
      AND NOT subj.is_withdrawn
      AND (
        subj.credit_unit_id = $2
        OR UPPER(TRIM(subj.uh_course_code)) = UPPER(TRIM($3))
      )
  ) AS "exists!"
        "#,
        user_id,
        credit_unit_id,
        course_code,
    )
    .fetch_one(conn)
    .await?;
    Ok(res)
}

/// Whether `user_id` already holds the credits of `course_code` or of the credit unit
/// `credit_unit_id`: a registration of ours that succeeded, or a mooc.fi completion registered on
/// mooc.fi. Another registration of the same credits can then never be sent.
pub async fn has_registered_credit_of_course(
    conn: &mut PgConnection,
    user_id: Uuid,
    credit_unit_id: Uuid,
    course_code: &str,
) -> ModelResult<bool> {
    let res = sqlx::query_scalar!(
        r#"
SELECT EXISTS (
    SELECT 1
    FROM credit_registrations cr
    WHERE cr.user_id = $1
      AND cr.deleted_at IS NULL
      AND cr.superseded_by_id IS NULL
      AND cr.state = ANY($4::credit_registration_state [])
      AND (
        cr.credit_unit_id = $2
        OR UPPER(TRIM(cr.uh_course_code)) = UPPER(TRIM($3))
      )
  )
  OR EXISTS (
    SELECT 1
    FROM external_completions ec
      JOIN external_credit_target_codes code ON code.id = ec.external_credit_target_code_id
    WHERE ec.user_id = $1
      AND ec.deleted_at IS NULL
      AND (
        ec.registered_upstream_at IS NOT NULL
        OR ec.reported_at IS NOT NULL
      )
      AND (
        code.id = $2
        OR UPPER(TRIM(code.uh_course_code)) = UPPER(TRIM($3))
      )
  ) AS "exists!"
        "#,
        user_id,
        credit_unit_id,
        course_code,
        &CreditRegistrationState::SUCCESS_STATES as &[CreditRegistrationState],
    )
    .fetch_one(conn)
    .await?;
    Ok(res)
}
