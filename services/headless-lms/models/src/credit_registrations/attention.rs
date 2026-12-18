//! The Needs attention queue: which live rows want a person, why, and which of them a blocking
//! problem, a dismissal or a timing threshold alone accounts for.
//!
//! One query finds every row any detector picks; [`AttentionStanding`] then sorts each into
//! exactly one section. Every count of "needs attention" (tab badge, overview, Courses column,
//! Registrations filter, daily snapshot) is [`count_needing_attention`] or a grouping of the same
//! rows, so none can disagree.

use std::collections::{HashMap, HashSet};

use chrono::TimeDelta;
use utoipa::ToSchema;

use super::metrics::StuckThresholds;
use super::state::{CreditRegistrationErrorCode, CreditRegistrationState, ResubmissionFacts};
use crate::credit_registration_enrolment_routes::CreditRegistrationEnrolmentRoute;
use crate::library::credit_registration::PendingPreconditions;
use crate::library::credit_registration::backoff::{
    NOT_REGISTERED_REIMPORT_ADMIN_THRESHOLD, PARTIAL_REGISTRATION_ADMIN_AFTER, VERIFY_MAX_AGE,
};
use crate::library::credit_registration::classification::{Retryability, retryability};
use crate::library::credit_registration::moocfi_report::MOOCFI_REPORT_OVERDUE_AFTER;
use crate::library::credit_registration::sisu_rejection::{
    SisuRejectionReason, rejection_reasons_of,
};
use crate::library::credit_registration::timeline::{Engagement, TimelinePhase, TimelinePosition};
use crate::library::sisu_catalog::checks::{
    RegistrationFacts, SisuCatalogCheck, bearing_on_registration,
};
use crate::prelude::*;
use crate::sisu_catalog_findings::SisuSetupProblem;

/// Resends after which retrying is not the answer. Verify polls do not count: confirming routinely
/// takes many.
pub const TOO_MANY_SUBMIT_RETRIES: i32 = 5;

/// How long after an "I have enrolled" press a fetch of the code's enrolment list must have started
/// for a missing linking email to mean the student is stuck. Above the longest press-to-list delay
/// seen in production (56 min).
pub const STUDENT_NUMBER_STUCK_AFTER_PRESS: TimeDelta = TimeDelta::minutes(60);

/// How old a press must be before the student counts as stuck waiting for a student number.
pub const STUDENT_NUMBER_STUCK_MIN_WAIT: TimeDelta = TimeDelta::days(3);

/// Why a row is picked. A row can carry several.
#[derive(
    Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord, Clone, Copy, Hash, Type, ToSchema,
)]
#[sqlx(
    type_name = "credit_registration_attention_reason",
    rename_all = "snake_case"
)]
#[serde(rename_all = "snake_case")]
// The API has always called it this; the short name is for Rust callers, who have the module.
#[schema(as = CreditRegistrationAttentionReason)]
pub enum AttentionReason {
    /// Past its state's threshold with the pipeline still owning it. The only reason with no
    /// person-level cause: a row carrying nothing else is running late, not needing attention.
    StuckInState,
    /// `failed_permanent` with the pipeline's flag up, for any code but `retry_window_expired`.
    PermanentError,
    RetryWindowExpired,
    Misregistered,
    /// Resent [`TOO_MANY_SUBMIT_RETRIES`] times and not finished.
    TooManyAttempts,
    /// `submission_uncertain`: never retried automatically, and never in bulk.
    OutcomeUncertain,
    PartlyRegisteredOverdue,
    /// Verify has polled past its window without the course unit attainment showing up.
    VerificationGaveUp,
    /// Suotar has lost the submission [`NOT_REGISTERED_REIMPORT_ADMIN_THRESHOLD`] times.
    RepeatedlyNotRegistered,
    /// Pressed "I have enrolled" at least [`STUDENT_NUMBER_STUCK_MIN_WAIT`] ago, and a fetch of the
    /// code's enrolment list that could have claimed a linking email started
    /// [`STUDENT_NUMBER_STUCK_AFTER_PRESS`] after the press, yet no linking email has gone out on
    /// the code since, or that fetch found people who enrolled before account linking began and
    /// were never mailed, whom the student may be among. Measured in fetches so a paused pipeline
    /// does not count against the student.
    StudentNumberStuck,
    /// A registration of a mooc.fi completion made [`MOOCFI_REPORT_OVERDUE_AFTER`] ago or more has
    /// still not been reported to mooc.fi.
    ReportBackOverdue,
    /// The pipeline's flag is up and no other reason explains it.
    FlaggedByPipeline,
}

