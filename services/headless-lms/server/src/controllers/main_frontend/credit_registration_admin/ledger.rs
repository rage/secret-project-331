//! Viewing and hand-transitioning rows of the credit registration ledger.

use headless_lms_base::config::ApplicationConfiguration;
use headless_lms_models::course_modules::course_code_match_key;
use headless_lms_models::credit_registration_account_linking_emails;
use headless_lms_models::credit_registration_admin_actions::{
    CreditRegistrationAdminAction, CreditRegistrationAdminActionFilters,
    CreditRegistrationAdminActionRecord, CreditRegistrationAdminActionTarget,
    CreditRegistrationNote, GLOBAL_ADMIN_ROLE, NewCreditRegistrationAdminAction,
    RegistrationAuditRow,
};
use headless_lms_models::credit_registration_enrolment_routes::CreditRegistrationEnrolmentRoute;
use headless_lms_models::credit_registration_events::{
    CreditRegistrationEventKind, NotImprovedAttainment, SuotarAnswer,
};
use headless_lms_models::credit_registration_old_account_cases::{self, OldAccountCase};
use headless_lms_models::credit_registration_roster_schedules::{self, ScheduleSelection};
use headless_lms_models::credit_registration_verdicts::{
    self, CreditRegistrationVerdict, CreditRegistrationVerdictKind, NewCreditRegistrationVerdict,
};
use headless_lms_models::credit_registrations::{
    self, AdminCreditRegistration, AdminCreditRegistrationFilters, AdminCreditRegistrationSort,
    AttentionReason, AttentionRegistration, AttentionSection, AttentionSectionSelector,
    AttentionStanding, BlockingProblem, BlockingProblemKind, BlockingProblems,
    CreditRegistrationErrorCode, CreditRegistrationState, HandActionAvailability,
    ResubmissionRefusal, ResubmissionStrictness, Transition,
};
use headless_lms_models::email_deliveries::EmailSendStatusReport;
use headless_lms_models::library::credit_registration::CreditRegistrationPendingReason;
use headless_lms_models::library::credit_registration::backoff::{
    NOT_REGISTERED_REIMPORT_ADMIN_THRESHOLD, PARTIAL_REGISTRATION_ADMIN_AFTER,
    UNCERTAIN_ADMIN_AFTER, VERIFY_MAX_AGE,
};
use headless_lms_models::library::credit_registration::enrolment_check_schedule::EnrolmentCheckSource;
use headless_lms_models::library::credit_registration::hand_check_emails;
use headless_lms_models::library::credit_registration::sisu_rejection::{
    SisuRejectionReason, rejection_reasons_of,
};
use headless_lms_models::library::credit_registration::student_notifications::{
    self, CreditRegistrationNotificationKind, RegistrationNotificationEmail,
};
use headless_lms_models::library::credit_registration::subject_withdrawal::{
    self, SubjectWithdrawal,
};
use headless_lms_models::library::credit_registration::timeline::{
    Engagement, TimelinePhase, TimelineStep, WaitsOn,
};
use headless_lms_models::library::sisu_catalog::checks::{
    RegistrationFacts, SisuCatalogCheck, SisuRowCause,
};
use headless_lms_models::suotar_api_calls;
use headless_lms_models::verified_student_numbers::{self, StudentNumberVerificationMethod};
use std::collections::{HashMap, HashSet};
use utoipa::ToSchema;

use crate::prelude::*;
use headless_lms_utils::secret_string::expose_option;
use headless_lms_utils::strings::non_empty_trimmed;
use secrecy::{ExposeSecret, SecretString};

use super::errors::{CreditRegistrationAttentionItem, SisuRowFacts, to_attention_item};
use super::sisu_catalog::{
    RegistrationSisuFacts, RegistrationSisuSetup, load_registration_sisu_setup,
};
use crate::controllers::helpers::non_empty;

use super::{
    AdminLinkingEmail, AdminManualLinkingEmailSend, attention_rules,
    authorize_credit_registration_admin, build_linking_emails, insert_admin_action_event,
    manual_linking_email_sends_by_registration, required_reason,
};

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct AdminCreditRegistrationRow {
    pub id: Uuid,
    pub created_at: DateTime<Utc>,
    pub user_id: Uuid,
    pub first_name: Option<String>,
    pub last_name: Option<String>,
    /// In full: masking it would leave support unable to answer the question they were asked.
    pub email: Option<String>,
    /// `None` on a mooc.fi registration, as are the module, instance and course module completion.
    pub course_id: Option<Uuid>,
    /// The course's name, or "mooc.fi: " and the target's name.
    pub course_name: String,
    pub course_module_id: Option<Uuid>,
    pub course_module_name: Option<String>,
    pub course_instance_id: Option<Uuid>,
    pub course_module_completion_id: Option<Uuid>,
    /// Set on a mooc.fi registration only, as is `external_completion_id`.
    pub external_credit_target_id: Option<Uuid>,
    pub external_completion_id: Option<Uuid>,
    pub course_or_target_id: Uuid,
    pub completion_date: DateTime<Utc>,
    pub state: CreditRegistrationState,
    /// What a `pending` row is waiting on, which the ledger does not store; `null` for every other
    /// state.
    pub pending_reason: Option<CreditRegistrationPendingReason>,
    pub timeline_step: TimelineStep,
    pub phase: TimelinePhase,
    pub waits_on: WaitsOn,
    /// Only on the steps that wait on the student.
    pub engagement: Option<Engagement>,
    /// When the row entered its timeline phase: what "In this phase since" shows.
    pub phase_started_at: DateTime<Utc>,
    /// When the row entered its state. Same-state checks move `state_entered_at` but not this.
    pub state_changed_at: DateTime<Utc>,
    /// Moved by every write that keeps the state too, so it is when the row was last touched, not
    /// how long it has been where it is.
    pub state_entered_at: DateTime<Utc>,
    /// Every reason the Needs attention queue picks the row for; empty when it is not picked.
    pub attention_reasons: Vec<AttentionReason>,
    /// Which Needs attention section the row is in; `None` when it is not picked.
    pub attention_standing: Option<AttentionStanding>,
    /// The problem the row is grouped under when `attention_standing` is `explained_by_problem`.
    pub blocking_problem: Option<BlockingProblem>,
    /// Why Sisu holds the row partly registered, when it is picked for that.
    pub sisu_cause: Option<SisuRowCause>,
    /// The standing not-enrolled or wrong-course verdict.
    pub enrolment_verdict: Option<CreditRegistrationVerdict>,
    /// Set when an admin canceled the row because the credits come some other way.
    pub handled_another_way: Option<CreditRegistrationVerdict>,
    /// The student's standing old-account case, on any course.
    pub old_account_case: Option<OldAccountCase>,
    /// The student's standing "I have enrolled" press for the completion; `None` while a verdict
    /// answers it.
    pub pressed_at: Option<DateTime<Utc>>,
    pub enrolment_route: Option<CreditRegistrationEnrolmentRoute>,
    pub last_visited_at: Option<DateTime<Utc>>,
    pub error_code: Option<CreditRegistrationErrorCode>,
    /// What Sisu objected to, when `error_code` is `sisu_validation_failed`; empty otherwise.
    pub sisu_rejection_reasons: Vec<SisuRejectionReason>,
    pub needs_admin_attention: bool,
    pub next_attempt_at: DateTime<Utc>,
    pub last_attempt_at: Option<DateTime<Utc>>,
    pub submitted_at: Option<DateTime<Utc>>,
    pub registered_at: Option<DateTime<Utc>>,
    pub terminal_at: Option<DateTime<Utc>>,
    /// When verify first saw only the assessment item attainment.
    pub partially_registered_at: Option<DateTime<Utc>>,
    /// Suotar's `retryAfter` for a pending submission: resending earlier may duplicate it.
    pub resubmit_not_before: Option<DateTime<Utc>>,
    /// How many times Suotar has lost the submission and it was sent again.
    pub not_registered_reimport_count: i32,
    pub is_waiting_for_enrolment: bool,
    pub no_usable_enrolment_since: Option<DateTime<Utc>>,
    pub enrolment_checked_at: Option<DateTime<Utc>>,
    /// The next scheduled enrolment check.
    pub enrolment_check_due_at: Option<DateTime<Utc>>,
    pub enrolment_checks_stopped_at: Option<DateTime<Utc>>,
    /// Frozen on the row before it was sent, so it is what we actually submitted.
    pub student_number: Option<String>,
    pub sisu_person_id: Option<String>,
    /// The code submitted, frozen with `student_number`.
    pub uh_course_code: Option<String>,
    /// The module's or mooc.fi code's course code now; differs from `uh_course_code` after a later
    /// edit.
    pub current_uh_course_code: Option<String>,
    pub selected_enrolment_id: Option<String>,
    pub selected_enrolment_realisation_id: Option<String>,
    /// `degree` or `openUniversity`.
    pub selected_enrolment_kind: Option<String>,
    pub grade_scale_id: Option<String>,
    pub grade_id: Option<String>,
    pub credits: Option<f32>,
    pub submitted_attainment_id: Option<String>,
    pub sisu_attainment_id: Option<String>,
    /// Registered on an attainment other than a course unit attainment, because the course's Sisu
    /// setup ends there.
    pub is_partial_attainment: bool,
    pub submit_retry_count: i32,
    pub verify_attempt_count: i32,
    pub attempt_number: i32,
    pub superseded: bool,
    pub superseded_by_id: Option<Uuid>,
    /// What the single-row hand transition would allow: what the row's action controls render from.
    pub hand_actions: HandActionAvailability,
    /// The account's link now, which is not always the number frozen on the row.
    pub verified_student_number: Option<String>,
    pub verified_student_number_at: Option<DateTime<Utc>>,
    /// `admin_manual` means support established the link rather than the student proving it.
    pub verified_student_number_via: Option<StudentNumberVerificationMethod>,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct AdminCreditRegistrationEvent {
    pub id: Uuid,
    /// The attempt the event belongs to.
    pub credit_registration_id: Uuid,
    pub created_at: DateTime<Utc>,
    pub kind: CreditRegistrationEventKind,
    pub from_state: Option<CreditRegistrationState>,
    pub to_state: Option<CreditRegistrationState>,
    pub error_code: Option<CreditRegistrationErrorCode>,
    /// What Sisu objected to, when `error_code` is `sisu_validation_failed`; empty otherwise.
    pub sisu_rejection_reasons: Vec<SisuRejectionReason>,
    /// Our own wording, written by the pipeline or by whoever acted.
    pub message: Option<String>,
    pub actor_user_id: Option<Uuid>,
    pub suotar_api_call_id: Option<Uuid>,
    /// The `{request, response}` pair for this row's item. Once older than the call log's 90-day
    /// window, names, student numbers and email addresses in it read `[redacted]`.
    pub details: Option<serde_json::Value>,
    /// The requestItemId the row went out under in the call behind this event.
    pub request_item_id: Option<String>,
    pub suotar_endpoint: Option<suotar_api_calls::SuotarEndpoint>,
    pub suotar_requested_at: Option<DateTime<Utc>>,
    pub suotar_answered_at: Option<DateTime<Utc>>,
    pub suotar_answer: Option<SuotarAnswer>,
    /// Suotar's own per-item code, e.g. `enrolmentNotFound`, which `error_code` classifies and
    /// sometimes drops. `None` when no item answer came back.
    pub suotar_code: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct AdminSuotarApiCall {
    pub id: Uuid,
    pub endpoint: suotar_api_calls::SuotarEndpoint,
    pub started_at: DateTime<Utc>,
    pub duration_ms: Option<i32>,
    pub http_status: Option<i32>,
    pub succeeded: bool,
    pub request_level_error_code: Option<String>,
    pub worker_name: String,
}

/// One of the two student terminal-state mails, in full: `send_status.failure_code` is what drives
/// the decision to look at the relay.
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct AdminNotificationEmail {
    /// The attempt the mail was sent for.
    pub credit_registration_id: Uuid,
    pub kind: CreditRegistrationNotificationKind,
    /// The delivery this registration is pinned to, so support can find the message in the queue and
    /// tell "still the first mail" from "a second one went out".
    pub email_delivery_id: Uuid,
    pub send_status: EmailSendStatusReport,
}

/// The pipeline's own limits for asking an admin to look, from `library::credit_registration::backoff`.
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, Copy, ToSchema)]
pub struct AdminAttentionThresholds {
    pub partial_registration_secs: i64,
    pub uncertain_secs: i64,
    pub verify_window_secs: i64,
    pub not_registered_reimports: i32,
}

