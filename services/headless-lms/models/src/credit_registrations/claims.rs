//! Claiming due rows for a worker phase.
//!
//! Every claim takes up to `limit` due rows in its states, the longest due first. The row locks
//! live until the caller's transaction ends, so callers must pass a transaction. Rows on a paused
//! module or mooc.fi target, or on one whose credit registration has been switched off, are never
//! claimed: enforced here so no phase can forget it. Both freeze a row where it stands rather than
//! cancelling it, so switching the unit back on resumes the rows that were already in flight.
//!
//! An unscoped claim (the live background worker) also skips a row whose user (and, if the hold
//! names one, course) has a live row in `credit_registration_test_exclusive_holds`. A scoped claim
//! always ignores holds, so a spec driving its own rows through explicit ticks is unaffected
//! either way.

use crate::prelude::*;
use chrono::TimeDelta;
use secrecy::ExposeSecret;

use super::registration::CreditRegistration;
use super::state::CreditRegistrationState;

/// Which rows a phase iteration may touch. Empty means every row, which is what production runs; a
/// narrowed scope lets a test drive the pipeline for its own course on a shared database.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RegistrationScope {
    /// Leaves out every mooc.fi row, which has no course.
    pub course_id: Option<Uuid>,
    pub external_credit_target_id: Option<Uuid>,
    pub user_id: Option<Uuid>,
    /// The precision escape hatch, for a caller that already knows its ledger rows.
    pub credit_registration_ids: Vec<Uuid>,
}

impl RegistrationScope {
    pub fn is_unscoped(&self) -> bool {
        self.course_id.is_none()
            && self.external_credit_target_id.is_none()
            && self.user_id.is_none()
            && self.credit_registration_ids.is_empty()
    }

    pub fn for_course(course_id: Uuid) -> Self {
        Self {
            course_id: Some(course_id),
            ..Self::default()
        }
    }
}

/// How recently a mooc.fi row's completion must have been read from mooc.fi for import to claim it:
/// nothing is submitted on a copy that may have been deleted or registered elsewhere since.
pub const MOOCFI_IMPORT_MAX_CHECK_AGE: TimeDelta = TimeDelta::hours(2);

/// The states resolve-enrolments looks up from: rows on their way to a first resolve, and rows
/// parked in `no_usable_enrolment` whose next enrolment check is due, which are checked where they
/// stand.
const LOOKUP_STATES: [CreditRegistrationState; 2] = [
    CreditRegistrationState::ReadyToSubmit,
    CreditRegistrationState::NoUsableEnrolment,
];

/// Claims, for the person lookup that precedes resolve-enrolments, the rows
/// [`claim_due_for_resolve`] would take, the later [`EnrolmentCheckGroup`](crate::library::credit_registration::enrolment_check_schedule::EnrolmentCheckGroup) first.
pub async fn claim_due_for_person_lookup(
    conn: &mut PgConnection,
    scope: &RegistrationScope,
    limit: i64,
) -> ModelResult<Vec<CreditRegistration>> {
    claim(conn, &LOOKUP_STATES, scope, limit, ClaimKind::PersonLookup).await
}

/// Claims, for resolve-enrolments, `ready_to_submit` rows and parked rows due an enrolment check,
/// the later [`EnrolmentCheckGroup`](crate::library::credit_registration::enrolment_check_schedule::EnrolmentCheckGroup) first, minus any whose student already has another live row
/// for the same course code, or the same module or target, somewhere between resolving and a known
/// outcome. First pulls slow checks due soon into the batch; see
/// [`crate::library::credit_registration::enrolment_checks::pull_forward_batched_checks`].
///
/// Only one completion per student and course code goes past resolve at a time, whichever module
/// or target it came from, so each is weighed against the outcome of the one before it rather than
/// racing it to the registry; see
/// [`lock_live_successes_for_same_course_code`](super::lock_live_successes_for_same_course_code).
/// Of two such rows claimed together only the first comes back. A parked row sent for a check must
/// be marked with [`claim_enrolment_checks`] before the claim's transaction commits.
pub async fn claim_due_for_resolve(
    conn: &mut PgConnection,
    scope: &RegistrationScope,
    limit: i64,
) -> ModelResult<Vec<CreditRegistration>> {
    crate::library::credit_registration::enrolment_checks::pull_forward_batched_checks(conn, scope)
        .await?;
    let claimed = claim(conn, &LOOKUP_STATES, scope, limit, ClaimKind::Resolve).await?;
    let ids: Vec<Uuid> = claimed.iter().map(|row| row.id).collect();
    let course_codes = get_unit_course_codes(conn, &ids).await?;
    Ok(first_per(
        claimed,
        |row| {
            let unit = match course_codes.get(&row.id) {
                Some(code) => ResolveUnit::CourseCode(code.clone()),
                None => ResolveUnit::CreditUnit(row.credit_unit_id),
            };
            (row.user_id, unit)
        },
        "another attempt for the same student and course code",
    ))
}