impl AttentionReason {
    /// Whether the reason puts a row in the Needs attention count; see [`AttentionStanding`].
    pub fn is_person_level(self) -> bool {
        self != Self::StuckInState
    }
}

/// Which section of the Needs attention tab a picked row belongs to. Exactly one per row.
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone, Copy, Hash, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum AttentionStanding {
    /// Counted in the badge.
    NeedsAttention,
    /// Over a timing threshold with no person-level cause; not in the badge.
    RunningLate,
    /// Every reason it carries is one an admin dismissed.
    Dismissed,
    /// A blocking problem accounts for every reason it carries, so it is listed under that problem
    /// instead of in the badge.
    ExplainedByProblem,
}

/// Where the Needs attention tab lists a picked row: the finer split of [`AttentionStanding`].
#[derive(Debug, PartialEq, Eq, Clone, Hash)]
pub enum AttentionSection {
    /// Counted in the badge, under the row's timeline phase.
    Phase(TimelinePhase),
    RunningLate,
    Dismissed,
    /// Grouped under the problem that accounts for every reason the row carries.
    Problem(BlockingProblem),
}

impl AttentionSection {
    /// The row's standing; the section only adds which phase or problem.
    pub fn standing(&self) -> AttentionStanding {
        match self {
            Self::Phase(_) => AttentionStanding::NeedsAttention,
            Self::RunningLate => AttentionStanding::RunningLate,
            Self::Dismissed => AttentionStanding::Dismissed,
            Self::Problem(_) => AttentionStanding::ExplainedByProblem,
        }
    }

    /// Whether `selector` names this section.
    pub fn is_selected_by(&self, selector: AttentionSectionSelector<'_>) -> bool {
        match (self, selector) {
            (Self::Phase(phase), AttentionSectionSelector::Phase(selected)) => *phase == selected,
            (
                Self::Problem(problem),
                AttentionSectionSelector::SisuProblem { check, course_code },
            ) => {
                problem.kind == BlockingProblemKind::SisuCourseSetup
                    && problem.subject == course_code
                    && problem
                        .sisu_setup_problem
                        .as_ref()
                        .is_some_and(|setup| setup.check_id == check)
            }
            _ => false,
        }
    }
}

/// A Needs attention section a list can be narrowed to, so that "select these rows" picks exactly
/// what the section shows.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum AttentionSectionSelector<'a> {
    Phase(TimelinePhase),
    /// A Sisu setup problem group. `course_code` is the group's subject as the tab gives it, compared
    /// exactly.
    SisuProblem {
        check: SisuCatalogCheck,
        course_code: &'a str,
    },
}

/// What kind of thing a [`BlockingProblem`] is, which decides what its `subject` names.
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone, Copy, Hash, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum BlockingProblemKind {
    /// A processing phase is paused or its heartbeat is late. The subject is the phase name.
    ProcessingPhaseStopped,
    /// The course code's enrolment list keeps failing to arrive. The subject is the course code.
    CourseCodeFailing,
    /// The module or mooc.fi code fails its configuration check. The subject is its id.
    ModuleMisconfigured,
    /// Sisu's catalog has a confirmed problem with the course code's setup that accounts for the
    /// rows' errors. The subject is the course code.
    SisuCourseSetup,
}

/// A problem that holds up many registrations at once.
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone, Hash, ToSchema)]
pub struct BlockingProblem {
    pub kind: BlockingProblemKind,
    pub subject: String,
    /// On `sisu_course_setup` only: the problem that accounts for the rows. A code with two such
    /// problems gives two groups.
    pub sisu_setup_problem: Option<SisuSetupProblem>,
}

/// A processing phase that is paused or late.
#[derive(Debug, Clone, PartialEq)]
pub struct StoppedPhase {
    pub phase: String,
    /// The states whose rows wait on the phase to move.
    pub owned_states: Vec<CreditRegistrationState>,
    /// Whether it is one of the phases a waiting student's linking email goes out through.
    pub sends_linking_emails: bool,
    /// Whether it is the phase that reports registrations to mooc.fi.
    pub reports_to_moocfi: bool,
}

/// The problems currently holding up many rows at once, as the alert rules see them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BlockingProblems {
    pub stopped_phases: Vec<StoppedPhase>,
    pub failing_course_codes: Vec<String>,
    /// Modules and mooc.fi targets.
    pub misconfigured_module_ids: Vec<Uuid>,
    /// By course code match key.
    pub sisu_setup_problems: HashMap<String, Vec<SisuSetupProblem>>,
}