impl AdminAttentionThresholds {
    pub const CURRENT: Self = Self {
        partial_registration_secs: PARTIAL_REGISTRATION_ADMIN_AFTER.num_seconds(),
        uncertain_secs: UNCERTAIN_ADMIN_AFTER.num_seconds(),
        verify_window_secs: VERIFY_MAX_AGE.num_seconds(),
        not_registered_reimports: NOT_REGISTERED_REIMPORT_ADMIN_THRESHOLD,
    };
}

/// What the student did around the completion, with full timestamps, for the timeline.
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct AdminCreditRegistrationJourney {
    /// When they first picked any language version of the course.
    pub course_started_at: Option<DateTime<Utc>>,
    /// The first visit to the registration page; a check request recorded before any visit makes
    /// this the time of that request instead.
    pub first_visited_at: Option<DateTime<Utc>>,
    /// Only the latest visit is kept after the first.
    pub last_visited_at: Option<DateTime<Utc>>,
    pub last_check_requested_at: Option<DateTime<Utc>>,
    pub check_request_source: Option<EnrolmentCheckSource>,
    /// How they enrolled.
    pub enrolment_route: Option<CreditRegistrationEnrolmentRoute>,
    /// The latest "I have enrolled" press; overwritten by a later one, cleared if taken back.
    pub pressed_at: Option<DateTime<Utc>>,
    /// Sisu's own time for the enrolment we found, where Sisu gave one.
    pub sisu_enrolled_at: Option<DateTime<Utc>>,
}

/// For a student who pressed "I have enrolled" and has no linked student number: their course
/// code's enrolment list schedule, and what went out on the code since the press.
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct AdminLinkingSchedule {
    pub course_code: String,
    pub last_fetched_at: Option<DateTime<Utc>>,
    /// The latest fetch that could send linking emails; the stuck rule counts from here.
    pub last_mailing_fetch_started_at: Option<DateTime<Utc>>,
    pub next_fetch_at: DateTime<Utc>,
    pub is_fetch_failing: bool,
    pub is_enrolment_list_empty: bool,
    /// On any course sharing the code. Not attributable to this student until a link is used.
    pub linking_emails_since_press: i64,
    pub last_linking_email_at: Option<DateTime<Utc>>,
}

/// The row's standing on the Needs attention queue.
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct AdminRegistrationAttention {
    pub reasons: Vec<AttentionReason>,
    pub standing: AttentionStanding,
    pub blocking_problem: Option<BlockingProblem>,
    /// Set when the row is partly registered for too long.
    pub sisu_cause: Option<SisuRowCause>,
    /// The dismissal in force, if any; a row whose reasons all fall under it is `dismissed`.
    pub dismissed_reasons: Option<Vec<AttentionReason>>,
    pub dismissed_at: Option<DateTime<Utc>>,
    pub dismissed_by_user_id: Option<Uuid>,
    pub dismissed_by_first_name: Option<String>,
    pub dismissed_by_last_name: Option<String>,
    pub dismissal_reason: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct AdminCreditRegistrationDetails {
    pub attention_thresholds: AdminAttentionThresholds,
    pub registration: AdminCreditRegistrationRow,
    /// `None` when nothing picks the row.
    pub attention: Option<AdminRegistrationAttention>,
    /// The Needs attention row for this registration, so the page offers the actions the queue does.
    pub attention_item: Option<CreditRegistrationAttentionItem>,
    /// Read from the newest attempt, whichever attempt was asked for.
    pub journey: AdminCreditRegistrationJourney,
    /// Of the newest attempt, as `journey` is, and only while it waits for a student number after an
    /// "I have enrolled" press.
    pub linking_schedule: Option<AdminLinkingSchedule>,
    /// Every attempt for the same completion, newest first, this one included.
    pub attempts: Vec<AdminCreditRegistrationRow>,
    /// Every attempt's events, oldest first, so one timeline covers the whole completion.
    pub events: Vec<AdminCreditRegistrationEvent>,
    /// The calls the timeline refers to, newest first.
    pub suotar_api_calls: Vec<AdminSuotarApiCall>,
    /// Admin and teacher actions targeting this row.
    pub actions: Vec<CreditRegistrationAdminActionRecord>,
    /// Every mail addressed to this person, on any course.
    pub linking_emails: Vec<AdminLinkingEmail>,
    /// Linking emails sent by hand as a guess for this row's student, newest first.
    pub manual_linking_email_sends: Vec<AdminManualLinkingEmailSend>,
    /// The student mails queued for every attempt ("Please register" is `action_needed`), with the
    /// same send status the student and the teacher are shown.
    pub notification_emails: Vec<AdminNotificationEmail>,
    /// The grade the registry already held, for a row it declined as no improvement. The row's own
    /// grade is what we sent.
    pub not_improved_attainment: Option<NotImprovedAttainment>,
    /// The mooc.fi completion behind a mooc.fi row; `None` for a course module row.
    pub moocfi_completion: Option<AdminMoocfiCompletion>,
    /// The Sisu setup of the row's course code; `None` without a code.
    pub sisu_setup: Option<RegistrationSisuSetup>,
    /// Every verdict on any attempt, withdrawn and lapsed ones too, newest first.
    pub verdicts: Vec<CreditRegistrationVerdict>,
    /// Set when the completion is no longer ours to register, so the row can never be sent.
    pub subject_withdrawal: Option<SubjectWithdrawal>,
}

/// A mooc.fi completion as courses last read it, and how reporting this registration back went.
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct AdminMoocfiCompletion {
    pub moocfi_completion_id: Uuid,
    /// mooc.fi's grade verbatim, before parsing.
    pub raw_grade: Option<String>,
    pub tier: Option<i32>,
    /// The last successful read from mooc.fi.
    pub upstream_checked_at: DateTime<Utc>,
    /// When mooc.fi stopped returning the completion.
    pub upstream_missing_at: Option<DateTime<Utc>>,
    /// When another organization's registration of it was first seen on mooc.fi.
    pub registered_upstream_at: Option<DateTime<Utc>>,
    /// The earlier, registered completion with the same grade that keeps this one from
    /// being registered.
    pub registered_equivalent_moocfi_completion_id: Option<Uuid>,
    pub registration_report: AdminMoocfiRegistrationReport,
}

/// Reporting this registration back to mooc.fi.
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct AdminMoocfiRegistrationReport {
    /// A success mooc.fi is never told about: a duplicate or not-improved row after an earlier
    /// success of the same completion.
    pub is_skipped: bool,
    /// When this registration was reported to mooc.fi, or found already there.
    pub reported_at: Option<DateTime<Utc>>,
    pub attempt_count: i32,
    /// `None` until a report has been tried.
    pub next_attempt_at: Option<DateTime<Utc>>,
    pub last_error: Option<String>,
}

/// The states an admin may move a row to; everything else is the pipeline's to decide.
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone, Copy, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum AdminCreditRegistrationStateMove {
    /// Resubmit: the escape hatch out of `submission_uncertain`, and how a `misregistered` row is
    /// tried again. Cancels instead a row whose completion is withdrawn, unless it is
    /// `submission_uncertain`.
    ReadyToSubmit,
    Cancelled,
}

impl AdminCreditRegistrationStateMove {
    fn to_state(self) -> CreditRegistrationState {
        match self {
            Self::ReadyToSubmit => CreditRegistrationState::ReadyToSubmit,
            Self::Cancelled => CreditRegistrationState::Cancelled,
        }
    }
}

/// What one hand action does to a row: a state move, an enrollment verdict, or something that leaves
/// the state alone.
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone, ToSchema)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum AdminCreditRegistrationAction {
    StateMove {
        to_state: AdminCreditRegistrationStateMove,
    },
    /// Stops the row asking for a human.
    ClearNeedsAdminAttention,
    /// Makes the row due, so the phase owning its state claims it on the next pass instead of
    /// waiting out a backoff of up to a day.
    CheckNow,
    /// Sisu shows no enrollment behind the student's "I have enrolled" press. Takes the row off
    /// Needs attention and shows the student a notice until they press again or the enrollment is
    /// found. Needs no reason.
    MarkNotEnrolled {
        /// To the student, shown and emailed exactly as written.
        message: Option<String>,
        email_student: bool,
    },
    /// Like `mark_not_enrolled`, for a student who enrolled on another course.
    MarkWrongCourse {
        /// The course they enrolled on, shown to the student as written.
        wrong_course: String,
        message: Option<String>,
        email_student: bool,
    },
    /// Ends the row's standing verdict, which makes the press count again. Tells the student nothing.
    WithdrawEnrolmentVerdict,
    /// Cancels the row because the credits come some other way; the student's page says so. Sends
    /// no email.
    CancelHandledAnotherWay,
}

impl AdminCreditRegistrationAction {
    /// Whether the audit needs a reason. The verdicts carry their own message instead.
    fn requires_reason(&self) -> bool {
        !matches!(
            self,
            Self::MarkNotEnrolled { .. }
                | Self::MarkWrongCourse { .. }
                | Self::WithdrawEnrolmentVerdict
        )
    }

    /// How the audit log names the action.
    fn audit_action(&self) -> CreditRegistrationAdminAction {
        match self {
            Self::StateMove { .. } | Self::ClearNeedsAdminAttention | Self::CheckNow => {
                CreditRegistrationAdminAction::TransitionItem
            }
            Self::MarkNotEnrolled { .. } => CreditRegistrationAdminAction::MarkNotEnrolled,
            Self::MarkWrongCourse { .. } => CreditRegistrationAdminAction::MarkWrongCourse,
            Self::WithdrawEnrolmentVerdict => {
                CreditRegistrationAdminAction::WithdrawEnrolmentVerdict
            }
            Self::CancelHandledAnotherWay => CreditRegistrationAdminAction::CancelHandledAnotherWay,
        }
    }

    /// Why this action is refused on the row, or `None` if it may go ahead.
    fn refusal(
        &self,
        row: &HandActionRow<'_>,
        strictness: ResubmissionStrictness,
    ) -> Option<ResubmissionRefusal> {
        let facts = row.registration.resubmission_facts();
        match self {
            Self::StateMove { to_state } => {
                facts.admin_transition_refusal(to_state.to_state(), strictness)
            }
            Self::CancelHandledAnotherWay => {
                facts.admin_transition_refusal(CreditRegistrationState::Cancelled, strictness)
            }
            Self::CheckNow => facts.check_now_refusal(),
            // Even clearing a flag on a replaced attempt is an admin acting on the wrong row.
            Self::ClearNeedsAdminAttention if facts.is_superseded => {
                Some(ResubmissionRefusal::Superseded)
            }
            Self::ClearNeedsAdminAttention => None,
            Self::MarkNotEnrolled { .. } | Self::MarkWrongCourse { .. } => {
                if facts.is_superseded {
                    Some(ResubmissionRefusal::Superseded)
                } else if facts.state.is_success() {
                    Some(ResubmissionRefusal::AlreadySucceeded)
                } else if matches!(
                    facts.state,
                    CreditRegistrationState::Cancelled | CreditRegistrationState::Blocked
                ) {
                    Some(ResubmissionRefusal::AlreadyCancelled)
                } else if row.registration.selected_enrolment_id.is_some() {
                    Some(ResubmissionRefusal::EnrolmentFound)
                } else if !row.has_standing_press {
                    Some(ResubmissionRefusal::NoStandingPress)
                } else {
                    None
                }
            }
            Self::WithdrawEnrolmentVerdict => {
                (!row.has_standing_verdict).then_some(ResubmissionRefusal::NoStandingVerdict)
            }
        }
    }
}

/// A row with what the verdict actions are judged by.
struct HandActionRow<'a> {
    registration: &'a credit_registrations::CreditRegistration,
    has_standing_press: bool,
    has_standing_verdict: bool,
}

