//! What an admin found when checking a student's enrollment in Sisu by hand.
//!
//! A `not_enrolled` or `wrong_course` verdict answers a student's "Yes, I have enrolled" press
//! without clearing it: the press is per completion, and the verdict is per course code. While the
//! verdict stands, the press does not count anywhere, the row is off the Needs attention queue and
//! the student sees a notice. It ends when the student presses again, when an admin withdraws it,
//! or when an automatic check finds the enrollment; the `credit_registration_standing_verdicts`
//! view is the one definition of that.

use headless_lms_utils::strings::non_empty_trimmed;
use utoipa::ToSchema;

use crate::credit_registrations::SubjectId;
use crate::prelude::*;

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone, Copy, Hash, Type, ToSchema)]
#[sqlx(
    type_name = "credit_registration_verdict_kind",
    rename_all = "snake_case"
)]
#[serde(rename_all = "snake_case")]
pub enum CreditRegistrationVerdictKind {
    NotEnrolled,
    /// Enrolled on another course than the registration's code.
    WrongCourse,
    /// The credits come some other way; recorded when the registration is canceled for it.
    HandledAnotherWay,
}

impl CreditRegistrationVerdictKind {
    /// The kinds that answer a press and stand until something ends them.
    pub const ENROLMENT_KINDS: [Self; 2] = [Self::NotEnrolled, Self::WrongCourse];
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct CreditRegistrationVerdict {
    pub id: Uuid,
    pub credit_registration_id: Uuid,
    pub kind: CreditRegistrationVerdictKind,
    /// When the admin checked; the date the student is told.
    pub created_at: DateTime<Utc>,
    pub recorded_by_user_id: Uuid,
    pub recorded_by_first_name: Option<String>,
    pub recorded_by_last_name: Option<String>,
    /// To the student, exactly as written.
    pub message: Option<String>,
    /// On `wrong_course` only: the course the student enrolled on, as the admin wrote it.
    pub wrong_course: Option<String>,
    pub email_delivery_id: Option<Uuid>,
    /// When the student pressed again.
    pub cleared_at: Option<DateTime<Utc>>,
    pub withdrawn_at: Option<DateTime<Utc>>,
    pub withdrawn_by_user_id: Option<Uuid>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct NewCreditRegistrationVerdict<'a> {
    pub credit_registration_id: Uuid,
    pub kind: CreditRegistrationVerdictKind,
    pub recorded_by_user_id: Uuid,
    /// Blank counts as none.
    pub message: Option<&'a str>,
    /// Required on `wrong_course`, refused on every other kind.
    pub wrong_course: Option<&'a str>,
}

/// Records a verdict. Call in the transaction that records the audit action.
///
/// The caller checks first that the row has a standing press, which a standing verdict hides, so a
/// row never holds two standing verdicts.
pub async fn insert(
    conn: &mut PgConnection,
    new: &NewCreditRegistrationVerdict<'_>,
) -> ModelResult<CreditRegistrationVerdict> {
    let id = sqlx::query_scalar!(
        r#"
INSERT INTO credit_registration_verdicts (
    credit_registration_id,
    kind,
    recorded_by_user_id,
    message,
    wrong_course
  )
VALUES ($1, $2, $3, $4, $5)
RETURNING id
        "#,
        new.credit_registration_id,
        new.kind as CreditRegistrationVerdictKind,
        new.recorded_by_user_id,
        new.message.and_then(non_empty_trimmed),
        new.wrong_course.and_then(non_empty_trimmed),
    )
    .fetch_one(&mut *conn)
    .await?;
    get_by_id(conn, id).await
}

/// The verdict with `id`, with the recorder's name.
pub async fn get_by_id(
    conn: &mut PgConnection,
    id: Uuid,
) -> ModelResult<CreditRegistrationVerdict> {
    let res = sqlx::query_as!(
        CreditRegistrationVerdict,
        r#"
SELECT v.id,
  v.credit_registration_id,
  v.kind AS "kind: _",
  v.created_at,
  v.recorded_by_user_id,
  ud.first_name AS "recorded_by_first_name?",
  ud.last_name AS "recorded_by_last_name?",
  v.message,
  v.wrong_course,
  v.email_delivery_id,
  v.cleared_at,
  v.withdrawn_at,
  v.withdrawn_by_user_id
FROM credit_registration_verdicts v
  LEFT JOIN user_details ud ON ud.user_id = v.recorded_by_user_id
WHERE v.id = $1
  AND v.deleted_at IS NULL
        "#,
        id,
    )
    .fetch_one(conn)
    .await?;
    Ok(res)
}

/// Links the email that told the student to the verdict.
pub async fn set_email_delivery_id(
    conn: &mut PgConnection,
    id: Uuid,
    email_delivery_id: Uuid,
) -> ModelResult<()> {
    sqlx::query!(
        r#"
UPDATE credit_registration_verdicts
SET email_delivery_id = $2
WHERE id = $1
  AND deleted_at IS NULL
        "#,
        id,
        email_delivery_id,
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// The standing verdicts of these registrations, at most one each.
pub async fn get_standing_by_registration_ids(
    conn: &mut PgConnection,
    credit_registration_ids: &[Uuid],
) -> ModelResult<Vec<CreditRegistrationVerdict>> {
    let res = sqlx::query_as!(
        CreditRegistrationVerdict,
        r#"
SELECT v.id AS "id!",
  v.credit_registration_id AS "credit_registration_id!",
  v.kind AS "kind!: _",
  v.created_at AS "created_at!",
  v.recorded_by_user_id AS "recorded_by_user_id!",
  ud.first_name AS "recorded_by_first_name?",
  ud.last_name AS "recorded_by_last_name?",
  v.message,
  v.wrong_course,
  v.email_delivery_id,
  v.cleared_at,
  v.withdrawn_at,
  v.withdrawn_by_user_id
FROM credit_registration_standing_verdicts v
  LEFT JOIN user_details ud ON ud.user_id = v.recorded_by_user_id
WHERE v.credit_registration_id = ANY($1)
ORDER BY v.created_at DESC
        "#,
        credit_registration_ids,
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

/// A standing verdict as the student and the teacher see it: no word of who recorded it.
#[derive(Debug, Clone, PartialEq)]
pub struct StandingVerdictNotice {
    pub credit_registration_id: Uuid,
    pub kind: CreditRegistrationVerdictKind,
    pub created_at: DateTime<Utc>,
    pub message: Option<String>,
    pub wrong_course: Option<String>,
}

/// [`get_standing_by_registration_ids`] without the recorder, for the student's and the teacher's
/// views.
pub async fn get_standing_notices_by_registration_ids(
    conn: &mut PgConnection,
    credit_registration_ids: &[Uuid],
) -> ModelResult<Vec<StandingVerdictNotice>> {
    let res = sqlx::query_as!(
        StandingVerdictNotice,
        r#"
SELECT v.credit_registration_id AS "credit_registration_id!",
  v.kind AS "kind!: _",
  v.created_at AS "created_at!",
  v.message,
  v.wrong_course
FROM credit_registration_standing_verdicts v
WHERE v.credit_registration_id = ANY($1)
ORDER BY v.created_at DESC
        "#,
        credit_registration_ids,
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

/// Every verdict on these registrations, standing or not, newest first: the admin-only history.
pub async fn get_by_registration_ids(
    conn: &mut PgConnection,
    credit_registration_ids: &[Uuid],
) -> ModelResult<Vec<CreditRegistrationVerdict>> {
    let res = sqlx::query_as!(
        CreditRegistrationVerdict,
        r#"
SELECT v.id,
  v.credit_registration_id,
  v.kind AS "kind: _",
  v.created_at,
  v.recorded_by_user_id,
  ud.first_name AS "recorded_by_first_name?",
  ud.last_name AS "recorded_by_last_name?",
  v.message,
  v.wrong_course,
  v.email_delivery_id,
  v.cleared_at,
  v.withdrawn_at,
  v.withdrawn_by_user_id
FROM credit_registration_verdicts v
  LEFT JOIN user_details ud ON ud.user_id = v.recorded_by_user_id
WHERE v.credit_registration_id = ANY($1)
  AND v.deleted_at IS NULL
ORDER BY v.created_at DESC
        "#,
        credit_registration_ids,
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

/// [`get_by_registration_ids`] narrowed to one kind.
pub async fn get_by_registration_ids_and_kind(
    conn: &mut PgConnection,
    credit_registration_ids: &[Uuid],
    kind: CreditRegistrationVerdictKind,
) -> ModelResult<Vec<CreditRegistrationVerdict>> {
    let res = sqlx::query_as!(
        CreditRegistrationVerdict,
        r#"
SELECT v.id,
  v.credit_registration_id,
  v.kind AS "kind: _",
  v.created_at,
  v.recorded_by_user_id,
  ud.first_name AS "recorded_by_first_name?",
  ud.last_name AS "recorded_by_last_name?",
  v.message,
  v.wrong_course,
  v.email_delivery_id,
  v.cleared_at,
  v.withdrawn_at,
  v.withdrawn_by_user_id
FROM credit_registration_verdicts v
  LEFT JOIN user_details ud ON ud.user_id = v.recorded_by_user_id
WHERE v.credit_registration_id = ANY($1)
  AND v.kind = $2
  AND v.deleted_at IS NULL
ORDER BY v.created_at DESC
        "#,
        credit_registration_ids,
        kind as CreditRegistrationVerdictKind,
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

/// The registrations with a standing verdict of one of `kinds`, for narrowing a list.
pub async fn get_standing_registration_ids(
    conn: &mut PgConnection,
    kinds: &[CreditRegistrationVerdictKind],
) -> ModelResult<Vec<Uuid>> {
    let res = sqlx::query_scalar!(
        r#"
SELECT credit_registration_id AS "credit_registration_id!"
FROM credit_registration_standing_verdicts
WHERE kind = ANY($1)
        "#,
        kinds as &[CreditRegistrationVerdictKind],
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

/// Which of these registrations were canceled because the credits are handled another way.
pub async fn get_handled_another_way_registration_ids(
    conn: &mut PgConnection,
    credit_registration_ids: &[Uuid],
) -> ModelResult<Vec<Uuid>> {
    let res = sqlx::query_scalar!(
        r#"
SELECT DISTINCT v.credit_registration_id
FROM credit_registration_verdicts v
  JOIN credit_registrations cr ON cr.id = v.credit_registration_id
WHERE v.credit_registration_id = ANY($1)
  AND v.kind = 'handled_another_way'
  AND v.deleted_at IS NULL
  AND cr.state = 'cancelled'
        "#,
        credit_registration_ids,
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

/// Whether a verdict stands on the live registration of `subject`.
pub async fn has_standing_by_subject(
    conn: &mut PgConnection,
    subject: SubjectId,
) -> ModelResult<bool> {
    let res = sqlx::query_scalar!(
        r#"
SELECT EXISTS (
    SELECT 1
    FROM credit_registration_standing_verdicts v
      JOIN credit_registrations cr ON cr.id = v.credit_registration_id
    WHERE cr.subject_id = $1
  ) AS "exists!"
        "#,
        subject.id(),
    )
    .fetch_one(conn)
    .await?;
    Ok(res)
}

/// Ends every standing verdict on `subject`'s registrations: the student pressed "Yes, I have
/// enrolled" again. Returns how many it ended.
pub async fn clear_standing_by_subject(
    conn: &mut PgConnection,
    subject: SubjectId,
) -> ModelResult<u64> {
    let res = sqlx::query!(
        r#"
UPDATE credit_registration_verdicts
SET cleared_at = now()
WHERE id IN (
    SELECT v.id
    FROM credit_registration_standing_verdicts v
      JOIN credit_registrations cr ON cr.id = v.credit_registration_id
    WHERE cr.subject_id = $1
  )
        "#,
        subject.id(),
    )
    .execute(conn)
    .await?;
    Ok(res.rows_affected())
}

/// Withdraws the registration's standing verdict, which makes the student's press count again.
/// `None` when no verdict stands.
pub async fn withdraw_standing(
    conn: &mut PgConnection,
    credit_registration_id: Uuid,
    withdrawn_by_user_id: Uuid,
) -> ModelResult<Option<CreditRegistrationVerdict>> {
    let id = sqlx::query_scalar!(
        r#"
UPDATE credit_registration_verdicts
SET withdrawn_at = now(),
  withdrawn_by_user_id = $2
WHERE id IN (
    SELECT v.id
    FROM credit_registration_standing_verdicts v
    WHERE v.credit_registration_id = $1
  )
RETURNING id
        "#,
        credit_registration_id,
        withdrawn_by_user_id,
    )
    .fetch_optional(&mut *conn)
    .await?;
    match id {
        Some(id) => Ok(Some(get_by_id(conn, id).await?)),
        None => Ok(None),
    }
}

/// The distinct messages admins wrote to students with a verdict, most recently used first.
pub async fn get_earlier_messages(conn: &mut PgConnection, limit: i64) -> ModelResult<Vec<String>> {
    let res = sqlx::query_scalar!(
        r#"
SELECT TRIM(message) AS "message!"
FROM credit_registration_verdicts
WHERE message IS NOT NULL
  AND deleted_at IS NULL
GROUP BY TRIM(message)
ORDER BY MAX(created_at) DESC
LIMIT $1
        "#,
        limit,
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

/// The distinct courses admins wrote down for `wrong_course` verdicts, most recently used first.
pub async fn get_earlier_wrong_courses(
    conn: &mut PgConnection,
    limit: i64,
) -> ModelResult<Vec<String>> {
    let res = sqlx::query_scalar!(
        r#"
SELECT TRIM(wrong_course) AS "wrong_course!"
FROM credit_registration_verdicts
WHERE wrong_course IS NOT NULL
  AND deleted_at IS NULL
GROUP BY TRIM(wrong_course)
ORDER BY MAX(created_at) DESC
LIMIT $1
        "#,
        limit,
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

/// Which of these registrations have a press a verdict could answer: the student pressed "Yes, I
/// have enrolled" and no verdict stands.
pub async fn get_standing_press_registration_ids(
    conn: &mut PgConnection,
    credit_registration_ids: &[Uuid],
) -> ModelResult<Vec<Uuid>> {
    let res = sqlx::query_scalar!(
        r#"
SELECT cr.id
FROM credit_registrations cr
  JOIN credit_registration_enrolment_routes route ON COALESCE(
    route.course_module_completion_id,
    route.external_completion_id
  ) = cr.subject_id
  AND route.deleted_at IS NULL
WHERE cr.id = ANY($1)
  AND route.enrolment_confirmed_at IS NOT NULL
  AND NOT EXISTS (
    SELECT 1
    FROM credit_registration_standing_verdicts sv
    WHERE sv.credit_registration_id = cr.id
  )
        "#,
        credit_registration_ids,
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}
