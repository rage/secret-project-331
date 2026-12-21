//! Audit of manual actions on the credit registration pipeline.
//!
//! Separate from `credit_registration_events` because the targets are often not registrations at
//! all: a phase, a course module, a mooc.fi target, a student-number link. Item-targeted actions
//! write both tables.
use std::collections::HashMap;

use utoipa::ToSchema;

use crate::credit_registrations::CreditRegistrationState;
use crate::prelude::*;

pub const GLOBAL_ADMIN_ROLE: &str = "global_admin";
pub const COURSE_TEACHER_ROLE: &str = "course_teacher";

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone, Copy, Hash, Type, ToSchema)]
#[sqlx(
    type_name = "credit_registration_admin_action",
    rename_all = "snake_case"
)]
#[serde(rename_all = "snake_case")]
pub enum CreditRegistrationAdminAction {
    RetryItem,
    RetryFailedForCourse,
    ForceRecheck,
    MarkResolved,
    RequeueBatch,
    TransitionItem,
    CancelRegistration,
    PauseCourseModule,
    ResumeCourseModule,
    PausePhase,
    ResumePhase,
    RunPhaseNow,
    ResendLinkEmail,
    UnlinkStudentNumber,
    ManualLinkStudentNumber,
    OverrideRateCap,
    RequestEnrolmentListFetch,
    DismissStudyRegistryConflict,
    /// Took a registration off the Needs attention queue; `details.attention_reasons` holds what the
    /// dismissal covers. Not `mark_resolved`, which clears the pipeline's own flag.
    DismissAttention,
    /// A note on a registration for whoever handles it next; the note is the `reason`.
    AddNote,
    /// Created or edited a mooc.fi target.
    ConfigureExternalCreditTarget,
    PauseExternalCreditTarget,
    ResumeExternalCreditTarget,
    /// Recorded that Sisu shows no enrollment behind the student's press.
    MarkNotEnrolled,
    /// Recorded that the student enrolled on another course.
    MarkWrongCourse,
    WithdrawEnrolmentVerdict,
    /// Canceled a registration because the credits come some other way.
    CancelHandledAnotherWay,
    /// Sent the instructions for removing a student number from an older account.
    SendOldAccountInstructions,
    /// Turned on or off that a module's registrations end as an assessment item attainment.
    SetCourseModulePartialAttainment,
    /// Judged the student likely to be ignoring linking emails and sent a fresh link past the caps;
    /// `details` says how the judgment was reached.
    MarkLikelyIgnoringLinkingEmails,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone, Copy, Hash, Type, ToSchema)]