/// [`HandActionRow`]s for `rows`, in their order.
async fn hand_action_rows<'a>(
    conn: &mut PgConnection,
    rows: &'a [credit_registrations::CreditRegistration],
) -> Result<Vec<HandActionRow<'a>>, ControllerError> {
    let ids: Vec<Uuid> = rows.iter().map(|row| row.id).collect();
    let pressed: HashSet<Uuid> =
        credit_registration_verdicts::get_standing_press_registration_ids(conn, &ids)
            .await?
            .into_iter()
            .collect();
    let with_verdict: HashSet<Uuid> =
        credit_registration_verdicts::get_standing_by_registration_ids(conn, &ids)
            .await?
            .into_iter()
            .map(|verdict| verdict.credit_registration_id)
            .collect();
    Ok(rows
        .iter()
        .map(|registration| HandActionRow {
            registration,
            has_standing_press: pressed.contains(&registration.id),
            has_standing_verdict: with_verdict.contains(&registration.id),
        })
        .collect())
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct AdminTransitionCreditRegistrationPayload {
    pub action: AdminCreditRegistrationAction,
    /// Required for every action but the verdicts and withdrawing one.
    #[serde(default)]
    pub reason: String,
    /// Suotar has confirmed a resend is safe: send a `submission_uncertain` row without waiting
    /// out `submission_uncertain_too_recent`.
    #[serde(default)]
    pub include_uncertain: bool,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone, Copy, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum AdminTransitionOutcome {
    Applied,
    /// The row was left where it was; `refusal` says why.
    Refused,
    NoChange,
    /// Asked to resubmit, the row was cancelled instead, or left cancelled: its completion is
    /// withdrawn, so it can never be sent.
    CancelledWithdrawn,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct AdminTransitionCreditRegistrationResult {
    pub outcome: AdminTransitionOutcome,
    /// Set exactly when the outcome is `refused`.
    pub refusal: Option<ResubmissionRefusal>,
    pub state: CreditRegistrationState,
    pub needs_admin_attention: bool,
}

/// A fat-finger bound on one selection; a bigger one is taken in several passes.
const MAX_ROWS_PER_BULK_TRANSITION: i64 = 500;
const MAX_ROWS_PER_REQUEUE: i64 = 5_000;
/// A detail view's related-rows lookups (other attempts, calls, actions) never paginate; this just
/// bounds them against a pathological completion.
const MAX_RELATED_ROWS: i64 = u8::MAX as i64;

#[derive(Debug, Deserialize, ToSchema)]
pub struct AdminBulkTransitionPayload {
    pub action: AdminCreditRegistrationAction,
    pub credit_registration_ids: Vec<Uuid>,
    /// Required for every action but the verdicts and withdrawing one.
    #[serde(default)]
    pub reason: String,
    /// Judges every row as the real run would and changes nothing: the preview.
    #[serde(default)]
    pub dry_run: bool,
    /// Suotar has confirmed a resend is safe: resend the `submission_uncertain` rows too, without
    /// waiting out `submission_uncertain_too_recent`.
    #[serde(default)]
    pub include_uncertain: bool,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct AdminBulkTransitionSkipCount {
    pub refusal: ResubmissionRefusal,
    pub count: i64,
    pub credit_registration_ids: Vec<Uuid>,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct AdminBulkTransitionResult {
    /// On a dry run, how many the real run would apply.
    pub applied_count: i64,
    pub applied_credit_registration_ids: Vec<Uuid>,
    /// Asked to resubmit, cancelled instead or left cancelled: their completions are withdrawn, so
    /// they can never be sent. Not in `applied_count`.
    pub cancelled_withdrawn_credit_registration_ids: Vec<Uuid>,
    /// Most skipped first.
    pub skipped: Vec<AdminBulkTransitionSkipCount>,
    /// Distinct selected ids naming no live row.
    pub not_found_count: i64,
    pub max_rows_per_call: i64,
    pub is_dry_run: bool,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct AdminRequeueRetryablePayload {
    pub course_id: Option<Uuid>,
    pub external_credit_target_id: Option<Uuid>,
    /// A course module, or a mooc.fi code.
    pub course_module_id: Option<Uuid>,
    pub reason: String,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct AdminRequeueRetryableResult {
    pub requeued_count: i64,
    pub max_rows_per_call: i64,
}

#[derive(Debug, Deserialize)]
pub struct ListCreditRegistrationsQuery {
    page: Option<u32>,
    limit: Option<u32>,
    state: Option<Vec<CreditRegistrationState>>,
    error_code: Option<Vec<CreditRegistrationErrorCode>>,
    /// A course or a mooc.fi target.
    course_id: Option<Uuid>,
    /// A module or a mooc.fi code.
    course_module_id: Option<Uuid>,
    user_id: Option<Uuid>,
    student_number: Option<SecretString>,
    step: Option<Vec<TimelineStep>>,
    phase: Option<Vec<TimelinePhase>>,
    engagement: Option<Vec<Engagement>>,
    include_not_started: Option<bool>,
    needs_attention: Option<bool>,
    attention_reason: Option<Vec<AttentionReason>>,
    sisu_check: Option<SisuCatalogCheck>,
    sisu_course_code: Option<String>,
    attention_phase: Option<TimelinePhase>,
    attention_sisu_check: Option<SisuCatalogCheck>,
    attention_sisu_course_code: Option<String>,
    attention_reacted: Option<bool>,
    enrolment_verdict: Option<Vec<CreditRegistrationVerdictKind>>,
    submitted_after: Option<DateTime<Utc>>,
    submitted_before: Option<DateTime<Utc>>,
    search: Option<SecretString>,
    include_superseded: Option<bool>,
    sort: Option<String>,
}

/**
GET `/api/v0/main-frontend/credit-registration-admin/registrations` - A page of the ledger, filtered
and sorted.
*/
#[instrument(skip_all)]
#[utoipa::path(
    get,
    path = "/registrations",
    operation_id = "listCreditRegistrationsForAdmin",
    tag = "credit-registration-admin",
    params(
        ("page" = Option<u32>, Query, description = "Page number, from 1"),
        ("limit" = Option<u32>, Query, description = "Rows per page"),
        ("state" = Option<Vec<CreditRegistrationState>>, Query, description = "Ledger states; repeat the parameter for several"),
        ("error_code" = Option<Vec<CreditRegistrationErrorCode>>, Query, description = "Error codes; repeat the parameter for several"),
        ("course_id" = Option<Uuid>, Query, description = "Course or mooc.fi target filter"),
        ("course_module_id" = Option<Uuid>, Query, description = "Course module or mooc.fi code filter"),
        ("user_id" = Option<Uuid>, Query, description = "Student filter"),
        ("student_number" = Option<String>, Query, description = "Exact student number, frozen on the row or linked to the account"),
        ("step" = Option<Vec<TimelineStep>>, Query, description = "Timeline steps; repeat the parameter for several. A row waiting for a student number matches only if it completed since account linking began, as the overview counts it"),
        ("phase" = Option<Vec<TimelinePhase>>, Query, description = "Timeline phases; repeat for several. With `step`, only the steps in these phases"),
        ("engagement" = Option<Vec<Engagement>>, Query, description = "Only rows at a step that waits on the student whose student did this; repeat for several"),
        ("include_not_started" = Option<bool>, Query, description = "Include rows at a step that waits on the student whose student has not started; left out by default"),
        ("needs_attention" = Option<bool>, Query, description = "Only rows counted in Needs attention"),
        ("attention_reason" = Option<Vec<AttentionReason>>, Query, description = "Only rows the Needs attention queue picks for one of these reasons, whatever their section; repeat for several"),
        ("sisu_check" = Option<SisuCatalogCheck>, Query, description = "Only rows a Sisu setup problem of this check accounts for; with `sisu_course_code`, only on that code"),
        ("sisu_course_code" = Option<String>, Query, description = "Only rows a Sisu setup problem on this course code accounts for, matched as course codes are"),
        ("attention_phase" = Option<TimelinePhase>, Query, description = "Only the rows the Needs attention tab lists under this phase"),
        ("attention_sisu_check" = Option<SisuCatalogCheck>, Query, description = "With `attention_sisu_course_code`: only the rows the Needs attention tab lists in this Sisu problem's group"),
        ("attention_sisu_course_code" = Option<String>, Query, description = "With `attention_sisu_check`: the group's course code exactly as the Needs attention tab gives it"),
        ("attention_reacted" = Option<bool>, Query, description = "Only Needs attention rows someone has, or has not, reacted to, as the Needs attention tab's `reacted` filter decides it"),
        ("enrolment_verdict" = Option<Vec<CreditRegistrationVerdictKind>>, Query, description = "Only rows with a standing verdict of one of these kinds (not_enrolled, wrong_course); repeat for several"),
        ("submitted_after" = Option<DateTime<Utc>>, Query, description = "Submitted at or after"),
        ("submitted_before" = Option<DateTime<Utc>>, Query, description = "Submitted at or before"),
        ("search" = Option<String>, Query, description = "Name, email, student number, attainment id, stored error text, or a uuid"),
        ("include_superseded" = Option<bool>, Query, description = "Include replaced attempts"),
        ("sort" = Option<String>, Query, description = "last_activity (the default; rows counted in Needs attention first), created, time_in_state or attempts")
    ),
    responses(
        (status = 200, description = "A page of the ledger", body = Page<AdminCreditRegistrationRow>)
    )
)]
pub async fn list_credit_registrations_for_admin(
    user: AuthUser,
    pool: web::Data<PgPool>,
    query: MultiQuery<ListCreditRegistrationsQuery>,
    app_conf: web::Data<ApplicationConfiguration>,
) -> ControllerResult<web::Json<Page<AdminCreditRegistrationRow>>> {
    let mut conn = pool.acquire().await?;
    let token = authorize_credit_registration_admin(&mut conn, user.id).await?;

    let pagination = parse_pagination(query.page, query.limit, 50)?;
    let selection = ListSelection::resolve(&mut conn, &app_conf, &query).await?;
    let filters = selection.filters(&query, &app_conf);
    let rows = credit_registrations::get_admin_facing(
        &mut conn,
        &filters,
        selection.sort,
        pagination.limit(),
        pagination.offset(),
    )
    .await?;
    let total_count = rows.first().map_or(0, |row| row.total_count);
    let attention = match selection.whole_queue {
        Some(queue) => queue,
        None => {
            let page_ids: Vec<Uuid> = rows.iter().map(|row| row.id).collect();
            AttentionLookup::load(&mut conn, &app_conf, Some(&page_ids), false, None).await?
        }
    };
    let marks = HandCheckMarks::load(&mut conn, &rows).await?;
    let data = rows
        .into_iter()
        .map(|row| to_admin_row(row, &attention, &marks))
        .collect();

    token.authorized_ok(web::Json(Page::new(pagination, data, total_count)))
}

/**
GET `/api/v0/main-frontend/credit-registration-admin/registrations/matching-ids` - The ids of every
row the list query matches, in the list's order: a selection resolved in one go rather than page
by page. Ignores `page` and `limit`.
*/
#[instrument(skip_all)]
#[utoipa::path(
    get,
    path = "/registrations/matching-ids",
    operation_id = "listCreditRegistrationIdsForAdmin",
    tag = "credit-registration-admin",
    params(
        ("state" = Option<Vec<CreditRegistrationState>>, Query, description = "As in `listCreditRegistrationsForAdmin`"),
        ("error_code" = Option<Vec<CreditRegistrationErrorCode>>, Query, description = "As in `listCreditRegistrationsForAdmin`"),
        ("course_id" = Option<Uuid>, Query, description = "As in `listCreditRegistrationsForAdmin`"),
        ("course_module_id" = Option<Uuid>, Query, description = "As in `listCreditRegistrationsForAdmin`"),
        ("user_id" = Option<Uuid>, Query, description = "As in `listCreditRegistrationsForAdmin`"),
        ("student_number" = Option<String>, Query, description = "As in `listCreditRegistrationsForAdmin`"),
        ("step" = Option<Vec<TimelineStep>>, Query, description = "As in `listCreditRegistrationsForAdmin`"),
        ("phase" = Option<Vec<TimelinePhase>>, Query, description = "As in `listCreditRegistrationsForAdmin`"),
        ("engagement" = Option<Vec<Engagement>>, Query, description = "As in `listCreditRegistrationsForAdmin`"),
        ("include_not_started" = Option<bool>, Query, description = "As in `listCreditRegistrationsForAdmin`"),
        ("needs_attention" = Option<bool>, Query, description = "As in `listCreditRegistrationsForAdmin`"),
        ("attention_reason" = Option<Vec<AttentionReason>>, Query, description = "As in `listCreditRegistrationsForAdmin`"),
        ("sisu_check" = Option<SisuCatalogCheck>, Query, description = "As in `listCreditRegistrationsForAdmin`"),
        ("sisu_course_code" = Option<String>, Query, description = "As in `listCreditRegistrationsForAdmin`"),
        ("attention_phase" = Option<TimelinePhase>, Query, description = "As in `listCreditRegistrationsForAdmin`"),
        ("attention_sisu_check" = Option<SisuCatalogCheck>, Query, description = "As in `listCreditRegistrationsForAdmin`"),
        ("attention_sisu_course_code" = Option<String>, Query, description = "As in `listCreditRegistrationsForAdmin`"),
        ("attention_reacted" = Option<bool>, Query, description = "As in `listCreditRegistrationsForAdmin`"),
        ("enrolment_verdict" = Option<Vec<CreditRegistrationVerdictKind>>, Query, description = "As in `listCreditRegistrationsForAdmin`"),
        ("submitted_after" = Option<DateTime<Utc>>, Query, description = "As in `listCreditRegistrationsForAdmin`"),
        ("submitted_before" = Option<DateTime<Utc>>, Query, description = "As in `listCreditRegistrationsForAdmin`"),
        ("search" = Option<String>, Query, description = "As in `listCreditRegistrationsForAdmin`"),
        ("include_superseded" = Option<bool>, Query, description = "As in `listCreditRegistrationsForAdmin`"),
        ("sort" = Option<String>, Query, description = "As in `listCreditRegistrationsForAdmin`")
    ),
    responses(
        (status = 200, description = "Every matching id, in list order", body = Vec<Uuid>)
    )
)]
pub async fn list_credit_registration_ids_for_admin(
    user: AuthUser,
    pool: web::Data<PgPool>,
    query: MultiQuery<ListCreditRegistrationsQuery>,
    app_conf: web::Data<ApplicationConfiguration>,
) -> ControllerResult<web::Json<Vec<Uuid>>> {
    let mut conn = pool.acquire().await?;
    let token = authorize_credit_registration_admin(&mut conn, user.id).await?;

    let selection = ListSelection::resolve(&mut conn, &app_conf, &query).await?;
    let ids = credit_registrations::get_admin_facing(
        &mut conn,
        &selection.filters(&query, &app_conf),
        selection.sort,
        i64::MAX,
        0,
    )
    .await?
    .into_iter()
    .map(|row| row.id)
    .collect();

    token.authorized_ok(web::Json(ids))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct AdminCreditRegistrationsByIdsPayload {
    /// At most one bulk call's worth.
    pub credit_registration_ids: Vec<Uuid>,
}

/**
POST `/api/v0/main-frontend/credit-registration-admin/registrations/by-ids` - The ledger rows with
these ids, replaced attempts included, oldest first. Ids naming no live row are left out.
*/
#[instrument(skip_all)]
#[utoipa::path(
    post,
    path = "/registrations/by-ids",
    operation_id = "getCreditRegistrationsForAdminByIds",
    tag = "credit-registration-admin",
    request_body = AdminCreditRegistrationsByIdsPayload,
    responses(
        (status = 200, description = "The rows", body = Vec<AdminCreditRegistrationRow>),
        (status = 400, description = "More ids than one call may take")
    )
)]
pub async fn get_credit_registrations_for_admin_by_ids(
    user: AuthUser,
    pool: web::Data<PgPool>,
    payload: web::Json<AdminCreditRegistrationsByIdsPayload>,
    app_conf: web::Data<ApplicationConfiguration>,
) -> ControllerResult<web::Json<Vec<AdminCreditRegistrationRow>>> {
    let mut conn = pool.acquire().await?;
    let token = authorize_credit_registration_admin(&mut conn, user.id).await?;

    let ids = &payload.credit_registration_ids;
    if ids.len() as i64 > MAX_ROWS_PER_BULK_TRANSITION {
        return Err(controller_err!(
            BadRequest,
            format!("At most {MAX_ROWS_PER_BULK_TRANSITION} registrations per call.")
        ));
    }
    let rows = credit_registrations::get_admin_facing(
        &mut conn,
        &AdminCreditRegistrationFilters {
            credit_registration_ids: Some(ids),
            include_superseded: true,
            ..AdminCreditRegistrationFilters::default()
        },
        AdminCreditRegistrationSort::Created,
        MAX_ROWS_PER_BULK_TRANSITION,
        0,
    )
    .await?;
    let row_ids: Vec<Uuid> = rows.iter().map(|row| row.id).collect();
    let attention =
        AttentionLookup::load(&mut conn, &app_conf, Some(&row_ids), false, None).await?;
    let marks = HandCheckMarks::load(&mut conn, &rows).await?;
    let data = rows
        .into_iter()
        .map(|row| to_admin_row(row, &attention, &marks))
        .collect();

    token.authorized_ok(web::Json(data))
}

/// What a ledger list query selects, resolved once: shared by a page of rows and the ids of every
/// match.
struct ListSelection {
    sort: AdminCreditRegistrationSort,
    /// Loaded when the query narrows by Needs attention or sorts it first.
    whole_queue: Option<AttentionLookup>,
    needs_attention_ids: Option<Vec<Uuid>>,
    selected_ids: Option<Vec<Uuid>>,
    steps: Vec<TimelineStep>,
}

impl ListSelection {
    async fn resolve(
        conn: &mut PgConnection,
        app_conf: &ApplicationConfiguration,
        query: &ListCreditRegistrationsQuery,
    ) -> Result<Self, ControllerError> {
        let sort = match query.sort.as_deref() {
            Some("created") => AdminCreditRegistrationSort::Created,
            Some("time_in_state") => AdminCreditRegistrationSort::TimeInState,
            Some("attempts") => AdminCreditRegistrationSort::Attempts,
            _ => AdminCreditRegistrationSort::LastActivity,
        };
        let only_needs_attention = query.needs_attention.unwrap_or(false);
        let attention_reasons: &[AttentionReason] =
            query.attention_reason.as_deref().unwrap_or_default();
        let sisu_course_key =
            non_empty(query.sisu_course_code.as_deref()).map(course_code_match_key);
        let is_selected_by_sisu_problem = query.sisu_check.is_some() || sisu_course_key.is_some();
        let section_selector = attention_section_selector(query)?;
        let is_selected_by_attention = only_needs_attention
            || !attention_reasons.is_empty()
            || is_selected_by_sisu_problem
            || section_selector.is_some()
            || query.attention_reacted.is_some();
        let whole_queue =
            if is_selected_by_attention || sort == AdminCreditRegistrationSort::LastActivity {
                Some(
                    AttentionLookup::load(
                        conn,
                        app_conf,
                        None,
                        query.attention_reacted.is_some(),
                        None,
                    )
                    .await?,
                )
            } else {
                None
            };
        let needs_attention_ids = whole_queue
            .as_ref()
            .filter(|_| sort == AdminCreditRegistrationSort::LastActivity)
            .map(|queue| queue.ids(|row| row.standing == AttentionStanding::NeedsAttention));
        let selected_ids = whole_queue
            .as_ref()
            .filter(|_| is_selected_by_attention)
            .map(|queue| {
                queue.ids(|row| {
                    (!only_needs_attention || row.standing == AttentionStanding::NeedsAttention)
                        && (attention_reasons.is_empty()
                            || row
                                .reasons
                                .iter()
                                .any(|reason| attention_reasons.contains(reason)))
                        && (!is_selected_by_sisu_problem
                            || row.is_held_up_by_sisu_problem(
                                query.sisu_check,
                                sisu_course_key.as_deref(),
                            ))
                        && section_selector
                            .is_none_or(|selector| row.section.is_selected_by(selector))
                        && query.attention_reacted.is_none_or(|reacted| {
                            row.standing != AttentionStanding::Dismissed
                                && queue.reacted_ids.contains(&row.id) == reacted
                        })
                })
            });
        let verdict_ids = match query.enrolment_verdict.as_deref() {
            Some(kinds) if !kinds.is_empty() => Some(
                credit_registration_verdicts::get_standing_registration_ids(conn, kinds).await?,
            ),
            _ => None,
        };
        let selected_ids = match (selected_ids, verdict_ids) {
            (Some(selected), Some(verdict)) => {
                let verdict: HashSet<Uuid> = verdict.into_iter().collect();
                Some(
                    selected
                        .into_iter()
                        .filter(|id| verdict.contains(id))
                        .collect(),
                )
            }
            (selected, verdict) => selected.or(verdict),
        };
        let steps = steps_in_phases(
            query.step.as_deref().unwrap_or_default(),
            query.phase.as_deref().unwrap_or_default(),
        );
        Ok(Self {
            sort,
            whole_queue,
            needs_attention_ids,
            selected_ids,
            steps,
        })
    }

    fn filters<'a>(
        &'a self,
        query: &'a ListCreditRegistrationsQuery,
        app_conf: &ApplicationConfiguration,
    ) -> AdminCreditRegistrationFilters<'a> {
        let search = non_empty(expose_option(&query.search));
        AdminCreditRegistrationFilters {
            states: query.state.as_deref(),
            error_codes: query.error_code.as_deref(),
            course_id: query.course_id,
            credit_unit_id: query.course_module_id,
            user_id: query.user_id,
            student_number: non_empty(expose_option(&query.student_number)),
            steps: &self.steps,
            engagements: query.engagement.as_deref().unwrap_or_default(),
            hide_not_started: !query.include_not_started.unwrap_or(false),
            account_linking_since: app_conf.suotar_configuration.account_linking_since,
            first_ids: self.needs_attention_ids.as_deref(),
            credit_registration_ids: self.selected_ids.as_deref(),
            submitted_after: query.submitted_after,
            submitted_before: query.submitted_before,
            search,
            search_id: search.and_then(|search| Uuid::parse_str(search).ok()),
            include_superseded: query.include_superseded.unwrap_or(false),
            ..AdminCreditRegistrationFilters::default()
        }
    }
}