/// What resolve serializes a student's attempts on: the course code, or for a unit without one,
/// the unit itself.
#[derive(Debug, PartialEq, Eq, Hash)]
enum ResolveUnit {
    CourseCode(String),
    CreditUnit(Uuid),
}

/// The current course code of each row's unit, normalized as
/// `uq_credit_registrations_person_course_code` compares it. Rows whose unit has none are left out.
async fn get_unit_course_codes(
    conn: &mut PgConnection,
    ids: &[Uuid],
) -> ModelResult<std::collections::HashMap<Uuid, String>> {
    if ids.is_empty() {
        return Ok(std::collections::HashMap::new());
    }
    let rows = sqlx::query!(
        r#"
SELECT cr.id,
  UPPER(TRIM(s.uh_course_code)) AS "course_code!"
FROM credit_registrations cr
  JOIN credit_registration_subjects s ON s.subject_id = cr.subject_id
WHERE cr.id = ANY($1)
  AND NULLIF(TRIM(s.uh_course_code), '') IS NOT NULL
        "#,
        ids,
    )
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| (row.id, row.course_code))
        .collect())
}

/// Keeps parked rows out of every claim while a lookup for them is out, as `resolving_enrolment`
/// does for a row on its first resolve. The answer's [`transition`](super::transition::transition) ends the
/// claim; one a worker died holding expires after
/// [`RESOLVING_RECOVERY_GRACE`](crate::library::credit_registration::backoff::RESOLVING_RECOVERY_GRACE).
/// A no-op for a row in any other state.
pub async fn claim_enrolment_checks(conn: &mut PgConnection, ids: &[Uuid]) -> ModelResult<()> {
    use crate::library::credit_registration::backoff::RESOLVING_RECOVERY_GRACE;
    if ids.is_empty() {
        return Ok(());
    }
    sqlx::query!(
        r#"
UPDATE credit_registrations
SET enrolment_check_claimed_until = now() + $2::interval
WHERE id = ANY($1)
  AND state = 'no_usable_enrolment'
        "#,
        ids,
        RESOLVING_RECOVERY_GRACE as TimeDelta,
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// Claims, for import, `checking_enrolment` rows, minus any whose student and course code already
/// have a submission in flight, which Suotar's hour-old copy of Sisu would not stop from
/// registering twice, and any whose person and course code slot in
/// `uq_credit_registrations_person_course_code` is taken. Of two rows for the same student and
/// course code claimed together only the first comes back; the other stays claimable where it is.
///
/// A row is claimed only while its completion is fully eligible, and a mooc.fi row only while its
/// completion is live and was read from mooc.fi within
/// [`MOOCFI_IMPORT_MAX_CHECK_AGE`]; a stale one waits where it is for the next re-check. One whose
/// code's prerequisite the student does not have yet (`credit_registration_prerequisite_met`)
/// waits where it is too, and is claimed on the first tick after they get it.
pub async fn claim_due_for_import(
    conn: &mut PgConnection,
    scope: &RegistrationScope,
    limit: i64,
) -> ModelResult<Vec<CreditRegistration>> {
    let claimed = claim(
        conn,
        &[CreditRegistrationState::CheckingEnrolment],
        scope,
        limit,
        ClaimKind::Import,
    )
    .await?;
    Ok(first_per(
        claimed,
        |row| {
            (
                row.student_number
                    .as_ref()
                    .map(|number| number.expose_secret().to_string()),
                row.uh_course_code.clone(),
            )
        },
        "another attempt for the same student and course code",
    ))
}

/// The first of the claimed rows per `key`. The claim query holds back a row whose twin is already
/// in flight, but cannot see a twin claimed alongside it; the rows dropped here keep their lock
/// until the claim's transaction ends, and are claimable where they are after it.
fn first_per<K: Eq + std::hash::Hash>(
    claimed: Vec<CreditRegistration>,
    key: impl Fn(&CreditRegistration) -> K,
    twin: &str,
) -> Vec<CreditRegistration> {
    let mut seen = std::collections::HashSet::new();
    claimed
        .into_iter()
        .filter(|row| {
            let is_first = seen.insert(key(row));
            if !is_first {
                debug!(
                    credit_registration_id = %row.id,
                    "Leaving row claimable: {twin} is already in this claim"
                );
            }
            is_first
        })
        .collect()
}

/// The states verify polls from. Withdrawal moves a row out of all of them, which is what stops the
/// polling without any query having to know about withdrawal.
const VERIFY_STATES: [CreditRegistrationState; 3] = [
    CreditRegistrationState::AwaitingVerification,
    CreditRegistrationState::PartiallyRegistered,
    CreditRegistrationState::SubmissionUncertain,
];

/// Which of verify's flows a claim is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerifyFlow {
    /// Rows with a submitted attainment to poll by, and `awaiting_verification` rows stuck without
    /// one.
    Poll,
    /// `submission_uncertain` rows with no submitted attainment id, looked up through
    /// resolve-enrolments instead.
    UncertainRecovery,
}

/// Claims rows for one of verify's flows. Each flow is claimed on its own, so that rows one flow
/// has no allowance to send cannot fill the other's claim.
pub async fn claim_due_for_verify(
    conn: &mut PgConnection,
    flow: VerifyFlow,
    scope: &RegistrationScope,
    limit: i64,
) -> ModelResult<Vec<CreditRegistration>> {
    claim(conn, &VERIFY_STATES, scope, limit, ClaimKind::Verify(flow)).await
}

/// Which caller a claim is for, which decides the rows that hold a row back and the order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ClaimKind {
    /// See [`claim_due_for_verify`].
    Verify(VerifyFlow),
    /// See [`claim_due_for_person_lookup`].
    PersonLookup,
    /// See [`claim_due_for_resolve`].
    Resolve,
    /// See [`claim_due_for_import`].
    Import,
}

