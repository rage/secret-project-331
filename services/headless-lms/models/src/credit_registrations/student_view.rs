//! The ledger as the student surfaces show it.

use super::registration::is_waiting_for_enrolment;
use super::state::{CreditRegistrationErrorCode, CreditRegistrationState};
use crate::library::credit_registration::PendingPreconditions;
use crate::library::credit_registration::enrolment_check_schedule::EnrolmentCheckSource;
use crate::prelude::*;

/// One ledger row with the course, module or mooc.fi target, and enrolment facts every student view
/// needs, so a status page is one query rather than a fan-out per row.
#[derive(Debug, Clone)]
pub struct StudentCreditRegistration {
    pub id: Uuid,
    /// `None` on a mooc.fi row, as are the slug, module id and course module completion.
    pub course_id: Option<Uuid>,
    /// The course's name, or "mooc.fi: " and the target's name.
    pub course_name: String,
    pub course_slug: Option<String>,
    pub course_module_id: Option<Uuid>,
    /// The module's name, or the mooc.fi code's.
    pub course_module_name: Option<String>,
    /// The module's or mooc.fi code's course code now.
    pub uh_course_code: Option<String>,
    pub ects_credits: Option<f32>,
    pub course_module_completion_id: Option<Uuid>,
    /// Set on a mooc.fi row only, as are `external_credit_target_id` and `moocfi_course_id`.
    pub external_completion_id: Option<Uuid>,
    pub external_credit_target_id: Option<Uuid>,
    /// The mooc.fi course the student's status page for the row is under.
    pub moocfi_course_id: Option<Uuid>,
    /// The completion, whichever kind it is.
    pub subject_id: Uuid,
    pub created_at: DateTime<Utc>,
    pub completion_date: DateTime<Utc>,
    pub state: CreditRegistrationState,
    pub error_code: Option<CreditRegistrationErrorCode>,
    pub next_attempt_at: DateTime<Utc>,
    pub registered_at: Option<DateTime<Utc>>,
    pub sisu_attainment_id: Option<String>,
    /// The number frozen on the row before it was sent, which is the one a student would check a
    /// registration against; `None` until the row leaves `checking_enrolment`.
    pub student_number: Option<DbSecret>,
    pub credits: Option<f32>,
    pub grade_id: Option<String>,
    /// Needed to read `grade_id`: "1" is a pass on the pass/fail scale and a one out of five on the
    /// numeric one.
    pub grade_scale_id: Option<String>,
    pub attempt_number: i32,
    pub superseded_by_id: Option<Uuid>,
    pub superseded_at: Option<DateTime<Utc>>,
    pub enrolment_checked_at: Option<DateTime<Utc>>,
    /// When a check was last asked for; with `enrolment_checked_at`, what the limit on asking again
    /// counts from.
    pub enrolment_check_requested_at: Option<DateTime<Utc>>,
    pub no_usable_enrolment_since: Option<DateTime<Utc>>,
    pub enrolment_check_anchor_at: Option<DateTime<Utc>>,
    pub enrolment_check_source: EnrolmentCheckSource,
    /// Whether an enrolment has been settled on. True without `enrolment_realisation_name` where
    /// Suotar gave the realisation no name, so the step list ticks from this rather than the name.
    pub enrolment_resolved: bool,
    /// The name of the realisation we submitted against, not a Sisu id.
    pub enrolment_realisation_name: Option<String>,
    pub submitted_at: Option<DateTime<Utc>>,
    /// Whether Sisu answered the latest send with an attainment, which verify then looks for.
    pub has_submitted_attainment: bool,
    /// When verify first saw Sisu holding the assessment item attainment without the course unit
    /// attainment; `None` if it never has, or the row has been sent again since.
    pub partially_registered_at: Option<DateTime<Utc>>,
    /// The module's open university enrolment page.
    pub enrolment_link: Option<String>,
    pub completion_eligible: bool,
    pub has_verified_student_number: bool,
    pub course_code_allowed: bool,
    /// See `credit_registration_prerequisite_met`.
    pub prerequisite_met: bool,
    /// Whether the row's module completion awaits integrity review. The row is already reset by
    /// [`get_student_facing_by_user_id`]; read this only to withhold what it hides, such as mails.
    pub completion_awaits_review: bool,
}