#[sqlx(
    type_name = "credit_registration_admin_action_target",
    rename_all = "snake_case"
)]
#[serde(rename_all = "snake_case")]
pub enum CreditRegistrationAdminActionTarget {
    CreditRegistration,
    CourseModule,
    Course,
    Phase,
    VerifiedStudentNumber,
    StudentNumberVerificationToken,
    RosterSchedule,
    StudyRegistryStudentNumberConflict,
    ExternalCreditTarget,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct CreditRegistrationAdminActionRecord {
    pub id: Uuid,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
    pub action: CreditRegistrationAdminAction,
    pub target_kind: CreditRegistrationAdminActionTarget,
    pub target_id: Option<Uuid>,
    pub target_phase: Option<String>,
    pub actor_user_id: Uuid,
    pub actor_role: String,
    pub actor_course_id: Option<Uuid>,
    pub reason: Option<String>,
    pub before_state: Option<CreditRegistrationState>,
    pub after_state: Option<CreditRegistrationState>,
    pub details: Option<serde_json::Value>,
    pub affected_row_count: Option<i32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct NewCreditRegistrationAdminAction {
    pub action: CreditRegistrationAdminAction,
    pub target_kind: CreditRegistrationAdminActionTarget,
    /// `None` only for phase targets, which are keyed by `target_phase`.
    pub target_id: Option<Uuid>,
    pub target_phase: Option<String>,
    pub actor_user_id: Uuid,
    /// `global_admin` or `course_teacher`.
    pub actor_role: String,
    /// The course whose edit permission authorised a teacher action.
    pub actor_course_id: Option<Uuid>,
    pub reason: Option<String>,
    pub before_state: Option<CreditRegistrationState>,
    pub after_state: Option<CreditRegistrationState>,
    /// Scrub before passing if this ever carries a Suotar payload.
    pub details: Option<serde_json::Value>,
    pub affected_row_count: Option<i32>,
}

impl NewCreditRegistrationAdminAction {
    /// The fields every call site names; everything else defaults to `None` and is overridden with
    /// struct-update syntax where it varies, the same way [`crate::credit_registrations::Transition`]
    /// is built from [`crate::credit_registrations::Transition::to`].
    pub fn new(
        action: CreditRegistrationAdminAction,
        target_kind: CreditRegistrationAdminActionTarget,
        actor_user_id: Uuid,
        actor_role: &str,
    ) -> Self {
        Self {
            action,
            target_kind,
            target_id: None,
            target_phase: None,
            actor_user_id,
            actor_role: actor_role.to_string(),
            actor_course_id: None,
            reason: None,
            before_state: None,
            after_state: None,
            details: None,
            affected_row_count: None,
        }
    }
}

/// Call in the same transaction as the effect it audits.
pub async fn record(
    conn: &mut PgConnection,
    new: &NewCreditRegistrationAdminAction,
) -> ModelResult<Uuid> {
    let res = sqlx::query!(
        r#"
INSERT INTO credit_registration_admin_actions (
    action,
    target_kind,
    target_id,
    target_phase,
    actor_user_id,
    actor_role,
    actor_course_id,
    reason,
    before_state,
    after_state,
    details,
    affected_row_count
  )
VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)
RETURNING id
        "#,
        new.action as CreditRegistrationAdminAction,
        new.target_kind as CreditRegistrationAdminActionTarget,
        new.target_id,
        new.target_phase,
        new.actor_user_id,
        new.actor_role,
        new.actor_course_id,
        new.reason,
        new.before_state as Option<CreditRegistrationState>,
        new.after_state as Option<CreditRegistrationState>,
        new.details,
        new.affected_row_count,
    )
    .fetch_one(conn)
    .await?;
    Ok(res.id)
}

/// One registration's audit row in [`record_per_registration`].
#[derive(Debug, Clone, PartialEq)]
pub struct RegistrationAuditRow {
    pub credit_registration_id: Uuid,
    pub before_state: Option<CreditRegistrationState>,
    pub after_state: Option<CreditRegistrationState>,
    /// This registration's own facts; whatever the batch shares goes in once per row, not as a
    /// list of the other rows.
    pub details: serde_json::Value,
}

/// One registration-targeted audit row per changed registration of a batch action, in one round
/// trip. Call in the same transaction as the effect; an empty `rows` writes nothing.
pub async fn record_per_registration(
    conn: &mut PgConnection,
    action: CreditRegistrationAdminAction,
    actor_user_id: Uuid,
    actor_role: &str,
    reason: Option<&str>,
    rows: &[RegistrationAuditRow],
) -> ModelResult<()> {
    if rows.is_empty() {
        return Ok(());
    }
    let ids: Vec<Uuid> = rows.iter().map(|row| row.credit_registration_id).collect();
    let before_states: Vec<Option<CreditRegistrationState>> =
        rows.iter().map(|row| row.before_state).collect();
    let after_states: Vec<Option<CreditRegistrationState>> =
        rows.iter().map(|row| row.after_state).collect();
    let details: Vec<serde_json::Value> = rows.iter().map(|row| row.details.clone()).collect();
    sqlx::query!(
        r#"
INSERT INTO credit_registration_admin_actions (
    action,
    target_kind,
    target_id,
    actor_user_id,
    actor_role,
    reason,
    before_state,
    after_state,
    details,
    affected_row_count
  )
SELECT $1,
  'credit_registration',
  row.target_id,
  $2,
  $3,
  $4,
  row.before_state,
  row.after_state,
  row.details,
  1
FROM UNNEST(
    $5::uuid [],
    $6::credit_registration_state [],
    $7::credit_registration_state [],
    $8::jsonb []
  ) AS row(target_id, before_state, after_state, details)
        "#,
        action as CreditRegistrationAdminAction,
        actor_user_id,
        actor_role,
        reason,
        &ids,
        &before_states as &[Option<CreditRegistrationState>],
        &after_states as &[Option<CreditRegistrationState>],
        &details,
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// Backs the per-actor guard on the teacher resend endpoint: one person's actions of one kind in a
/// window.
pub async fn count_by_actor_since(
    conn: &mut PgConnection,
    actor_user_id: Uuid,
    action: CreditRegistrationAdminAction,
    since: DateTime<Utc>,
) -> ModelResult<i64> {
    let count = sqlx::query_scalar!(
        r#"
SELECT COUNT(*) AS "count!"
FROM credit_registration_admin_actions
WHERE actor_user_id = $1
  AND action = $2
  AND created_at >= $3
  AND deleted_at IS NULL
        "#,
        actor_user_id,
        action as CreditRegistrationAdminAction,
        since,
    )
    .fetch_one(conn)
    .await?;
    Ok(count)
}

/// A linking email an admin or a teacher sent by hand: a `resend_link_email` action that queued one.
#[derive(Debug, Clone, PartialEq)]
pub struct ManualLinkingEmailSend {
    pub sent_at: DateTime<Utc>,
    pub student_number: Option<String>,
    /// The registration whose student the email was a guess for.
    pub credit_registration_id: Option<Uuid>,
    pub sent_by_user_id: Uuid,
    pub sent_by_first_name: Option<String>,
    pub sent_by_last_name: Option<String>,
    pub sent_by_email: Option<String>,
    /// In full. `None` when the action recorded no address and no ledger row matched it.
    pub emailed_to: Option<String>,
}

/// The linking emails sent by hand for these courses or mooc.fi targets, newest first.
///
/// An action without `details.emailed_to`, as the earliest ones are, is matched to the ledger row its
/// send claimed: the newest one for the same course and student number claimed at most a minute before
/// the action. The per person and course quiet period leaves no other row in that window.
pub async fn get_manual_linking_email_sends(
    conn: &mut PgConnection,
    source_ids: &[Uuid],
) -> ModelResult<Vec<ManualLinkingEmailSend>> {
    let res = sqlx::query_as!(
        ManualLinkingEmailSend,
        r#"
SELECT a.created_at AS sent_at,
  a.details->>'student_number' AS "student_number?",
  CASE
    WHEN a.details->>'credit_registration_id' ~ '^[0-9a-fA-F-]{36}$' THEN (a.details->>'credit_registration_id')::uuid
  END AS "credit_registration_id?",
  a.actor_user_id AS sent_by_user_id,
  ud.first_name AS "sent_by_first_name?",
  ud.last_name AS "sent_by_last_name?",
  ud.email AS "sent_by_email?",
  COALESCE(a.details->>'emailed_to', claimed.emailed_to) AS "emailed_to?"
FROM credit_registration_admin_actions a
  LEFT JOIN user_details ud ON ud.user_id = a.actor_user_id
  LEFT JOIN LATERAL (
    SELECT e.emailed_to
    FROM credit_registration_account_linking_emails e
    WHERE a.details->>'emailed_to' IS NULL
      AND (
        e.course_id = a.target_id
        OR e.external_credit_target_id = a.target_id
      )
      AND e.student_number = a.details->>'student_number'
      AND e.sent_at <= a.created_at
      AND e.sent_at > a.created_at - INTERVAL '1 minute'
    ORDER BY e.sent_at DESC
    LIMIT 1
  ) claimed ON TRUE
WHERE a.target_kind IN ('course', 'external_credit_target')
  AND a.target_id = ANY($1)
  AND a.action = 'resend_link_email'
  AND a.details->>'outcome' = 'queued'
  AND a.deleted_at IS NULL
ORDER BY a.created_at DESC,
  a.id
        "#,
        source_ids,
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

/// A note an admin left on a registration for whoever handles it next.
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct CreditRegistrationNote {
    pub id: Uuid,
    pub credit_registration_id: Uuid,
    pub created_at: DateTime<Utc>,
    pub note: String,
    pub written_by_user_id: Uuid,
    pub written_by_first_name: Option<String>,
    pub written_by_last_name: Option<String>,
    pub written_by_email: Option<String>,
}

/// The notes on these registrations, newest first.
pub async fn get_notes_by_registrations(
    conn: &mut PgConnection,
    credit_registration_ids: &[Uuid],
) -> ModelResult<Vec<CreditRegistrationNote>> {
    let res = sqlx::query_as!(
        CreditRegistrationNote,
        r#"
SELECT a.id,
  a.target_id AS "credit_registration_id!",
  a.created_at,
  a.reason AS "note!",
  a.actor_user_id AS written_by_user_id,
  ud.first_name AS "written_by_first_name?",
  ud.last_name AS "written_by_last_name?",
  ud.email AS "written_by_email?"
FROM credit_registration_admin_actions a
  LEFT JOIN user_details ud ON ud.user_id = a.actor_user_id
WHERE a.target_kind = 'credit_registration'
  AND a.target_id = ANY($1)
  AND a.action = 'add_note'
  AND a.reason IS NOT NULL
  AND a.deleted_at IS NULL
ORDER BY a.created_at DESC,
  a.id
        "#,
        credit_registration_ids,
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

/// The newest note or hand-sent linking email per registration among `credit_registration_ids`;
/// the sends are looked for under `source_ids`, the registrations' courses or mooc.fi targets.
pub async fn get_latest_reaction_times(
    conn: &mut PgConnection,
    credit_registration_ids: &[Uuid],
    source_ids: &[Uuid],
) -> ModelResult<HashMap<Uuid, DateTime<Utc>>> {
    let rows = sqlx::query!(
        r#"
SELECT reaction.credit_registration_id AS "credit_registration_id!",
  MAX(reaction.created_at) AS "reacted_at!"
FROM (
    SELECT a.target_id AS credit_registration_id,
      a.created_at
    FROM credit_registration_admin_actions a
    WHERE a.target_kind = 'credit_registration'
      AND a.target_id = ANY($1)
      AND a.action = 'add_note'
      AND a.reason IS NOT NULL
      AND a.deleted_at IS NULL
    UNION ALL
    SELECT CASE
        WHEN a.details->>'credit_registration_id' ~ '^[0-9a-fA-F-]{36}$' THEN (a.details->>'credit_registration_id')::uuid
      END,
      a.created_at
    FROM credit_registration_admin_actions a
    WHERE a.target_kind IN ('course', 'external_credit_target')
      AND a.target_id = ANY($2)
      AND a.action = 'resend_link_email'
      AND a.details->>'outcome' = 'queued'
      AND a.deleted_at IS NULL
  ) reaction
WHERE reaction.credit_registration_id = ANY($1)
GROUP BY reaction.credit_registration_id
        "#,
        credit_registration_ids,
        source_ids,
    )
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| (row.credit_registration_id, row.reacted_at))
        .collect())
}

/// The distinct reasons given for `action`, most recently used first.
pub async fn get_earlier_reasons(
    conn: &mut PgConnection,
    action: CreditRegistrationAdminAction,
    limit: i64,
) -> ModelResult<Vec<String>> {
    let res = sqlx::query_scalar!(
        r#"
SELECT TRIM(reason) AS "reason!"
FROM credit_registration_admin_actions
WHERE action = $1
  AND TRIM(reason) <> ''
  AND deleted_at IS NULL
GROUP BY TRIM(reason)
ORDER BY MAX(created_at) DESC
LIMIT $2
        "#,
        action as CreditRegistrationAdminAction,
        limit,
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

/// The narrowings the Audit tab applies, all of them in SQL.
#[derive(Debug, Clone, Default)]
pub struct CreditRegistrationAdminActionFilters<'a> {
    pub actions: Option<&'a [CreditRegistrationAdminAction]>,
    pub actor_user_id: Option<Uuid>,
    /// `global_admin` or `course_teacher`. An admin and a teacher acting on the same course are
    /// otherwise indistinguishable.
    pub actor_role: Option<&'a str>,
    pub target_kind: Option<CreditRegistrationAdminActionTarget>,
    pub target_id: Option<Uuid>,
    pub target_phase: Option<&'a str>,
    /// Every action about this student, whatever its target: their registrations, their student
    /// number links and tokens, and actions that name them or their student number in `details`.
    pub user_id: Option<Uuid>,
    /// Matches the course a teacher's permission authorised and a course-targeted action alike, or
    /// a mooc.fi target and the actions targeting it.
    pub course_id: Option<Uuid>,
    pub from: Option<DateTime<Utc>>,
    pub to: Option<DateTime<Utc>>,
}

/// One action with its actor named and the page's total attached.
#[derive(Debug, Clone, PartialEq)]
pub struct CreditRegistrationAdminActionListRow {
    pub action: CreditRegistrationAdminActionRecord,
    pub actor_first_name: Option<String>,
    pub actor_last_name: Option<String>,
    pub actor_email: Option<String>,
    /// The course the action was about: the one a teacher's permission authorised, the one a
    /// course-targeted action names, or the one a targeted registration belongs to. For a mooc.fi
    /// target, or a registration under one, "mooc.fi: " and the target's name.
    pub course_name: Option<String>,
    /// The student a registration- or link-targeted action was about. `None` for a phase, a course
    /// or a module, which are about nobody in particular.
    pub target_user_id: Option<Uuid>,
    pub target_first_name: Option<String>,
    pub target_last_name: Option<String>,
    /// In full, like the actor's.
    pub target_email: Option<String>,
    pub total_count: i64,
}

/// A page of the global action log, newest first, covering both actor kinds.
pub async fn get_page(
    conn: &mut PgConnection,
    filters: &CreditRegistrationAdminActionFilters<'_>,
    limit: i64,
    offset: i64,
) -> ModelResult<Vec<CreditRegistrationAdminActionListRow>> {
    let rows = sqlx::query!(
        r#"
SELECT a.id,
  a.created_at,
  a.updated_at,
  a.deleted_at,
  a.action AS "action!: CreditRegistrationAdminAction",
  a.target_kind AS "target_kind!: CreditRegistrationAdminActionTarget",
  a.target_id,
  a.target_phase,
  a.actor_user_id,
  a.actor_role,
  a.actor_course_id,
  a.reason,
  a.before_state AS "before_state?: CreditRegistrationState",
  a.after_state AS "after_state?: CreditRegistrationState",
  a.details,
  a.affected_row_count,
  ud.first_name AS "actor_first_name?",
  ud.last_name AS "actor_last_name?",
  ud.email AS "actor_email?",
  COALESCE(c.name, 'mooc.fi: ' || t.name) AS "course_name?",
  target_user.user_id AS "target_user_id?",
  tud.first_name AS "target_first_name?",
  tud.last_name AS "target_last_name?",
  tud.email AS "target_email?",
  COUNT(*) OVER () AS "total_count!"
FROM credit_registration_admin_actions a
  LEFT JOIN user_details ud ON ud.user_id = a.actor_user_id
  LEFT JOIN credit_registrations tcr ON tcr.id = a.target_id
  AND a.target_kind = 'credit_registration'
  LEFT JOIN verified_student_numbers tvsn ON tvsn.id = a.target_id
  AND a.target_kind = 'verified_student_number'
  LEFT JOIN student_number_verification_tokens ttok ON ttok.id = a.target_id
  AND a.target_kind = 'student_number_verification_token'
  LEFT JOIN study_registry_student_number_conflicts tconf ON tconf.id = a.target_id
  AND a.target_kind = 'study_registry_student_number_conflict'
  CROSS JOIN LATERAL (
    SELECT COALESCE(
        tcr.user_id,
        tvsn.user_id,
        ttok.claimed_by_user_id,
        tconf.user_id,
        CASE
          WHEN a.details->>'user_id' ~ '^[0-9a-fA-F-]{36}$' THEN (a.details->>'user_id')::uuid
        END
      ) AS user_id
  ) target_user
  LEFT JOIN user_details tud ON tud.user_id = target_user.user_id
  LEFT JOIN courses c ON c.id = COALESCE(
    a.actor_course_id,
    tcr.course_id,
    CASE
      WHEN a.target_kind = 'course' THEN a.target_id
    END
  )
  LEFT JOIN external_credit_targets t ON c.id IS NULL
  AND t.id = COALESCE(
    tcr.external_credit_target_id,
    CASE
      WHEN a.target_kind = 'external_credit_target' THEN a.target_id
    END
  )
WHERE a.deleted_at IS NULL
  AND (
    $1::credit_registration_admin_action [] IS NULL
    OR a.action = ANY($1)
  )
  AND ($2::uuid IS NULL OR a.actor_user_id = $2)
  AND ($3::text IS NULL OR a.actor_role = $3)
  AND (
    $4::credit_registration_admin_action_target IS NULL
    OR a.target_kind = $4
  )
  AND ($5::uuid IS NULL OR a.target_id = $5)
  AND ($6::text IS NULL OR a.target_phase = $6)
  AND (
    $7::uuid IS NULL
    OR a.actor_course_id = $7
    OR (
      a.target_kind IN ('course', 'external_credit_target')
      AND a.target_id = $7
    )
  )
  AND ($8::timestamptz IS NULL OR a.created_at >= $8)
  AND ($9::timestamptz IS NULL OR a.created_at <= $9)
  AND (
    $12::uuid IS NULL
    OR target_user.user_id = $12
    OR a.details->>'student_number' IN (
      SELECT linked.student_number
      FROM verified_student_numbers linked
      WHERE linked.user_id = $12
    )
  )
ORDER BY a.created_at DESC,
  a.id
LIMIT $10 OFFSET $11
        "#,
        filters.actions as Option<&[CreditRegistrationAdminAction]>,
        filters.actor_user_id,
        filters.actor_role,
        filters.target_kind as Option<CreditRegistrationAdminActionTarget>,
        filters.target_id,
        filters.target_phase,
        filters.course_id,
        filters.from,
        filters.to,
        limit,
        offset,
        filters.user_id,
    )
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| CreditRegistrationAdminActionListRow {
            actor_first_name: row.actor_first_name,
            actor_last_name: row.actor_last_name,
            actor_email: row.actor_email,
            course_name: row.course_name,
            target_user_id: row.target_user_id,
            target_first_name: row.target_first_name,
            target_last_name: row.target_last_name,
            target_email: row.target_email,
            total_count: row.total_count,
            action: CreditRegistrationAdminActionRecord {
                id: row.id,
                created_at: row.created_at,
                updated_at: row.updated_at,
                deleted_at: row.deleted_at,
                action: row.action,
                target_kind: row.target_kind,
                target_id: row.target_id,
                target_phase: row.target_phase,
                actor_user_id: row.actor_user_id,
                actor_role: row.actor_role,
                actor_course_id: row.actor_course_id,
                reason: row.reason,
                before_state: row.before_state,
                after_state: row.after_state,
                details: row.details,
                affected_row_count: row.affected_row_count,
            },
        })
        .collect())
}

pub async fn get_by_actor(
    conn: &mut PgConnection,
    actor_user_id: Uuid,
    limit: i64,
) -> ModelResult<Vec<CreditRegistrationAdminActionRecord>> {
    let res = sqlx::query_as!(
        CreditRegistrationAdminActionRecord,
        r#"
SELECT *
FROM credit_registration_admin_actions
WHERE actor_user_id = $1
  AND deleted_at IS NULL
ORDER BY created_at DESC
LIMIT $2
        "#,
        actor_user_id,
        limit,
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}