/**
GET `/api/v0/main-frontend/credit-registration-admin/registrations/{credit_registration_id}` - One
row with its timeline, the calls that timeline refers to, the other attempts for the same completion,
the actions taken on it and its linking mails.
*/
#[instrument(skip_all, fields(credit_registration_id = ?credit_registration_id))]
#[utoipa::path(
    get,
    path = "/registrations/{credit_registration_id}",
    operation_id = "getCreditRegistrationForAdmin",
    tag = "credit-registration-admin",
    params(("credit_registration_id" = Uuid, Path, description = "Credit registration id")),
    responses(
        (status = 200, description = "The row and everything that happened to it", body = AdminCreditRegistrationDetails),
        (status = 404, description = "No such registration")
    )
)]
pub async fn get_credit_registration_for_admin(
    user: AuthUser,
    pool: web::Data<PgPool>,
    credit_registration_id: web::Path<Uuid>,
    app_conf: web::Data<ApplicationConfiguration>,
) -> ControllerResult<web::Json<AdminCreditRegistrationDetails>> {
    let mut conn = pool.acquire().await?;
    let token = authorize_credit_registration_admin(&mut conn, user.id).await?;

    let id = *credit_registration_id;
    let registration = one_admin_row(&mut conn, id)
        .await?
        .ok_or_else(|| controller_err!(NotFound, "Not found.".to_string()))?;
    let attempts = credit_registrations::get_admin_facing(
        &mut conn,
        &AdminCreditRegistrationFilters {
            user_id: Some(registration.user_id),
            course_id: registration.course_id,
            subject_id: Some(registration.subject_id),
            include_superseded: true,
            ..AdminCreditRegistrationFilters::default()
        },
        AdminCreditRegistrationSort::Created,
        MAX_RELATED_ROWS,
        0,
    )
    .await?;
    let attempt_ids: Vec<Uuid> = attempts.iter().map(|attempt| attempt.id).collect();
    let mut attention_lookup =
        AttentionLookup::load(&mut conn, &app_conf, Some(&attempt_ids), false, Some(id)).await?;
    let newest_attempt_id = attempts.first().map_or(id, |attempt| attempt.id);
    let marks = HandCheckMarks::load(&mut conn, &attempts).await?;
    let attempts: Vec<AdminCreditRegistrationRow> = attempts
        .into_iter()
        .map(|row| to_admin_row(row, &attention_lookup, &marks))
        .collect();
    let verdicts =
        credit_registration_verdicts::get_by_registration_ids(&mut conn, &attempt_ids).await?;

    let attempt_events =
        models::credit_registration_events::get_by_registration_ids(&mut conn, &attempt_ids)
            .await?;
    let events: Vec<AdminCreditRegistrationEvent> = attempt_events
        .into_iter()
        .map(|event| AdminCreditRegistrationEvent {
            id: event.id,
            credit_registration_id: event.credit_registration_id,
            created_at: event.created_at,
            kind: event.kind,
            from_state: event.from_state,
            to_state: event.to_state,
            sisu_rejection_reasons: event.sisu_rejection_reasons(),
            error_code: event.error_code,
            message: event.message,
            actor_user_id: event.actor_user_id,
            suotar_api_call_id: event.suotar_api_call_id,
            suotar_code: event
                .details
                .as_ref()
                .and_then(|details| details.pointer("/response/code"))
                .and_then(|code| code.as_str())
                .map(str::to_string),
            details: event.details,
            request_item_id: event.request_item_id,
            suotar_endpoint: event.suotar_endpoint,
            suotar_requested_at: event.suotar_requested_at,
            suotar_answered_at: event.suotar_answered_at,
            suotar_answer: event.suotar_answer,
        })
        .collect();
    let suotar_api_calls =
        suotar_api_calls::get_by_credit_registration_id(&mut conn, id, MAX_RELATED_ROWS)
            .await?
            .into_iter()
            .map(to_admin_api_call)
            .collect();
    let actions = models::credit_registration_admin_actions::get_page(
        &mut conn,
        &CreditRegistrationAdminActionFilters {
            target_kind: Some(CreditRegistrationAdminActionTarget::CreditRegistration),
            target_id: Some(id),
            ..Default::default()
        },
        MAX_RELATED_ROWS,
        0,
    )
    .await?
    .into_iter()
    .map(|row| row.action)
    .collect();

    let sisu_person_id = match &registration.sisu_person_id {
        Some(person_id) => Some(person_id.clone()),
        None => verified_student_numbers::get_latest_including_deleted_by_user_id(
            &mut conn,
            registration.user_id,
        )
        .await?
        .and_then(|link| link.sisu_person_id),
    };
    let linking_emails = match sisu_person_id {
        Some(person_id) => {
            let mails = credit_registration_account_linking_emails::get_by_sisu_person_id(
                &mut conn,
                person_id.expose_secret(),
            )
            .await?;
            build_linking_emails(&mut conn, mails).await?
        }
        None => Vec::new(),
    };

    let source_id = registration
        .course_id
        .or(registration.external_credit_target_id);
    let manual_linking_email_sends =
        manual_linking_email_sends_by_registration(&mut conn, source_id.as_slice())
            .await?
            .remove(&id)
            .unwrap_or_default();

    let notification_emails = student_notifications::get_for_registrations(&mut conn, &attempt_ids)
        .await?
        .into_iter()
        .map(
            |mail: RegistrationNotificationEmail| AdminNotificationEmail {
                credit_registration_id: mail.credit_registration_id,
                kind: mail.kind,
                email_delivery_id: mail.email_delivery_id,
                send_status: mail.send_status,
            },
        )
        .collect();

    let not_improved_attainment =
        models::credit_registration_events::get_not_improved_attainment(&mut conn, id).await?;

    let moocfi_completion = match registration.external_completion_id {
        Some(external_completion_id) => {
            let completion = models::external_completions::get_by_id_including_deleted(
                &mut conn,
                external_completion_id,
            )
            .await?;
            let report =
                models::library::credit_registration::moocfi_report::get_registration_report(
                    &mut conn, id,
                )
                .await?;
            let registered_equivalent_moocfi_completion_id =
                models::external_completions::get_registered_equivalents(
                    &mut conn,
                    &[external_completion_id],
                )
                .await?
                .remove(&external_completion_id);
            Some(AdminMoocfiCompletion {
                moocfi_completion_id: completion.moocfi_completion_id,
                raw_grade: completion.raw_grade,
                tier: completion.tier,
                upstream_checked_at: completion.upstream_checked_at,
                upstream_missing_at: completion.upstream_missing_at,
                registered_upstream_at: completion.registered_upstream_at,
                registered_equivalent_moocfi_completion_id,
                registration_report: AdminMoocfiRegistrationReport {
                    is_skipped: report.is_skipped,
                    reported_at: report.reported_at,
                    attempt_count: report.attempt_count,
                    next_attempt_at: report.next_attempt_at,
                    last_error: report.last_error,
                },
            })
        }
        None => None,
    };

    // The frozen code is what the attempt and its enrolment were for; until it freezes, the
    // current one is all there is.
    let sisu_setup = match registration
        .uh_course_code
        .as_deref()
        .or(registration.current_uh_course_code.as_deref())
        .map(str::trim)
        .filter(|code| !code.is_empty())
    {
        Some(course_code) => Some(
            load_registration_sisu_setup(
                &mut conn,
                &RegistrationSisuFacts {
                    course_code,
                    realisation_id: registration.selected_enrolment_realisation_id.as_deref(),
                    registration: RegistrationFacts {
                        enrolment_kind: registration.selected_enrolment_kind.as_deref(),
                        state: registration.state,
                        error_code: registration.error_code,
                        rejection_reasons: &rejection_reasons_of(
                            registration.error_code,
                            registration.error_message.as_deref(),
                        ),
                    },
                },
            )
            .await?,
        ),
        None => None,
    };

    let journey = credit_registrations::get_registration_journey(&mut conn, newest_attempt_id)
        .await?
        .map(|journey| AdminCreditRegistrationJourney {
            course_started_at: journey.course_started_at,
            first_visited_at: journey.first_visited_at,
            last_visited_at: journey.last_visited_at,
            last_check_requested_at: journey.last_check_requested_at,
            check_request_source: journey.check_request_source,
            enrolment_route: journey.enrolment_route,
            pressed_at: journey.pressed_at,
            sisu_enrolled_at: journey
                .selected_enrolment_date_time
                .as_deref()
                .and_then(|text| DateTime::parse_from_rfc3339(text).ok())
                .map(|at| at.with_timezone(&Utc))
                .or(journey.checked_enrolled_at),
        })
        .ok_or_else(|| controller_err!(NotFound, "Not found.".to_string()))?;
    let linking_schedule = linking_schedule_for(
        &mut conn,
        newest_attempt_id,
        app_conf.suotar_configuration.account_linking_since,
    )
    .await?;
    let attention = attention_lookup
        .get(id)
        .map(|row| AdminRegistrationAttention {
            reasons: row.reasons.clone(),
            standing: row.standing,
            blocking_problem: row.blocking_problem.clone(),
            sisu_cause: row.sisu_cause.clone(),
            dismissed_reasons: row.dismissed_reasons.clone(),
            dismissed_at: row.dismissed_at,
            dismissed_by_user_id: row.dismissed_by_user_id,
            dismissed_by_first_name: row.dismissed_by_first_name.clone(),
            dismissed_by_last_name: row.dismissed_by_last_name.clone(),
            dismissal_reason: row.dismissal_reason.clone(),
        });

    let notes =
        models::credit_registration_admin_actions::get_notes_by_registrations(&mut conn, &[id])
            .await?;
    let subject_withdrawal = subject_withdrawal::get_for_registration(&mut conn, id).await?;
    let attention_item = attention_lookup.take_item(
        manual_linking_email_sends.clone(),
        notes,
        subject_withdrawal.clone(),
    );

    token.authorized_ok(web::Json(AdminCreditRegistrationDetails {
        attention_thresholds: AdminAttentionThresholds::CURRENT,
        registration: to_admin_row(registration, &attention_lookup, &marks),
        verdicts,
        attention,
        attention_item,
        journey,
        linking_schedule,
        attempts,
        events,
        suotar_api_calls,
        actions,
        linking_emails,
        manual_linking_email_sends,
        notification_emails,
        not_improved_attainment,
        moocfi_completion,
        sisu_setup,
        subject_withdrawal,
    }))
}