impl StudentCreditRegistration {
    /// The row as it stands when created for a completion that is not yet eligible: whatever the
    /// pipeline did with it before the completion came under review must not show.
    fn as_newly_created_pending(self) -> Self {
        Self {
            state: CreditRegistrationState::Pending,
            error_code: None,
            next_attempt_at: self.created_at,
            registered_at: None,
            sisu_attainment_id: None,
            student_number: None,
            credits: None,
            grade_id: None,
            grade_scale_id: None,
            attempt_number: 1,
            superseded_by_id: None,
            superseded_at: None,
            enrolment_checked_at: None,
            enrolment_check_requested_at: None,
            no_usable_enrolment_since: None,
            enrolment_check_anchor_at: None,
            enrolment_check_source: EnrolmentCheckSource::Schedule,
            enrolment_resolved: false,
            enrolment_realisation_name: None,
            submitted_at: None,
            has_submitted_attainment: false,
            partially_registered_at: None,
            completion_eligible: false,
            ..self
        }
    }

    /// What a `pending` row is waiting on, which is what its student-facing status is derived from.
    pub fn preconditions(&self) -> PendingPreconditions {
        PendingPreconditions {
            completion_eligible: self.completion_eligible,
            has_verified_student_number: self.has_verified_student_number,
            course_code_allowed: self.course_code_allowed,
        }
    }

    /// Whether the row has settled on an enrolment it can actually be registered against, which is
    /// the point past which the student's own answers about enrolling change nothing.
    ///
    /// Not `enrolment_resolved` on its own: an import the registry refused leaves the row in
    /// `no_usable_enrolment` still holding the enrolment it tried, and nothing ever clears
    /// `selected_enrolment_id`, so a student who has to go and enrol reads as resolved.
    pub fn has_usable_enrolment(&self) -> bool {
        self.enrolment_resolved && self.state != CreditRegistrationState::NoUsableEnrolment
    }

    /// See [`is_waiting_for_enrolment`].
    pub fn is_waiting_for_enrolment(&self) -> bool {
        is_waiting_for_enrolment(
            self.state,
            self.enrolment_check_anchor_at,
            self.no_usable_enrolment_since,
        )
    }

    /// Whether the row is parked with a prompted check still unanswered. The row stays in
    /// `no_usable_enrolment` for its checks, so this is what keeps a student whose enrolment the
    /// roster just listed from being told to enrol.
    pub fn is_prompted_check_unanswered(&self) -> bool {
        self.state == CreditRegistrationState::NoUsableEnrolment
            && self.enrolment_check_source.is_prompted()
    }
}

/// Narrows [`get_student_facing_by_user_id`]; the default returns every row of the user's.
#[derive(Debug, Default, Clone, Copy)]
pub struct StudentRegistrationFilter {
    pub course_module_id: Option<Uuid>,
    pub course_id: Option<Uuid>,
    pub external_completion_id: Option<Uuid>,
    pub moocfi_course_id: Option<Uuid>,
    /// Only rows the in-course re-enrol banner is owed: parked on a missing enrolment and not yet
    /// dismissed.
    pub enrolment_banner_due: bool,
}