/// Shares its eligibility filters with
/// [`count_due_enrolment_checks`](super::count_due_enrolment_checks) and
/// [`pull_forward_batched_checks`](crate::library::credit_registration::enrolment_checks::pull_forward_batched_checks);
/// change all three together.
async fn claim(
    conn: &mut PgConnection,
    states: &[CreditRegistrationState],
    scope: &RegistrationScope,
    limit: i64,
    kind: ClaimKind,
) -> ModelResult<Vec<CreditRegistration>> {
    let ignores_test_holds = !scope.is_unscoped();
    let excludes_twins_in_flight = kind == ClaimKind::Import;
    let waits_behind_other_attempts = kind == ClaimKind::Resolve;
    let orders_by_check_group = matches!(kind, ClaimKind::PersonLookup | ClaimKind::Resolve);
    // `Some(true)` claims only uncertain rows without a submitted attainment, `Some(false)` every
    // other verify row.
    let only_uncertain_without_attainment_id = match kind {
        ClaimKind::Verify(flow) => Some(flow == VerifyFlow::UncertainRecovery),
        _ => None,
    };
    let res = sqlx::query_as!(
        CreditRegistration,
        r#"
WITH due AS (
  SELECT cr.id
  FROM credit_registrations cr
    JOIN credit_registration_active_units au ON au.credit_unit_id = cr.credit_unit_id
    JOIN credit_registration_subjects s ON s.subject_id = cr.subject_id
  WHERE cr.deleted_at IS NULL
    AND cr.superseded_by_id IS NULL
    -- A completion opted out by hand is the pull path's again; only a row already sent carries on.
    AND (
      s.is_on_pipeline
      OR cr.submitted_at IS NOT NULL
    )
    AND cr.state = ANY($1::credit_registration_state [])
    AND cr.next_attempt_at <= now()
    AND (
      cr.enrolment_check_claimed_until IS NULL
      OR cr.enrolment_check_claimed_until <= now()
    )
    AND ($3::uuid IS NULL OR cr.course_id = $3)
    AND ($13::uuid IS NULL OR cr.external_credit_target_id = $13)
    AND ($4::uuid IS NULL OR cr.user_id = $4)
    AND (
      cardinality($5::uuid []) = 0
      OR cr.id = ANY($5::uuid [])
    )
    AND (
      $12::boolean IS NULL
      OR (
        cr.state = 'submission_uncertain'
        AND cr.submitted_attainment_id IS NULL
      ) = $12
    )
    AND (
      $6::boolean
      OR NOT EXISTS (
        SELECT 1
        FROM credit_registration_test_exclusive_holds h
        WHERE h.user_id = cr.user_id
          AND (
            h.course_id IS NULL
            OR h.course_id = cr.course_id
          )
          AND h.held_until > now()
      )
    )
    AND (
      NOT $7::boolean
      OR (
        -- Withdrawal and lost eligibility act on a row only on the next precondition recompute; a
        -- completion deleted or no longer eligible before then must not be sent meanwhile.
        NOT s.is_withdrawn
        AND s.fully_eligible
        AND (
          cr.external_completion_id IS NULL
          OR EXISTS (
            SELECT 1
            FROM external_completions ec
            WHERE ec.id = cr.external_completion_id
              AND ec.upstream_checked_at > now() - $14::interval
          )
        )
        AND NOT EXISTS (
          SELECT 1
          FROM credit_registrations twin
          WHERE twin.student_number = cr.student_number
            AND twin.uh_course_code = cr.uh_course_code
            AND twin.id <> cr.id
            AND twin.deleted_at IS NULL
            AND twin.state = ANY($10::credit_registration_state [])
        )
        -- Mirrors uq_credit_registrations_person_course_code, which moving to submitting would
        -- violate.
        AND NOT EXISTS (
          SELECT 1
          FROM credit_registrations holder
          WHERE holder.sisu_person_id = cr.sisu_person_id
            AND UPPER(TRIM(holder.uh_course_code)) = UPPER(TRIM(cr.uh_course_code))
            AND holder.id <> cr.id
            AND holder.deleted_at IS NULL
            AND holder.superseded_by_id IS NULL
            AND holder.pending_superseded_by_id IS NULL
            AND (
              holder.state = ANY($10::credit_registration_state [])
              OR holder.state = ANY($11::credit_registration_state [])
            )
        )
        AND (
          cr.external_completion_id IS NULL
          OR credit_registration_prerequisite_met(cr)
        )
      )
    )
    AND (
      NOT $8::boolean
      OR NOT EXISTS (
        SELECT 1
        FROM credit_registrations ahead
          JOIN credit_registration_subjects ahead_s ON ahead_s.subject_id = ahead.subject_id
        WHERE ahead.user_id = cr.user_id
          -- Keyed like uq_credit_registrations_person_course_code: an attempt of another unit with
          -- the same code must be weighed against this one's outcome, or once this one registers
          -- it waits behind it in import for good. The frozen code is what an in-flight row is
          -- sent under, even after its unit's code changed.
          AND (
            ahead.credit_unit_id = cr.credit_unit_id
            OR UPPER(TRIM(ahead_s.uh_course_code)) = NULLIF(UPPER(TRIM(s.uh_course_code)), '')
            OR UPPER(TRIM(ahead.uh_course_code)) = NULLIF(UPPER(TRIM(s.uh_course_code)), '')
          )
          AND ahead.id <> cr.id
          AND ahead.deleted_at IS NULL
          AND ahead.superseded_by_id IS NULL
          -- failed_retryable because its backoff may resume it at checking_enrolment or later.
          AND (
            ahead.state IN (
              'resolving_enrolment',
              'checking_enrolment',
              'failed_retryable'
            )
            OR ahead.state = ANY($10::credit_registration_state [])
            OR ahead.enrolment_check_claimed_until > now()
          )
      )
    )
  ORDER BY CASE
      WHEN $9 THEN cr.enrolment_check_group
    END DESC NULLS LAST,
    cr.next_attempt_at
  FOR UPDATE OF cr SKIP LOCKED
  LIMIT $2
)
UPDATE credit_registrations cr
SET last_attempt_at = now()
FROM due
WHERE cr.id = due.id
RETURNING cr.*
        "#,
        states as &[CreditRegistrationState],
        limit,
        scope.course_id,
        scope.user_id,
        &scope.credit_registration_ids,
        ignores_test_holds,
        excludes_twins_in_flight,
        waits_behind_other_attempts,
        orders_by_check_group,
        &CreditRegistrationState::IN_FLIGHT_STATES as &[CreditRegistrationState],
        &CreditRegistrationState::SUCCESS_STATES as &[CreditRegistrationState],
        only_uncertain_without_attainment_id,
        scope.external_credit_target_id,
        MOOCFI_IMPORT_MAX_CHECK_AGE as TimeDelta,
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}