/// Whether what stopped a row carrying `error_code` is the module's configuration rather than
/// anything support can fix.
pub fn needs_course_setup(error_code: Option<CreditRegistrationErrorCode>) -> bool {
    error_code.is_some_and(|code| retryability(code) == Retryability::PermanentNeedsConfig)
}

/// Everything that decides which rows are picked and where each lands.
#[derive(Debug, Clone, PartialEq)]
pub struct AttentionRules {
    pub thresholds: StuckThresholds,
    /// Only completions since then can be stuck waiting for a student number; `None` means account
    /// linking is off and nobody can.
    pub account_linking_since: Option<DateTime<Utc>>,
    pub blocking: BlockingProblems,
}

/// One live row at least one detector picked.
#[derive(Debug, Clone)]
pub struct AttentionRegistration {
    pub id: Uuid,
    pub user_id: Uuid,
    pub first_name: Option<String>,
    pub last_name: Option<String>,
    pub email: Option<String>,
    /// `None` on a mooc.fi row, as are the module and the course module completion.
    pub course_id: Option<Uuid>,
    /// The course's name, or "mooc.fi: " and the target's name.
    pub course_name: String,
    pub course_module_id: Option<Uuid>,
    pub course_module_name: Option<String>,
    pub course_or_target_id: Uuid,
    /// The module or mooc.fi code, whichever kind it is.
    pub credit_unit_id: Uuid,
    /// The module's or target's code now, trimmed; not the one frozen on the row.
    pub uh_course_code: Option<String>,
    /// `None` until the row resolves a Sisu person, and on study-registry-verified rows.
    pub sisu_person_id: Option<DbSecret>,
    /// The realisation of the enrolment the row picked.
    pub selected_enrolment_realisation_id: Option<String>,
    /// `degree` or `openUniversity`.
    pub selected_enrolment_kind: Option<String>,
    pub course_module_completion_id: Option<Uuid>,
    pub external_completion_id: Option<Uuid>,
    /// The completion, whichever kind it is.
    pub subject_id: Uuid,
    pub completion_date: DateTime<Utc>,
    pub state: CreditRegistrationState,
    pub state_changed_at: DateTime<Utc>,
    pub phase_started_at: DateTime<Utc>,
    pub error_code: Option<CreditRegistrationErrorCode>,
    /// See [`AdminCreditRegistration::error_message`](crate::credit_registrations::AdminCreditRegistration::error_message).
    pub error_message: Option<String>,
    pub attempt_count: i32,
    /// The pipeline's own flag. On its own it is only [`AttentionReason::FlaggedByPipeline`].
    pub needs_admin_attention: bool,
    pub next_attempt_at: DateTime<Utc>,
    pub submitted_at: Option<DateTime<Utc>>,
    pub resubmit_not_before: Option<DateTime<Utc>>,
    pub student_number: Option<DbSecret>,
    pub completion_eligible: bool,
    pub has_verified_student_number: bool,
    pub course_code_allowed: bool,
    pub enrolment_resolved: bool,
    /// The student's latest "I have enrolled" press.
    pub pressed_at: Option<DateTime<Utc>>,
    pub enrolment_route: Option<CreditRegistrationEnrolmentRoute>,
    pub last_visited_at: Option<DateTime<Utc>>,
    /// When the code's latest fetch that could claim linking mail started.
    pub last_mailing_fetch_started_at: Option<DateTime<Utc>>,
    /// The code's last enrolment list listed nobody.
    pub is_enrolment_list_empty: bool,
    pub is_superseded: bool,
    pub reasons: Vec<AttentionReason>,
    pub dismissed_reasons: Option<Vec<AttentionReason>>,
    pub dismissed_at: Option<DateTime<Utc>>,
    pub dismissed_by_user_id: Option<Uuid>,
    pub dismissed_by_first_name: Option<String>,
    pub dismissed_by_last_name: Option<String>,
    pub dismissal_reason: Option<String>,
}

impl AttentionRegistration {
    /// What Sisu objected to; see [`rejection_reasons_of`].
    pub fn sisu_rejection_reasons(&self) -> Vec<SisuRejectionReason> {
        rejection_reasons_of(self.error_code, self.error_message.as_deref())
    }

    /// What decides whether a human may move this row; see [`ResubmissionFacts`].
    pub fn resubmission_facts(&self) -> ResubmissionFacts {
        ResubmissionFacts {
            state: self.state,
            is_superseded: self.is_superseded,
            error_code: self.error_code,
            resubmit_not_before: self.resubmit_not_before,
            submitted_at: self.submitted_at,
        }
    }