/**
POST `/api/v0/main-frontend/credit-registration-admin/registrations/{credit_registration_id}/transition`
- Moves one row by hand.

The escape hatch out of `submission_uncertain`, which the pipeline never leaves on its own because
re-importing could put a second attainment on a real transcript. Even here, a row is not resubmitted
while Suotar may still hold its earlier submission as pending (`submission_uncertain_too_recent`,
`submission_pending`), unless `include_uncertain` lifts the former after Suotar has confirmed it is
safe. The row's `hand_actions` says in advance what this refuses.
*/
#[instrument(skip_all, fields(credit_registration_id = ?credit_registration_id))]
#[utoipa::path(
    post,
    path = "/registrations/{credit_registration_id}/transition",
    operation_id = "adminTransitionCreditRegistration",
    tag = "credit-registration-admin",
    params(("credit_registration_id" = Uuid, Path, description = "Credit registration id")),
    request_body = AdminTransitionCreditRegistrationPayload,
    responses(
        (status = 200, description = "What the transition did", body = AdminTransitionCreditRegistrationResult),
        (status = 422, description = "No reason given"),
        (status = 404, description = "No such registration")
    )
)]
pub async fn admin_transition_credit_registration(
    user: AuthUser,
    pool: web::Data<PgPool>,
    credit_registration_id: web::Path<Uuid>,
    payload: web::Json<AdminTransitionCreditRegistrationPayload>,
    app_conf: web::Data<ApplicationConfiguration>,
) -> ControllerResult<web::Json<AdminTransitionCreditRegistrationResult>> {
    let mut conn = pool.acquire().await?;
    let token = authorize_credit_registration_admin(&mut conn, user.id).await?;

    let result = transition_one(
        &mut conn,
        user.id,
        *credit_registration_id,
        &payload.action,
        &payload.reason,
        &app_conf.base_url,
        TransitionOptions {
            include_uncertain: payload.include_uncertain,
            ..TransitionOptions::default()
        },
    )
    .await?;
    token.authorized_ok(web::Json(result))
}

/// How [`transition_one`] runs.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct TransitionOptions {
    /// Lets a `submission_uncertain` row through once Suotar has confirmed it is safe.
    pub include_uncertain: bool,
    /// Only whether the action would be refused.
    pub dry_run: bool,
    /// Ties the audit row to the other rows of one batch run.
    pub batch_id: Option<Uuid>,
}

/// One row's hand action, audited, in its own transaction. `reason` may be blank for the actions
/// that need none.
pub(super) async fn transition_one(
    conn: &mut PgConnection,
    actor_user_id: Uuid,
    id: Uuid,
    action: &AdminCreditRegistrationAction,
    reason: &str,
    base_url: &str,
    options: TransitionOptions,
) -> Result<AdminTransitionCreditRegistrationResult, ControllerError> {
    let reason = action_reason(action, reason)?;
    let mut tx = conn.begin().await?;
    // Locked before the standing press and verdict are read, so two admins answering the same press
    // cannot both record a verdict.
    let rows = credit_registrations::get_by_ids_for_update(&mut tx, &[id]).await?;
    let [row] = rows.as_slice() else {
        return Err(controller_err!(
            NotFound,
            "No such credit registration.".to_string()
        ));
    };
    if row.superseded_by_id.is_some() {
        return Err(controller_err!(
            BadRequest,
            "This attempt has been replaced by a later one. Act on the later one.".to_string()
        ));
    }
    let hand_rows = hand_action_rows(&mut tx, &rows).await?;
    let [hand_row] = hand_rows.as_slice() else {
        unreachable!("one row in, one row out");
    };

    // `Any`: a human is already looking at this one row, so unlike the bulk transition below it is
    // not refused for being `submission_uncertain`.
    let strictness = if options.include_uncertain {
        ResubmissionStrictness::AnyConfirmedSafeBySuotar
    } else {
        ResubmissionStrictness::Any
    };
    if let Some(refusal) = action.refusal(hand_row, strictness) {
        return Ok(AdminTransitionCreditRegistrationResult {
            outcome: AdminTransitionOutcome::Refused,
            refusal: Some(refusal),
            state: row.state,
            needs_admin_attention: row.needs_admin_attention,
        });
    }
    if options.dry_run {
        return Ok(AdminTransitionCreditRegistrationResult {
            outcome: AdminTransitionOutcome::Applied,
            refusal: None,
            state: row.state,
            needs_admin_attention: row.needs_admin_attention,
        });
    }

    let withdrawals = withdrawals_cancelling_resubmit(&mut tx, action, &rows).await?;
    let applied = apply_transition(
        &mut tx,
        row,
        action,
        withdrawals.get(&id),
        actor_user_id,
        reason,
        base_url,
    )
    .await?;
    if applied.needs_due_now {
        credit_registrations::make_due_now_batch(
            &mut tx,
            &[id],
            EnrolmentCheckSource::AdminRequest,
        )
        .await?;
    }
    let mut details = serde_json::json!({
        "outcome": applied.outcome,
        "action": action,
        "include_uncertain": options.include_uncertain,
    });
    if let Some(batch_id) = options.batch_id {
        details["batch"] = serde_json::json!({ "id": batch_id });
    }
    models::credit_registration_admin_actions::record(
        &mut tx,
        &NewCreditRegistrationAdminAction {
            target_id: Some(id),
            reason: reason.map(str::to_string),
            before_state: Some(row.state),
            after_state: Some(applied.state),
            details: Some(details),
            affected_row_count: Some(1),
            ..NewCreditRegistrationAdminAction::new(
                action.audit_action(),
                CreditRegistrationAdminActionTarget::CreditRegistration,
                actor_user_id,
                GLOBAL_ADMIN_ROLE,
            )
        },
    )
    .await?;
    tx.commit().await?;

    Ok(AdminTransitionCreditRegistrationResult {
        outcome: applied.outcome,
        refusal: None,
        state: applied.state,
        needs_admin_attention: applied.needs_admin_attention,
    })
}