/// The user's registrations as the student surfaces show them, newest completion first. Superseded
/// attempts are included: the student is entitled to see an earlier attempt Sisu may still hold.
///
/// A completion awaiting review reads as not completed yet: its live row as newly created and
/// pending, earlier attempts left out.
pub async fn get_student_facing_by_user_id(
    conn: &mut PgConnection,
    user_id: Uuid,
    filter: StudentRegistrationFilter,
) -> ModelResult<Vec<StudentCreditRegistration>> {
    let res = sqlx::query_as!(
        StudentCreditRegistration,
        r#"
SELECT cr.id,
  cr.course_id,
  COALESCE(c.name, 'mooc.fi: ' || t.name) AS "course_name!",
  c.slug AS "course_slug?",
  cr.course_module_id,
  subj.unit_name AS "course_module_name?",
  subj.uh_course_code,
  subj.ects_credits,
  cr.course_module_completion_id,
  cr.external_completion_id,
  cr.external_credit_target_id,
  t.moocfi_course_id AS "moocfi_course_id?",
  cr.subject_id,
  cr.created_at,
  subj.completion_date AS "completion_date!",
  cr.state,
  cr.error_code AS "error_code?",
  cr.next_attempt_at,
  cr.registered_at,
  cr.sisu_attainment_id,
  cr.student_number,
  cr.credits,
  cr.grade_id,
  cr.grade_scale_id,
  cr.attempt_number,
  cr.superseded_by_id,
  cr.superseded_at,
  cr.enrolment_checked_at,
  cr.enrolment_check_requested_at,
  cr.no_usable_enrolment_since,
  cr.enrolment_check_anchor_at,
  cr.enrolment_check_source,
  cr.selected_enrolment_id IS NOT NULL AS "enrolment_resolved!",
  COALESCE(
    cr.selected_enrolment_realisation_name->>'fi',
    cr.selected_enrolment_realisation_name->>'en',
    cr.selected_enrolment_realisation_name->>'sv'
  ) AS "enrolment_realisation_name?",
  cr.submitted_at,
  cr.submitted_attainment_id IS NOT NULL AS "has_submitted_attainment!",
  cr.partially_registered_at,
  subj.enrolment_link AS "enrolment_link?",
  p.completion_eligible AS "completion_eligible!",
  p.has_verified_student_number AS "has_verified_student_number!",
  p.course_code_allowed AS "course_code_allowed!",
  p.prerequisite_met AS "prerequisite_met!",
  cmc.needs_to_be_reviewed IS TRUE AS "completion_awaits_review!"
FROM credit_registrations cr
  JOIN credit_registration_subjects subj ON subj.subject_id = cr.subject_id
  LEFT JOIN courses c ON c.id = cr.course_id
  LEFT JOIN course_modules cm ON cm.id = cr.course_module_id
  LEFT JOIN course_module_completions cmc ON cmc.id = cr.course_module_completion_id
  LEFT JOIN external_credit_targets t ON t.id = cr.external_credit_target_id
  LEFT JOIN external_completions ec ON ec.id = cr.external_completion_id
  -- Joined plainly, the view's relations push this past from_collapse_limit and Postgres computes
  -- it for every registration; OFFSET 0 keeps it a per-row lookup by id.
  CROSS JOIN LATERAL (
    SELECT *
    FROM credit_registration_preconditions p0
    WHERE p0.credit_registration_id = cr.id
    OFFSET 0
  ) p
WHERE cr.user_id = $1
  AND cr.deleted_at IS NULL
  AND c.deleted_at IS NULL
  AND cm.deleted_at IS NULL
  AND cmc.deleted_at IS NULL
  AND t.deleted_at IS NULL
  AND ec.deleted_at IS NULL
  AND ($2::uuid IS NULL OR cr.course_module_id = $2)
  AND ($3::uuid IS NULL OR cr.course_id = $3)
  AND ($5::uuid IS NULL OR cr.external_completion_id = $5)
  AND ($6::uuid IS NULL OR t.moocfi_course_id = $6)
  AND (
    NOT $4::boolean
    OR (
      cr.state = 'no_usable_enrolment'
      AND cr.enrolment_banner_dismissed_at IS NULL
    )
  )
ORDER BY subj.completion_date DESC,
  cr.attempt_number DESC
        "#,
        user_id,
        filter.course_module_id,
        filter.course_id,
        filter.enrolment_banner_due,
        filter.external_completion_id,
        filter.moocfi_course_id,
    )
    .fetch_all(conn)
    .await?;
    Ok(res
        .into_iter()
        .filter_map(|row| {
            if !row.completion_awaits_review {
                Some(row)
            } else if row.superseded_by_id.is_none() {
                Some(row.as_newly_created_pending())
            } else {
                None
            }
        })
        .collect())
}

/// The student dismissed the in-course-material re-enrol banner for this registration.
pub async fn dismiss_enrolment_banner(
    conn: &mut PgConnection,
    id: Uuid,
    user_id: Uuid,
) -> ModelResult<()> {
    sqlx::query!(
        r#"
UPDATE credit_registrations
SET enrolment_banner_dismissed_at = now()
WHERE id = $1
  AND user_id = $2
  AND deleted_at IS NULL
        "#,
        id,
        user_id,
    )
    .execute(conn)
    .await?;
    Ok(())
}