    /// Where the row stands on the admin timeline.
    pub fn position(&self) -> TimelinePosition {
        TimelinePosition::of(
            self.state,
            PendingPreconditions {
                completion_eligible: self.completion_eligible,
                has_verified_student_number: self.has_verified_student_number,
                course_code_allowed: self.course_code_allowed,
            },
            self.enrolment_resolved,
            Engagement::of(self.pressed_at, self.last_visited_at),
        )
    }

    /// See [`needs_course_setup`].
    pub fn needs_course_setup(&self) -> bool {
        needs_course_setup(self.error_code)
    }

    /// The problem that accounts for every reason this row carries, if one does.
    pub fn blocking_problem(&self, problems: &BlockingProblems) -> Option<BlockingProblem> {
        let explains_all = |explains: &dyn Fn(AttentionReason) -> bool| {
            !self.reasons.is_empty() && self.reasons.iter().all(|reason| explains(*reason))
        };
        for phase in &problems.stopped_phases {
            let explains = |reason: AttentionReason| match reason {
                AttentionReason::StuckInState => phase.owned_states.contains(&self.state),
                AttentionReason::StudentNumberStuck => phase.sends_linking_emails,
                AttentionReason::ReportBackOverdue => phase.reports_to_moocfi,
                _ => false,
            };
            if explains_all(&explains) {
                return Some(BlockingProblem {
                    kind: BlockingProblemKind::ProcessingPhaseStopped,
                    subject: phase.phase.clone(),
                    sisu_setup_problem: None,
                });
            }
        }
        if let Some(code) = self
            .uh_course_code
            .as_ref()
            .filter(|code| problems.failing_course_codes.contains(code))
            && explains_all(&|reason| reason == AttentionReason::StudentNumberStuck)
        {
            return Some(BlockingProblem {
                kind: BlockingProblemKind::CourseCodeFailing,
                subject: code.clone(),
                sisu_setup_problem: None,
            });
        }
        if problems
            .misconfigured_module_ids
            .contains(&self.credit_unit_id)
            && self.needs_course_setup()
            && explains_all(&|reason| {
                matches!(
                    reason,
                    AttentionReason::PermanentError | AttentionReason::FlaggedByPipeline
                )
            })
        {
            return Some(BlockingProblem {
                kind: BlockingProblemKind::ModuleMisconfigured,
                subject: self.credit_unit_id.to_string(),
                sisu_setup_problem: None,
            });
        }
        if let Some(code) = self.uh_course_code.as_ref()
            && let Some(problem) = self.explaining_sisu_setup_problem(code, problems)
            && explains_all(&|reason| {
                matches!(
                    reason,
                    AttentionReason::PermanentError | AttentionReason::FlaggedByPipeline
                )
            })
        {
            return Some(BlockingProblem {
                kind: BlockingProblemKind::SisuCourseSetup,
                subject: code.clone(),
                sisu_setup_problem: Some(problem),
            });
        }
        None
    }

    /// The first of the code's Sisu setup problems that holds up the row; see
    /// [`bearing_on_registration`].
    fn explaining_sisu_setup_problem(
        &self,
        code: &str,
        problems: &BlockingProblems,
    ) -> Option<SisuSetupProblem> {
        let open = problems
            .sisu_setup_problems
            .get(&crate::course_modules::course_code_match_key(code))?;
        let rejection_reasons = self.sisu_rejection_reasons();
        let registration = RegistrationFacts {
            enrolment_kind: self.selected_enrolment_kind.as_deref(),
            state: self.state,
            error_code: self.error_code,
            rejection_reasons: &rejection_reasons,
        };
        bearing_on_registration(open, |problem| problem.check_id, &registration)
            .into_iter()
            .find(|(_, bearing)| bearing.holds_up_registration)
            .map(|(problem, _)| problem.clone())
    }

    /// A dismissal holds while every reason the row carries is one it covered.
    pub fn is_dismissed(&self) -> bool {
        self.dismissed_reasons
            .as_ref()
            .is_some_and(|dismissed| self.reasons.iter().all(|reason| dismissed.contains(reason)))
    }

    /// The row's standing under `problems`; see [`Self::section`].
    pub fn standing(&self, problems: &BlockingProblems) -> AttentionStanding {
        self.section(problems).standing()
    }

    /// Where the Needs attention tab lists the row under `problems`. The tab and every list
    /// narrowed to one of its sections place rows by this alone.
    pub fn section(&self, problems: &BlockingProblems) -> AttentionSection {
        if self.is_dismissed() {
            AttentionSection::Dismissed
        } else if let Some(problem) = self.blocking_problem(problems) {
            AttentionSection::Problem(problem)
        } else if self.reasons.iter().any(|reason| reason.is_person_level()) {
            AttentionSection::Phase(self.position().step.phase())
        } else {
            AttentionSection::RunningLate
        }
    }
}