/**
POST `/api/v0/main-frontend/credit-registration-admin/registrations/bulk-transition` - Moves a
selection of rows by hand, one transaction for the lot.

Resubmitting or cancelling refuses every row in `submission_uncertain`, whatever the selection
said. Taking one of those back to `ready_to_submit` is a decision about one student's transcript,
made after somebody has looked the attainment up; a checkbox in a list is not that, and a mis-click
here would put a second attainment on every one of them. Those rows are reported back untouched, to
be dealt with one at a time, as is a row whose earlier submission Suotar still holds open
(`submission_pending`). The exception is `include_uncertain`, for when Suotar has confirmed that it
would reject a duplicate: resubmitting then sends the `submission_uncertain` rows too. Each attention
item's `hand_actions` says in advance what this skips.
*/
#[instrument(skip_all)]
#[utoipa::path(
    post,
    path = "/registrations/bulk-transition",
    operation_id = "adminBulkTransitionCreditRegistrations",
    tag = "credit-registration-admin",
    request_body = AdminBulkTransitionPayload,
    responses(
        (status = 200, description = "What each selected row did", body = AdminBulkTransitionResult),
        (status = 422, description = "No reason given, or more ids than one call may take")
    )
)]
pub async fn admin_bulk_transition_credit_registrations(
    user: AuthUser,
    pool: web::Data<PgPool>,
    payload: web::Json<AdminBulkTransitionPayload>,
    app_conf: web::Data<ApplicationConfiguration>,
) -> ControllerResult<web::Json<AdminBulkTransitionResult>> {
    let mut conn = pool.acquire().await?;
    let token = authorize_credit_registration_admin(&mut conn, user.id).await?;

    let reason = action_reason(&payload.action, &payload.reason)?;
    if payload.credit_registration_ids.len() as i64 > MAX_ROWS_PER_BULK_TRANSITION {
        return Err(controller_err!(
            BadRequest,
            format!("At most {MAX_ROWS_PER_BULK_TRANSITION} registrations per call.")
        ));
    }

    if payload.credit_registration_ids.is_empty() {
        return Err(controller_err!(
            BadRequest,
            "Select at least one registration.".to_string()
        ));
    }
    // A selection built by clicking can name the same row twice, and reporting the duplicate as a
    // registration that does not exist would send an admin looking for a deleted row.
    let ids: Vec<Uuid> = payload
        .credit_registration_ids
        .iter()
        .copied()
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();

    let mut tx = conn.begin().await?;
    // Locked, and read inside the transaction: each row's refusal is judged here and acted on below,
    // so a row the pipeline moves in between would make `apply_transition` refuse it and take every
    // row already applied down with it.
    let rows = credit_registrations::get_by_ids_for_update(&mut tx, &ids).await?;
    let hand_rows = hand_action_rows(&mut tx, &rows).await?;

    let strictness = if payload.include_uncertain {
        ResubmissionStrictness::AnyConfirmedSafeBySuotar
    } else {
        ResubmissionStrictness::AnyExceptSubmissionUncertain
    };
    let withdrawals = withdrawals_cancelling_resubmit(&mut tx, &payload.action, &rows).await?;
    let mut applied_ids = Vec::new();
    let mut cancelled_withdrawn_ids = Vec::new();
    let mut applied_rows = Vec::new();
    let mut due_now_ids = Vec::new();
    let mut skipped: HashMap<ResubmissionRefusal, Vec<Uuid>> = HashMap::new();
    for hand_row in &hand_rows {
        let row = hand_row.registration;
        match payload.action.refusal(hand_row, strictness) {
            Some(refusal) => skipped.entry(refusal).or_default().push(row.id),
            None => {
                let withdrawal = withdrawals.get(&row.id);
                if !payload.dry_run {
                    let applied = apply_transition(
                        &mut tx,
                        row,
                        &payload.action,
                        withdrawal,
                        user.id,
                        reason,
                        &app_conf.base_url,
                    )
                    .await?;
                    if applied.needs_due_now {
                        due_now_ids.push(row.id);
                    }
                    applied_rows.push((row.id, row.state, applied));
                }
                if withdrawal.is_some() {
                    cancelled_withdrawn_ids.push(row.id);
                } else {
                    applied_ids.push(row.id);
                }
            }
        }
    }
    let mut skipped: Vec<AdminBulkTransitionSkipCount> = skipped
        .into_iter()
        .map(|(refusal, ids)| AdminBulkTransitionSkipCount {
            refusal,
            count: ids.len() as i64,
            credit_registration_ids: ids,
        })
        .collect();
    skipped.sort_by_key(|skip| std::cmp::Reverse(skip.count));
    let result = AdminBulkTransitionResult {
        applied_count: applied_ids.len() as i64,
        applied_credit_registration_ids: applied_ids,
        cancelled_withdrawn_credit_registration_ids: cancelled_withdrawn_ids,
        skipped,
        not_found_count: ids.len() as i64 - rows.len() as i64,
        max_rows_per_call: MAX_ROWS_PER_BULK_TRANSITION,
        is_dry_run: payload.dry_run,
    };
    if payload.dry_run {
        tx.rollback().await?;
        return token.authorized_ok(web::Json(result));
    }

    // Batched rather than one `UPDATE` per row inside the loop above: the row transition needs its
    // own audit event per row, but making it due now does not.
    credit_registrations::make_due_now_batch(
        &mut tx,
        &due_now_ids,
        EnrolmentCheckSource::AdminRequest,
    )
    .await?;
    let batch = serde_json::json!({
        "id": Uuid::new_v4(),
        "applied_count": result.applied_count,
        "cancelled_withdrawn_count": result.cancelled_withdrawn_credit_registration_ids.len(),
        "skipped_count": result.skipped.iter().map(|skip| skip.count).sum::<i64>(),
    });
    let audit_rows: Vec<RegistrationAuditRow> = applied_rows
        .iter()
        .filter(|(_, _, applied)| applied.outcome != AdminTransitionOutcome::NoChange)
        .map(|(id, before_state, applied)| RegistrationAuditRow {
            credit_registration_id: *id,
            before_state: Some(*before_state),
            after_state: Some(applied.state),
            details: serde_json::json!({
                "outcome": applied.outcome,
                "action": payload.action,
                "batch": batch,
                "include_uncertain": payload.include_uncertain,
            }),
        })
        .collect();
    models::credit_registration_admin_actions::record_per_registration(
        &mut tx,
        payload.action.audit_action(),
        user.id,
        GLOBAL_ADMIN_ROLE,
        reason,
        &audit_rows,
    )
    .await?;
    tx.commit().await?;

    token.authorized_ok(web::Json(result))
}

/**
POST `/api/v0/main-frontend/credit-registration-admin/registrations/requeue-retryable` - Makes every
`failed_retryable` row waiting out a backoff due now.

The button pressed once the study registry says an outage is over. Touches nothing but
`next_attempt_at`: the rows are already where the pipeline wants them, they are merely waiting.
*/
#[instrument(skip_all)]
#[utoipa::path(
    post,
    path = "/registrations/requeue-retryable",
    operation_id = "adminRequeueRetryableCreditRegistrations",
    tag = "credit-registration-admin",
    request_body = AdminRequeueRetryablePayload,
    responses(
        (status = 200, description = "How many were made due", body = AdminRequeueRetryableResult),
        (status = 422, description = "No reason given")
    )
)]
pub async fn admin_requeue_retryable_credit_registrations(
    user: AuthUser,
    pool: web::Data<PgPool>,
    payload: web::Json<AdminRequeueRetryablePayload>,
) -> ControllerResult<web::Json<AdminRequeueRetryableResult>> {
    let mut conn = pool.acquire().await?;
    let token = authorize_credit_registration_admin(&mut conn, user.id).await?;

    let reason = required_reason(&payload.reason)?;

    let mut tx = conn.begin().await?;
    let requeued_ids = credit_registrations::requeue_retryable_now(
        &mut tx,
        payload.course_id,
        payload.external_credit_target_id,
        payload.course_module_id,
        MAX_ROWS_PER_REQUEUE,
    )
    .await?;
    let requeued_count = requeued_ids.len() as i64;
    let batch = serde_json::json!({
        "id": Uuid::new_v4(),
        "applied_count": requeued_count,
        "course_id": payload.course_id,
        "external_credit_target_id": payload.external_credit_target_id,
        "course_module_id": payload.course_module_id,
    });
    let audit_rows: Vec<RegistrationAuditRow> = requeued_ids
        .iter()
        .map(|id| RegistrationAuditRow {
            credit_registration_id: *id,
            before_state: None,
            after_state: None,
            details: serde_json::json!({ "batch": batch }),
        })
        .collect();
    models::credit_registration_admin_actions::record_per_registration(
        &mut tx,
        CreditRegistrationAdminAction::RequeueBatch,
        user.id,
        GLOBAL_ADMIN_ROLE,
        Some(reason),
        &audit_rows,
    )
    .await?;
    tx.commit().await?;

    token.authorized_ok(web::Json(AdminRequeueRetryableResult {
        requeued_count,
        max_rows_per_call: MAX_ROWS_PER_REQUEUE,
    }))
}

/// What one hand action did to its row.
struct AppliedHandAction {
    outcome: AdminTransitionOutcome,
    /// Where the row ended up.
    state: CreditRegistrationState,
    needs_admin_attention: bool,
    /// The caller must still make the row due now.
    needs_due_now: bool,
}

/// The audit reason for `action`: required and trimmed where the action needs one, else whatever was
/// given, if anything. Refuses a wrong-course verdict that names no course.
fn action_reason<'a>(
    action: &AdminCreditRegistrationAction,
    reason: &'a str,
) -> Result<Option<&'a str>, ControllerError> {
    if let AdminCreditRegistrationAction::MarkWrongCourse { wrong_course, .. } = action
        && wrong_course.trim().is_empty()
    {
        return Err(controller_err!(
            BadRequest,
            "Name the course the student enrolled on.".to_string()
        ));
    }
    if action.requires_reason() {
        return required_reason(reason).map(Some);
    }
    Ok(non_empty_trimmed(reason))
}

/// Applies one hand action in the caller's transaction, queueing any email it sends there too.
///
/// The caller must already have checked [`AdminCreditRegistrationAction::refusal`], since callers
/// report refusals differently. Making the row due is also the caller's job, so bulk can batch it.
/// `reason` is `Some` for every action that requires one.
async fn apply_transition(
    tx: &mut PgConnection,
    row: &credit_registrations::CreditRegistration,
    action: &AdminCreditRegistrationAction,
    withdrawal: Option<&SubjectWithdrawal>,
    actor_user_id: Uuid,
    reason: Option<&str>,
    base_url: &str,
) -> Result<AppliedHandAction, ControllerError> {
    let id = row.id;
    let unchanged = |outcome| AppliedHandAction {
        outcome,
        state: row.state,
        needs_admin_attention: row.needs_admin_attention,
        needs_due_now: false,
    };
    Ok(match action {
        AdminCreditRegistrationAction::ClearNeedsAdminAttention => {
            if !row.needs_admin_attention {
                return Ok(unchanged(AdminTransitionOutcome::NoChange));
            }
            credit_registrations::set_needs_admin_attention(
                tx,
                id,
                credit_registrations::AdminAttention::Clear,
            )
            .await?;
            insert_admin_action_event(tx, id, actor_user_id, reason.unwrap_or_default()).await?;
            AppliedHandAction {
                needs_admin_attention: false,
                ..unchanged(AdminTransitionOutcome::Applied)
            }
        }
        AdminCreditRegistrationAction::CheckNow => {
            insert_admin_action_event(tx, id, actor_user_id, reason.unwrap_or_default()).await?;
            AppliedHandAction {
                needs_due_now: true,
                ..unchanged(AdminTransitionOutcome::Applied)
            }
        }
        AdminCreditRegistrationAction::StateMove {
            to_state: AdminCreditRegistrationStateMove::ReadyToSubmit,
        } => resubmit_by_hand(tx, row, withdrawal, actor_user_id, reason).await?,
        AdminCreditRegistrationAction::StateMove { to_state } => {
            move_by_hand(tx, row, to_state.to_state(), actor_user_id, reason).await?
        }
        AdminCreditRegistrationAction::CancelHandledAnotherWay => {
            credit_registration_verdicts::insert(
                tx,
                &NewCreditRegistrationVerdict {
                    credit_registration_id: id,
                    kind: CreditRegistrationVerdictKind::HandledAnotherWay,
                    recorded_by_user_id: actor_user_id,
                    message: None,
                    wrong_course: None,
                },
            )
            .await?;
            move_by_hand(
                tx,
                row,
                CreditRegistrationState::Cancelled,
                actor_user_id,
                reason,
            )
            .await?
        }
        AdminCreditRegistrationAction::MarkNotEnrolled {
            message,
            email_student,
        }
        | AdminCreditRegistrationAction::MarkWrongCourse {
            message,
            email_student,
            ..
        } => {
            let (kind, wrong_course) = match action {
                AdminCreditRegistrationAction::MarkWrongCourse { wrong_course, .. } => (
                    CreditRegistrationVerdictKind::WrongCourse,
                    Some(wrong_course.as_str()),
                ),
                _ => (CreditRegistrationVerdictKind::NotEnrolled, None),
            };
            record_enrolment_verdict(
                tx,
                id,
                kind,
                actor_user_id,
                message.as_deref(),
                wrong_course,
                email_student.then_some(base_url),
            )
            .await?;
            leave_likely_ignoring_if_needed(tx, row, actor_user_id, reason).await?
        }
        AdminCreditRegistrationAction::WithdrawEnrolmentVerdict => {
            let withdrawn =
                credit_registration_verdicts::withdraw_standing(tx, id, actor_user_id).await?;
            unchanged(if withdrawn.is_some() {
                AdminTransitionOutcome::Applied
            } else {
                AdminTransitionOutcome::NoChange
            })
        }
    })
}

/// After an enrollment verdict: the verdict tells the student to enroll, which the banner about the
/// linking email would contradict, so a `likely_ignoring_linking_emails` row goes back to `pending`.
async fn leave_likely_ignoring_if_needed(
    tx: &mut PgConnection,
    row: &credit_registrations::CreditRegistration,
    actor_user_id: Uuid,
    reason: Option<&str>,
) -> Result<AppliedHandAction, ControllerError> {
    let (state, needs_admin_attention) =
        if row.state == CreditRegistrationState::LikelyIgnoringLinkingEmails {
            let after = credit_registrations::transition(
                tx,
                row.id,
                &Transition {
                    event_kind: CreditRegistrationEventKind::AdminAction,
                    event_message: reason.map(str::to_string),
                    actor_user_id: Some(actor_user_id),
                    expected_from_state: Some(row.state),
                    ..Transition::by_hand(CreditRegistrationState::Pending)
                },
            )
            .await?;
            (after.state, after.needs_admin_attention)
        } else {
            (row.state, row.needs_admin_attention)
        };
    Ok(AppliedHandAction {
        outcome: AdminTransitionOutcome::Applied,
        state,
        needs_admin_attention,
        needs_due_now: false,
    })
}

/// The rows a hand `action` resubmits that it cancels instead, with their withdrawals: the
/// preconditions would cancel them anyway, and until then resolve-enrolments could claim them and
/// expire them with a misleading error.
///
/// A `submission_uncertain` row is resubmitted as asked, as the preconditions leave it alone too.
async fn withdrawals_cancelling_resubmit(
    tx: &mut PgConnection,
    action: &AdminCreditRegistrationAction,
    rows: &[credit_registrations::CreditRegistration],
) -> Result<HashMap<Uuid, SubjectWithdrawal>, ControllerError> {
    let AdminCreditRegistrationAction::StateMove {
        to_state: AdminCreditRegistrationStateMove::ReadyToSubmit,
    } = action
    else {
        return Ok(HashMap::new());
    };
    let ids: Vec<Uuid> = rows
        .iter()
        .filter(|row| row.state != CreditRegistrationState::SubmissionUncertain)
        .map(|row| row.id)
        .collect();
    Ok(subject_withdrawal::get_by_registration_ids(tx, &ids).await?)
}

/// A hand resubmit, or with `withdrawal` from [`withdrawals_cancelling_resubmit`] a cancel with the
/// withdrawal on the row's timeline. A cancelled row stays cancelled.
async fn resubmit_by_hand(
    tx: &mut PgConnection,
    row: &credit_registrations::CreditRegistration,
    withdrawal: Option<&SubjectWithdrawal>,
    actor_user_id: Uuid,
    reason: Option<&str>,
) -> Result<AppliedHandAction, ControllerError> {
    let Some(withdrawal) = withdrawal else {
        return move_by_hand(
            tx,
            row,
            CreditRegistrationState::ReadyToSubmit,
            actor_user_id,
            reason,
        )
        .await;
    };
    if row.state == CreditRegistrationState::Cancelled {
        if row.needs_admin_attention {
            credit_registrations::set_needs_admin_attention(
                tx,
                row.id,
                credit_registrations::AdminAttention::Clear,
            )
            .await?;
        }
        return Ok(AppliedHandAction {
            outcome: AdminTransitionOutcome::CancelledWithdrawn,
            state: row.state,
            needs_admin_attention: false,
            needs_due_now: false,
        });
    }
    let message = format!(
        "Cancelled instead of sent again, as it can never be sent: {}",
        withdrawal.message()
    );
    Ok(AppliedHandAction {
        outcome: AdminTransitionOutcome::CancelledWithdrawn,
        ..move_by_hand(
            tx,
            row,
            CreditRegistrationState::Cancelled,
            actor_user_id,
            Some(&message),
        )
        .await?
    })
}

/// A hand state move, with the reason on the row's timeline.
async fn move_by_hand(
    tx: &mut PgConnection,
    row: &credit_registrations::CreditRegistration,
    to_state: CreditRegistrationState,
    actor_user_id: Uuid,
    reason: Option<&str>,
) -> Result<AppliedHandAction, ControllerError> {
    let after = credit_registrations::transition(
        tx,
        row.id,
        &Transition {
            needs_admin_attention: Some(credit_registrations::AdminAttention::Clear),
            event_kind: CreditRegistrationEventKind::AdminAction,
            event_message: reason.map(str::to_string),
            actor_user_id: Some(actor_user_id),
            // Refuses if the pipeline or another admin moved the row since `row` was read. Bulk
            // reads its rows locked, so only the single-row path can trip this.
            expected_from_state: Some(row.state),
            ..Transition::by_hand(to_state)
        },
    )
    .await?;
    // Without a due-now the resubmit would sit out the backoff the last failure set.
    Ok(AppliedHandAction {
        outcome: AdminTransitionOutcome::Applied,
        state: after.state,
        needs_admin_attention: after.needs_admin_attention,
        needs_due_now: !after.state.is_terminal(),
    })
}

/// Records a not-enrolled or wrong-course verdict, and emails the student when `email_base_url` is
/// given.
async fn record_enrolment_verdict(
    tx: &mut PgConnection,
    credit_registration_id: Uuid,
    kind: CreditRegistrationVerdictKind,
    actor_user_id: Uuid,
    message: Option<&str>,
    wrong_course: Option<&str>,
    email_base_url: Option<&str>,
) -> Result<CreditRegistrationVerdict, ControllerError> {
    let verdict = credit_registration_verdicts::insert(
        tx,
        &NewCreditRegistrationVerdict {
            credit_registration_id,
            kind,
            recorded_by_user_id: actor_user_id,
            message,
            wrong_course,
        },
    )
    .await?;
    if let Some(base_url) = email_base_url {
        let delivery = hand_check_emails::queue_verdict_email(tx, &verdict, base_url).await?;
        credit_registration_verdicts::set_email_delivery_id(tx, verdict.id, delivery).await?;
    }
    Ok(verdict)
}

pub(super) async fn one_admin_row(
    conn: &mut PgConnection,
    id: Uuid,
) -> Result<Option<AdminCreditRegistration>, ControllerError> {
    let rows = credit_registrations::get_admin_facing(
        conn,
        &AdminCreditRegistrationFilters {
            id: Some(id),
            include_superseded: true,
            ..AdminCreditRegistrationFilters::default()
        },
        AdminCreditRegistrationSort::default(),
        MAX_RELATED_ROWS,
        0,
    )
    .await?;
    Ok(rows.into_iter().next())
}

/// The Needs attention queue as one request saw it, for marking rows of the ledger.
struct AttentionLookup {
    /// Queue order, which `ids` preserves.
    rows: Vec<AttentionLookupRow>,
    index_by_id: HashMap<Uuid, usize>,
    /// Empty unless loaded with reactions.
    reacted_ids: HashSet<Uuid>,
    /// The row asked for with `keep_id`, if the queue holds it.
    kept: Option<KeptAttentionRow>,
}

/// What [`to_attention_item`] needs for one row, kept from the lookup's own load.
struct KeptAttentionRow {
    row: AttentionRegistration,
    blocking: BlockingProblems,
    sisu_facts: SisuRowFacts,
}

struct AttentionLookupRow {
    id: Uuid,
    /// Match key of the row's course code.
    course_code_key: Option<String>,
    reasons: Vec<AttentionReason>,
    section: AttentionSection,
    standing: AttentionStanding,
    blocking_problem: Option<BlockingProblem>,
    sisu_cause: Option<SisuRowCause>,
    dismissed_reasons: Option<Vec<AttentionReason>>,
    dismissed_at: Option<DateTime<Utc>>,
    dismissed_by_user_id: Option<Uuid>,
    dismissed_by_first_name: Option<String>,
    dismissed_by_last_name: Option<String>,
    dismissal_reason: Option<String>,
}

impl AttentionLookup {
    /// `only_ids` narrows the lookup to those rows; `None` loads the whole queue.
    /// `with_reactions` also loads which rows someone has reacted to. `keep_id` keeps that row for
    /// [`Self::take_item`].
    async fn load(
        conn: &mut PgConnection,
        app_conf: &ApplicationConfiguration,
        only_ids: Option<&[Uuid]>,
        with_reactions: bool,
        keep_id: Option<Uuid>,
    ) -> Result<Self, ControllerError> {
        let rules = attention_rules(conn, app_conf).await?;
        let rows = credit_registrations::get_attention_items(conn, &rules, only_ids).await?;
        let kept_row = keep_id.and_then(|id| rows.iter().find(|row| row.id == id).cloned());
        let reacted_ids = if with_reactions {
            credit_registrations::get_reacted_ids(conn, &rows).await?
        } else {
            HashSet::new()
        };
        let sisu_facts = SisuRowFacts::load(conn, &rows).await?;
        let rows = rows
            .into_iter()
            .map(|row| {
                let section = row.section(&rules.blocking);
                AttentionLookupRow {
                    sisu_cause: sisu_facts.cause(&row),
                    id: row.id,
                    course_code_key: row.uh_course_code.as_deref().map(course_code_match_key),
                    standing: section.standing(),
                    blocking_problem: match &section {
                        AttentionSection::Problem(problem) => Some(problem.clone()),
                        _ => None,
                    },
                    section,
                    reasons: row.reasons,
                    dismissed_reasons: row.dismissed_reasons,
                    dismissed_at: row.dismissed_at,
                    dismissed_by_user_id: row.dismissed_by_user_id,
                    dismissed_by_first_name: row.dismissed_by_first_name,
                    dismissed_by_last_name: row.dismissed_by_last_name,
                    dismissal_reason: row.dismissal_reason,
                }
            })
            .collect::<Vec<_>>();
        let index_by_id = rows
            .iter()
            .enumerate()
            .map(|(index, row)| (row.id, index))
            .collect();
        Ok(Self {
            rows,
            index_by_id,
            reacted_ids,
            kept: kept_row.map(|row| KeptAttentionRow {
                row,
                blocking: rules.blocking,
                sisu_facts,
            }),
        })
    }