/// Every live row at least one detector picks, oldest phase start first, narrowed to `only_ids`
/// when given. A superseded row is picked only when its report-back is late: acting on a replaced
/// attempt is never right, but mooc.fi still has to learn of its registration.
///
/// A row with a standing enrollment verdict is never picked, and nor is a student-number wait whose
/// student has an old-account case: both wait on the student.
pub async fn get_attention_items(
    conn: &mut PgConnection,
    rules: &AttentionRules,
    only_ids: Option<&[Uuid]>,
) -> ModelResult<Vec<AttentionRegistration>> {
    let (state_thresholds, threshold_secs) = rules.thresholds.state_seconds_arrays();
    let res = sqlx::query_as!(
        AttentionRegistration,
        r#"
SELECT cr.id,
  cr.user_id,
  ud.first_name AS "first_name?",
  ud.last_name AS "last_name?",
  ud.email AS "email?",
  cr.course_id,
  COALESCE(c.name, 'mooc.fi: ' || t.name) AS "course_name!",
  cr.course_module_id,
  cm.name AS "course_module_name?",
  COALESCE(cr.course_id, cr.external_credit_target_id) AS "course_or_target_id!",
  cr.credit_unit_id,
  NULLIF(TRIM(subj.uh_course_code), '') AS uh_course_code,
  cr.sisu_person_id,
  cr.selected_enrolment_realisation_id,
  cr.selected_enrolment_kind,
  cr.course_module_completion_id,
  cr.external_completion_id,
  cr.subject_id,
  subj.completion_date AS "completion_date!",
  cr.state,
  cr.state_changed_at,
  cr.phase_started_at,
  cr.error_code AS "error_code?",
  cr.error_message,
  cr.submit_retry_count + cr.verify_attempt_count AS "attempt_count!",
  cr.needs_admin_attention,
  cr.next_attempt_at,
  cr.submitted_at,
  cr.resubmit_not_before,
  cr.student_number,
  p.completion_eligible AS "completion_eligible!",
  p.has_verified_student_number AS "has_verified_student_number!",
  p.course_code_allowed AS "course_code_allowed!",
  cr.selected_enrolment_id IS NOT NULL AS "enrolment_resolved!",
  route.enrolment_confirmed_at AS "pressed_at?",
  route.route AS "enrolment_route?: CreditRegistrationEnrolmentRoute",
  sig.last_visited_at AS "last_visited_at?",
  s.last_mailing_fetch_started_at AS "last_mailing_fetch_started_at?",
  COALESCE(s.last_listed_person_count = 0, FALSE) AS "is_enrolment_list_empty!",
  cr.superseded_by_id IS NOT NULL AS "is_superseded!",
  ARRAY_REMOVE(
    ARRAY [
      CASE WHEN d.stuck_in_state THEN 'stuck_in_state'::credit_registration_attention_reason END,
      CASE WHEN d.permanent_error THEN 'permanent_error'::credit_registration_attention_reason END,
      CASE WHEN d.retry_window_expired THEN 'retry_window_expired'::credit_registration_attention_reason END,
      CASE WHEN d.misregistered THEN 'misregistered'::credit_registration_attention_reason END,
      CASE WHEN d.too_many_attempts THEN 'too_many_attempts'::credit_registration_attention_reason END,
      CASE WHEN d.outcome_uncertain THEN 'outcome_uncertain'::credit_registration_attention_reason END,
      CASE WHEN d.partly_registered_overdue THEN 'partly_registered_overdue'::credit_registration_attention_reason END,
      CASE WHEN d.verification_gave_up THEN 'verification_gave_up'::credit_registration_attention_reason END,
      CASE WHEN d.repeatedly_not_registered THEN 'repeatedly_not_registered'::credit_registration_attention_reason END,
      CASE WHEN d.student_number_stuck THEN 'student_number_stuck'::credit_registration_attention_reason END,
      CASE WHEN d.report_back_overdue THEN 'report_back_overdue'::credit_registration_attention_reason END,
      CASE WHEN flagged.only_flag THEN 'flagged_by_pipeline'::credit_registration_attention_reason END
    ],
    NULL
  ) AS "reasons!: Vec<AttentionReason>",
  dis.dismissed_reasons AS "dismissed_reasons?: Vec<AttentionReason>",
  dis.created_at AS "dismissed_at?",
  dis.dismissed_by_user_id AS "dismissed_by_user_id?",
  dismisser.first_name AS "dismissed_by_first_name?",
  dismisser.last_name AS "dismissed_by_last_name?",
  dis.reason AS "dismissal_reason?"
FROM credit_registrations cr
  JOIN credit_registration_subjects subj ON subj.subject_id = cr.subject_id
  LEFT JOIN courses c ON c.id = cr.course_id
  LEFT JOIN course_modules cm ON cm.id = cr.course_module_id
  LEFT JOIN external_credit_targets t ON t.id = cr.external_credit_target_id
  -- OFFSET 0 keeps this a per-row lookup; see credit_registrations/student_view.rs.
  CROSS JOIN LATERAL (
    SELECT *
    FROM credit_registration_preconditions p0
    WHERE p0.credit_registration_id = cr.id
    OFFSET 0
  ) p
  LEFT JOIN user_details ud ON ud.user_id = cr.user_id
  LEFT JOIN credit_registration_enrolment_routes route ON COALESCE(
    route.course_module_completion_id,
    route.external_completion_id
  ) = cr.subject_id
  AND route.deleted_at IS NULL
  LEFT JOIN credit_registration_enrolment_check_signals sig ON COALESCE(
    sig.course_module_completion_id,
    sig.external_completion_id
  ) = cr.subject_id
  AND sig.deleted_at IS NULL
  LEFT JOIN credit_registration_roster_schedules s ON s.course_code = TRIM(subj.uh_course_code)
  LEFT JOIN credit_registration_attention_dismissals dis ON dis.credit_registration_id = cr.id
  AND dis.deleted_at IS NULL
  LEFT JOIN user_details dismisser ON dismisser.user_id = dis.dismissed_by_user_id
  LEFT JOIN LATERAL (
    SELECT u.threshold_secs
    FROM UNNEST($1::credit_registration_state [], $2::double precision []) AS u(state, threshold_secs)
    WHERE u.state = cr.state
  ) threshold ON TRUE
  CROSS JOIN LATERAL (
    SELECT cr.terminal_at IS NULL
      AND threshold.threshold_secs IS NOT NULL
      AND now() - cr.state_changed_at > MAKE_INTERVAL(secs => threshold.threshold_secs) AS stuck_in_state,
      cr.state = 'failed_permanent'
      AND cr.needs_admin_attention
      AND cr.error_code IS DISTINCT FROM 'retry_window_expired' AS permanent_error,
      COALESCE(cr.error_code = 'retry_window_expired', FALSE) AS retry_window_expired,
      cr.state = 'misregistered' AS misregistered,
      cr.submit_retry_count >= $3
      AND cr.terminal_at IS NULL AS too_many_attempts,
      cr.state = 'submission_uncertain' AS outcome_uncertain,
      COALESCE(
        cr.state = 'partially_registered'
        AND cr.partially_registered_at <= now() - ($4::bigint * INTERVAL '1 second')
        -- A setup that ends in a partial attainment has verify settle the row on its next poll;
        -- one it cannot settle still shows up when verification gives up. Matches verify's own
        -- condition in `get_credit_units_completing_as_partial_attainment`.
        AND NOT EXISTS (
          SELECT 1
          FROM course_module_suotar_configurations conf
            JOIN course_modules cm ON cm.id = conf.course_module_id
            AND cm.deleted_at IS NULL
          WHERE conf.course_module_id = cr.credit_unit_id
            AND conf.deleted_at IS NULL
            AND conf.completes_as_partial_attainment
            AND UPPER(TRIM(cm.uh_course_code)) = UPPER(TRIM(cr.uh_course_code))
        )
        AND NOT EXISTS (
          SELECT 1
          FROM external_credit_target_codes code
          WHERE code.id = cr.credit_unit_id
            AND code.deleted_at IS NULL
            AND code.completes_as_partial_attainment
            AND UPPER(TRIM(code.uh_course_code)) = UPPER(TRIM(cr.uh_course_code))
        ),
        FALSE
      ) AS partly_registered_overdue,
      COALESCE(
        cr.state IN ('awaiting_verification', 'partially_registered')
        AND cr.submitted_at <= now() - ($5::bigint * INTERVAL '1 second'),
        FALSE
      ) AS verification_gave_up,
      cr.not_registered_reimport_count >= $6
      AND cr.terminal_at IS NULL AS repeatedly_not_registered,
      COALESCE(
        cr.state = 'pending'
        AND p.completion_eligible
        AND NOT p.has_verified_student_number
        AND subj.completion_date >= $7::timestamptz
        AND route.enrolment_confirmed_at <= now() - ($11::bigint * INTERVAL '1 second')
        AND s.last_mailing_fetch_started_at >= route.enrolment_confirmed_at + ($8::bigint * INTERVAL '1 second')
        AND NOT EXISTS (
          SELECT 1
          FROM credit_registration_old_account_cases oac
          WHERE oac.user_id = cr.user_id
            AND oac.deleted_at IS NULL
        )
        AND (
          s.linking_unlinked_enrolled_before_count > 0
          OR NOT EXISTS (
            SELECT 1
            FROM credit_registration_account_linking_emails e
            WHERE e.sent_at >= route.enrolment_confirmed_at
              AND e.deleted_at IS NULL
              AND (
                EXISTS (
                  SELECT 1
                  FROM course_modules code_module
                  WHERE code_module.course_id = e.course_id
                    AND code_module.deleted_at IS NULL
                    AND TRIM(code_module.uh_course_code) = s.course_code
                )
                OR EXISTS (
                  SELECT 1
                  FROM external_credit_target_codes code_target
                  WHERE code_target.external_credit_target_id = e.external_credit_target_id
                    AND code_target.deleted_at IS NULL
                    AND TRIM(code_target.uh_course_code) = s.course_code
                )
              )
          )
        ),
        FALSE
      ) AS student_number_stuck,
      EXISTS (
        SELECT 1
        FROM moocfi_reportable_registrations rr
        WHERE rr.credit_registration_id = cr.id
          AND rr.registration_date <= now() - ($10::bigint * INTERVAL '1 second')
          AND NOT EXISTS (
            SELECT 1
            FROM moocfi_registration_reports report
            WHERE report.credit_registration_id = rr.credit_registration_id
              AND report.deleted_at IS NULL
              AND report.reported_at IS NOT NULL
          )
      ) AS report_back_overdue
  ) d
  CROSS JOIN LATERAL (
    SELECT cr.needs_admin_attention
      AND NOT (
        d.stuck_in_state
        OR d.permanent_error
        OR d.retry_window_expired
        OR d.misregistered
        OR d.too_many_attempts
        OR d.outcome_uncertain
        OR d.partly_registered_overdue
        OR d.verification_gave_up
        OR d.repeatedly_not_registered
        OR d.student_number_stuck
        OR d.report_back_overdue
      ) AS only_flag
  ) flagged
WHERE (
    cr.superseded_by_id IS NULL
    OR d.report_back_overdue
  )
  AND cr.deleted_at IS NULL
  -- Staff already judged these and sent the student a fresh link; the reminder is automatic.
  AND cr.state <> 'likely_ignoring_linking_emails'
  AND NOT EXISTS (
    SELECT 1
    FROM credit_registration_standing_verdicts sv
    WHERE sv.credit_registration_id = cr.id
  )
  AND (
    $9::uuid [] IS NULL
    OR cr.id = ANY($9)
  )
  AND (
    cr.needs_admin_attention
    OR d.stuck_in_state
    OR d.permanent_error
    OR d.retry_window_expired
    OR d.misregistered
    OR d.too_many_attempts
    OR d.outcome_uncertain
    OR d.partly_registered_overdue
    OR d.verification_gave_up
    OR d.repeatedly_not_registered
    OR d.student_number_stuck
    OR d.report_back_overdue
  )
ORDER BY cr.phase_started_at,
  cr.id
        "#,
        &state_thresholds as &[CreditRegistrationState],
        &threshold_secs as &[f64],
        TOO_MANY_SUBMIT_RETRIES,
        PARTIAL_REGISTRATION_ADMIN_AFTER.num_seconds(),
        VERIFY_MAX_AGE.num_seconds(),
        NOT_REGISTERED_REIMPORT_ADMIN_THRESHOLD,
        rules.account_linking_since,
        STUDENT_NUMBER_STUCK_AFTER_PRESS.num_seconds(),
        only_ids as Option<&[Uuid]>,
        MOOCFI_REPORT_OVERDUE_AFTER.num_seconds(),
        STUDENT_NUMBER_STUCK_MIN_WAIT.num_seconds(),
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

/// Whether someone has done something about a row since it entered its phase, without taking it off
/// the queue: a reaction is a note or a linking email sent by hand. An older reaction was to a
/// problem the row may no longer have.
pub fn is_reacted_to_since(
    phase_started_at: DateTime<Utc>,
    reaction_times: impl IntoIterator<Item = DateTime<Utc>>,
) -> bool {
    reaction_times
        .into_iter()
        .any(|reacted_at| reacted_at >= phase_started_at)
}

/// The ids of `rows` someone has reacted to, by [`is_reacted_to_since`]. For a caller that has not
/// loaded the notes and the hand-sent linking emails itself.
pub async fn get_reacted_ids(
    conn: &mut PgConnection,
    rows: &[AttentionRegistration],
) -> ModelResult<HashSet<Uuid>> {
    let ids: Vec<Uuid> = rows.iter().map(|row| row.id).collect();
    let source_ids: Vec<Uuid> = rows
        .iter()
        .map(|row| row.course_or_target_id)
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    let reaction_times = crate::credit_registration_admin_actions::get_latest_reaction_times(
        conn,
        &ids,
        &source_ids,
    )
    .await?;
    Ok(rows
        .iter()
        .filter(|row| {
            is_reacted_to_since(row.phase_started_at, reaction_times.get(&row.id).copied())
        })
        .map(|row| row.id)
        .collect())
}

/// The canonical Needs attention count: what the tab badge, the overview and the daily snapshot
/// show.
pub async fn count_needing_attention(
    conn: &mut PgConnection,
    rules: &AttentionRules,
) -> ModelResult<i64> {
    let rows = get_attention_items(conn, rules, None).await?;
    Ok(rows
        .iter()
        .filter(|row| row.standing(&rules.blocking) == AttentionStanding::NeedsAttention)
        .count() as i64)
}

/// One dismissal still in force or recently made, for the "Dismissed recently" section.
#[derive(Debug, Clone, PartialEq)]
pub struct AttentionDismissal {
    pub credit_registration_id: Uuid,
    pub user_id: Uuid,
    pub first_name: Option<String>,
    pub last_name: Option<String>,
    pub email: Option<String>,
    /// `None` on a mooc.fi row.
    pub course_id: Option<Uuid>,
    /// The course's name, or "mooc.fi: " and the target's name.
    pub course_name: String,
    pub external_credit_target_id: Option<Uuid>,
    pub dismissed_reasons: Vec<AttentionReason>,
    pub dismissed_at: DateTime<Utc>,
    pub dismissed_by_user_id: Uuid,
    pub dismissed_by_first_name: Option<String>,
    pub dismissed_by_last_name: Option<String>,
    pub reason: String,
}

/// Dismissals made since `since`, newest first.
pub async fn get_dismissals_since(
    conn: &mut PgConnection,
    since: DateTime<Utc>,
    limit: i64,
) -> ModelResult<Vec<AttentionDismissal>> {
    let res = sqlx::query_as!(
        AttentionDismissal,
        r#"
SELECT dis.credit_registration_id,
  cr.user_id,
  ud.first_name AS "first_name?",
  ud.last_name AS "last_name?",
  ud.email AS "email?",
  cr.course_id,
  COALESCE(c.name, 'mooc.fi: ' || t.name) AS "course_name!",
  cr.external_credit_target_id,
  dis.dismissed_reasons AS "dismissed_reasons: Vec<AttentionReason>",
  dis.created_at AS dismissed_at,
  dis.dismissed_by_user_id,
  actor.first_name AS "dismissed_by_first_name?",
  actor.last_name AS "dismissed_by_last_name?",
  dis.reason
FROM credit_registration_attention_dismissals dis
  JOIN credit_registrations cr ON cr.id = dis.credit_registration_id
  LEFT JOIN courses c ON c.id = cr.course_id
  LEFT JOIN external_credit_targets t ON t.id = cr.external_credit_target_id
  LEFT JOIN user_details ud ON ud.user_id = cr.user_id
  LEFT JOIN user_details actor ON actor.user_id = dis.dismissed_by_user_id
WHERE dis.deleted_at IS NULL
  AND dis.created_at >= $1
ORDER BY dis.created_at DESC
LIMIT $2
        "#,
        since,
        limit,
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

/// Takes a row off the queue for as long as it carries only `reasons`, replacing any earlier
/// dismissal of it. Call in the transaction that records the audit action.
pub async fn dismiss_attention(
    conn: &mut PgConnection,
    credit_registration_id: Uuid,
    reasons: &[AttentionReason],
    dismissed_by_user_id: Uuid,
    reason: &str,
) -> ModelResult<Uuid> {
    sqlx::query!(
        r#"
UPDATE credit_registration_attention_dismissals
SET deleted_at = now()
WHERE credit_registration_id = $1
  AND deleted_at IS NULL
        "#,
        credit_registration_id,
    )
    .execute(&mut *conn)
    .await?;
    let id = sqlx::query_scalar!(
        r#"
INSERT INTO credit_registration_attention_dismissals (
    credit_registration_id,
    dismissed_reasons,
    dismissed_by_user_id,
    reason
  )
VALUES ($1, $2, $3, $4)
RETURNING id
        "#,
        credit_registration_id,
        reasons as &[AttentionReason],
        dismissed_by_user_id,
        reason,
    )
    .fetch_one(conn)
    .await?;
    Ok(id)
}