    /// The queue's view of the kept row, standing and all, or `None` if it is not a candidate. Its
    /// `hand_actions` are the single-row ones, which may resubmit a `submission_uncertain` row.
    fn take_item(
        &mut self,
        manual_linking_email_sends: Vec<AdminManualLinkingEmailSend>,
        notes: Vec<CreditRegistrationNote>,
        subject_withdrawal: Option<SubjectWithdrawal>,
    ) -> Option<CreditRegistrationAttentionItem> {
        let kept = self.kept.take()?;
        let hand_actions = kept
            .row
            .resubmission_facts()
            .hand_actions(ResubmissionStrictness::Any);
        let mut item = to_attention_item(
            kept.row,
            &kept.blocking,
            &kept.sisu_facts,
            manual_linking_email_sends,
            notes,
            subject_withdrawal,
        );
        item.hand_actions = hand_actions;
        Some(item)
    }

    fn ids(&self, keep: impl Fn(&AttentionLookupRow) -> bool) -> Vec<Uuid> {
        self.rows
            .iter()
            .filter(|row| keep(row))
            .map(|row| row.id)
            .collect()
    }

    fn get(&self, id: Uuid) -> Option<&AttentionLookupRow> {
        self.index_by_id.get(&id).map(|&index| &self.rows[index])
    }
}

impl AttentionLookupRow {
    /// Whether a confirmed Sisu setup problem accounts for the row, narrowed to `check` and to the
    /// code with match key `course_code_key` when given.
    fn is_held_up_by_sisu_problem(
        &self,
        check: Option<SisuCatalogCheck>,
        course_code_key: Option<&str>,
    ) -> bool {
        let from_group = self
            .blocking_problem
            .as_ref()
            .filter(|problem| problem.kind == BlockingProblemKind::SisuCourseSetup)
            .and_then(|problem| problem.sisu_setup_problem.as_ref())
            .map(|problem| problem.check_id);
        let from_cause: &[SisuCatalogCheck] = match &self.sisu_cause {
            Some(SisuRowCause::KnownProblem { check_ids }) => check_ids,
            _ => &[],
        };
        if from_group.is_none() && from_cause.is_empty() {
            return false;
        }
        let is_check_matched =
            check.is_none_or(|check| from_group == Some(check) || from_cause.contains(&check));
        let is_code_matched =
            course_code_key.is_none_or(|key| self.course_code_key.as_deref() == Some(key));
        is_check_matched && is_code_matched
    }
}

/// The Needs attention section the list is narrowed to, if any. A Sisu group takes both its
/// check and its course code.
fn attention_section_selector(
    query: &ListCreditRegistrationsQuery,
) -> Result<Option<AttentionSectionSelector<'_>>, ControllerError> {
    let course_code = query.attention_sisu_course_code.as_deref();
    let sisu_group = match (query.attention_sisu_check, course_code) {
        (Some(check), Some(course_code)) => {
            Some(AttentionSectionSelector::SisuProblem { check, course_code })
        }
        (None, None) => None,
        _ => {
            return Err(controller_err!(
                BadRequest,
                "attention_sisu_check and attention_sisu_course_code go together.".to_string()
            ));
        }
    };
    match (
        query.attention_phase.map(AttentionSectionSelector::Phase),
        sisu_group,
    ) {
        (Some(_), Some(_)) => Err(controller_err!(
            BadRequest,
            "A list is narrowed to one Needs attention section at most.".to_string()
        )),
        (phase, sisu_group) => Ok(phase.or(sisu_group)),
    }
}

/// `steps`, narrowed to `phases` when any are given; every step of `phases` when no step is.
fn steps_in_phases(steps: &[TimelineStep], phases: &[TimelinePhase]) -> Vec<TimelineStep> {
    if phases.is_empty() {
        return steps.to_vec();
    }
    let candidates: &[TimelineStep] = if steps.is_empty() {
        &TimelineStep::ALL
    } else {
        steps
    };
    candidates
        .iter()
        .copied()
        .filter(|step| phases.contains(&step.phase()))
        .collect()
}

/// The verdicts and old-account cases behind a page of ledger rows.
struct HandCheckMarks {
    standing_verdicts: HashMap<Uuid, CreditRegistrationVerdict>,
    handled_another_way: HashMap<Uuid, CreditRegistrationVerdict>,
    old_account_cases: HashMap<Uuid, OldAccountCase>,
}

impl HandCheckMarks {
    async fn load(
        conn: &mut PgConnection,
        rows: &[AdminCreditRegistration],
    ) -> Result<Self, ControllerError> {
        let ids: Vec<Uuid> = rows.iter().map(|row| row.id).collect();
        let standing_verdicts =
            credit_registration_verdicts::get_standing_by_registration_ids(conn, &ids)
                .await?
                .into_iter()
                .map(|verdict| (verdict.credit_registration_id, verdict))
                .collect();
        let canceled: Vec<Uuid> = rows
            .iter()
            .filter(|row| row.state == CreditRegistrationState::Cancelled)
            .map(|row| row.id)
            .collect();
        let mut handled_another_way = HashMap::new();
        if !canceled.is_empty() {
            for verdict in credit_registration_verdicts::get_by_registration_ids_and_kind(
                conn,
                &canceled,
                CreditRegistrationVerdictKind::HandledAnotherWay,
            )
            .await?
            {
                // Newest first, so the first one per row is the cancel in force.
                handled_another_way
                    .entry(verdict.credit_registration_id)
                    .or_insert(verdict);
            }
        }
        let user_ids: Vec<Uuid> = rows.iter().map(|row| row.user_id).collect();
        let old_account_cases =
            credit_registration_old_account_cases::get_standing_by_user_ids(conn, &user_ids)
                .await?
                .into_iter()
                .map(|case| (case.user_id, case))
                .collect();
        Ok(Self {
            standing_verdicts,
            handled_another_way,
            old_account_cases,
        })
    }
}

/// The code's schedule for a presser still waiting for a student number; `None` for anyone else.
async fn linking_schedule_for(
    conn: &mut PgConnection,
    id: Uuid,
    account_linking_since: Option<DateTime<Utc>>,
) -> Result<Option<AdminLinkingSchedule>, ControllerError> {
    let Some(presser) = credit_registrations::get_waiting_pressers(conn, None, Some(id))
        .await?
        .into_iter()
        .next()
    else {
        return Ok(None);
    };
    let Some(course_code) = presser.uh_course_code else {
        return Ok(None);
    };
    let Some(schedule) = credit_registration_roster_schedules::get_schedules(
        conn,
        None,
        ScheduleSelection::Code(&course_code),
        account_linking_since,
    )
    .await?
    .into_iter()
    .next() else {
        return Ok(None);
    };
    Ok(Some(AdminLinkingSchedule {
        next_fetch_at: schedule.next_fetch_at(Utc::now()),
        last_fetched_at: schedule.last_fetched_at,
        last_mailing_fetch_started_at: schedule.last_mailing_fetch_started_at,
        is_fetch_failing: schedule.consecutive_failures > 0,
        is_enrolment_list_empty: schedule.last_listed_person_count == Some(0),
        linking_emails_since_press: presser.linking_emails_on_code_since_press,
        last_linking_email_at: presser.last_linking_email_on_code_at,
        course_code,
    }))
}

fn to_admin_row(
    row: AdminCreditRegistration,
    attention: &AttentionLookup,
    marks: &HandCheckMarks,
) -> AdminCreditRegistrationRow {
    let position = row.position();
    let picked = attention.get(row.id);
    let standing = picked.map(|picked| picked.standing);
    let sisu_rejection_reasons = row.sisu_rejection_reasons();
    AdminCreditRegistrationRow {
        timeline_step: position.step,
        phase: position.step.phase(),
        waits_on: WaitsOn::of(
            position.step,
            position.engagement,
            standing == Some(AttentionStanding::NeedsAttention),
            credit_registrations::needs_course_setup(row.error_code),
        ),
        engagement: position.engagement,
        phase_started_at: row.phase_started_at(),
        state_changed_at: row.state_changed_at,
        attention_reasons: picked
            .map(|picked| picked.reasons.clone())
            .unwrap_or_default(),
        attention_standing: standing,
        blocking_problem: picked.and_then(|picked| picked.blocking_problem.clone()),
        sisu_cause: picked.and_then(|picked| picked.sisu_cause.clone()),
        enrolment_verdict: marks.standing_verdicts.get(&row.id).cloned(),
        handled_another_way: marks.handled_another_way.get(&row.id).cloned(),
        old_account_case: marks.old_account_cases.get(&row.user_id).cloned(),
        pressed_at: row.pressed_at,
        enrolment_route: row.enrolment_route,
        last_visited_at: row.last_visited_at,
        superseded: row.superseded_by_id.is_some(),
        is_waiting_for_enrolment: row.is_waiting_for_enrolment(),
        pending_reason: row.pending_reason(),
        hand_actions: row
            .resubmission_facts()
            .hand_actions(ResubmissionStrictness::Any),
        id: row.id,
        created_at: row.created_at,
        user_id: row.user_id,
        first_name: row.first_name,
        last_name: row.last_name,
        email: row.email,
        course_id: row.course_id,
        course_name: row.course_name,
        course_module_id: row.course_module_id,
        course_module_name: row.course_module_name,
        course_instance_id: row.course_instance_id,
        course_module_completion_id: row.course_module_completion_id,
        external_credit_target_id: row.external_credit_target_id,
        external_completion_id: row.external_completion_id,
        course_or_target_id: row.course_or_target_id,
        completion_date: row.completion_date,
        state: row.state,
        state_entered_at: row.state_entered_at,
        sisu_rejection_reasons,
        error_code: row.error_code,
        needs_admin_attention: row.needs_admin_attention,
        next_attempt_at: row.next_attempt_at,
        last_attempt_at: row.last_attempt_at,
        submitted_at: row.submitted_at,
        registered_at: row.registered_at,
        terminal_at: row.terminal_at,
        partially_registered_at: row.partially_registered_at,
        resubmit_not_before: row.resubmit_not_before,
        not_registered_reimport_count: row.not_registered_reimport_count,
        no_usable_enrolment_since: row.no_usable_enrolment_since,
        enrolment_checked_at: row.enrolment_checked_at,
        enrolment_check_due_at: row.enrolment_check_due_at,
        enrolment_checks_stopped_at: row.enrolment_checks_stopped_at,
        student_number: expose_option(&row.student_number).map(str::to_owned),
        sisu_person_id: expose_option(&row.sisu_person_id).map(str::to_owned),
        uh_course_code: row.uh_course_code,
        current_uh_course_code: row.current_uh_course_code,
        selected_enrolment_id: row.selected_enrolment_id,
        selected_enrolment_realisation_id: row.selected_enrolment_realisation_id,
        selected_enrolment_kind: row.selected_enrolment_kind,
        grade_scale_id: row.grade_scale_id,
        grade_id: row.grade_id,
        credits: row.credits,
        submitted_attainment_id: row.submitted_attainment_id,
        sisu_attainment_id: row.sisu_attainment_id,
        is_partial_attainment: row.is_partial_attainment,
        submit_retry_count: row.submit_retry_count,
        verify_attempt_count: row.verify_attempt_count,
        attempt_number: row.attempt_number,
        superseded_by_id: row.superseded_by_id,
        verified_student_number: expose_option(&row.verified_student_number).map(str::to_owned),
        verified_student_number_at: row.verified_student_number_at,
        verified_student_number_via: row.verified_student_number_via,
    }
}

fn to_admin_api_call(call: models::suotar_api_calls::SuotarApiCall) -> AdminSuotarApiCall {
    AdminSuotarApiCall {
        id: call.id,
        endpoint: call.endpoint,
        started_at: call.started_at,
        duration_ms: call.duration_ms,
        http_status: call.http_status,
        succeeded: call.succeeded,
        request_level_error_code: call.request_level_error_code,
        worker_name: call.worker_name,
    }
}

pub fn _add_routes(cfg: &mut ServiceConfig) {
    cfg.route(
        "/registrations",
        web::get().to(list_credit_registrations_for_admin),
    )
    .route(
        "/registrations/matching-ids",
        web::get().to(list_credit_registration_ids_for_admin),
    )
    .route(
        "/registrations/by-ids",
        web::post().to(get_credit_registrations_for_admin_by_ids),
    )
    .route(
        "/registrations/{credit_registration_id}",
        web::get().to(get_credit_registration_for_admin),
    )
    .route(
        "/registrations/bulk-transition",
        web::post().to(admin_bulk_transition_credit_registrations),
    )
    .route(
        "/registrations/requeue-retryable",
        web::post().to(admin_requeue_retryable_credit_registrations),
    )
    .route(
        "/registrations/{credit_registration_id}/transition",
        web::post().to(admin_transition_credit_registration),
    );
}
