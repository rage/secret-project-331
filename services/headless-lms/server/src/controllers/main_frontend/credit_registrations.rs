/*!
Handlers for HTTP requests to `/api/v0/main-frontend/credit-registrations`.

Every handler filters by `user.id` in SQL and re-checks ownership before it writes. The stage a
student is shown is [`StudentFacingCreditRegistrationStatus`], computed in the models crate and never
re-derived here.
*/

use std::collections::{HashMap, HashSet};

use headless_lms_models::{
    completion_registration_credit_justifications,
    course_module_completions::CourseModuleCompletion,
    credit_registration_account_linking_emails::{
        self, CreditRegistrationAccountLinkingEmail, LinkingMailLinkState, LinkingMailSource,
    },
    credit_registration_enrolment_routes::{
        self, CreditRegistrationEnrolmentRoute, CreditRegistrationIdentification,
        CreditRegistrationNeed, EnrolmentAnswers, EnrolmentRouteAnswer,
    },
    credit_registration_events::{self, CreditRegistrationEventKind},
    credit_registration_notices::{self, CreditRegistrationNoticeTranslation},
    credit_registration_old_account_cases,
    credit_registration_verdicts::{self, CreditRegistrationVerdictKind, StandingVerdictNotice},
    credit_registrations::{
        CreditRegistrationErrorCode, CreditRegistrationState, StudentCreditRegistration,
        StudentRegistrationFilter, SubjectId,
    },
    email_deliveries::{EmailSendStatus, EmailSendStatusReport},
    library::credit_registration::StudentFacingCreditRegistrationStatus,
    library::credit_registration::likely_ignoring::{self, LikelyIgnoringBanner},
    library::credit_registration::student_notifications,
    library::credit_registration::student_progress::{
        self, ProgressFacts, StudentRegistrationProgress,
    },
    moocfi_outbound_handoffs::MoocfiHandoffDestination,
    student_number_verification_tokens::{self, StudentNumberVerificationToken},
    user_details::UserDetail,
    verified_student_numbers::{
        self, LinkConflict, NewVerifiedStudentNumber, StudentNumberVerificationMethod,
        VerifiedStudentNumber,
    },
};
use headless_lms_models::{
    credit_registration_enrolment_check_signals,
    library::credit_registration::enrolment_check_schedule::EnrolmentCheckSource,
    library::credit_registration::enrolment_checks,
};
use headless_lms_utils::secret_string::expose_option;
use models::library::credit_registration::account_linking::MAX_LINKING_MAILS_PER_PERSON_AND_COURSE;
use models::library::credit_registration::sisu_name::{self, NameReplacement};
use models::library::credit_registration::student_number_change;
use secrecy::ExposeSecret;
use sha2::{Digest, Sha256};
use utoipa::{OpenApi, ToSchema};

use crate::controllers::main_frontend::moocfi_credit_registrations::{
    my_moocfi_completion_rows, my_registering_moocfi_rows,
};
use crate::domain::credit_registration::enrolment_recheck::{
    RecheckTarget, can_student_request_enrolment_recheck, start_student_enrolment_recheck,
};
use crate::domain::credit_registration::mail_status::{NotificationEmailStatus, mask_email};
use crate::domain::rate_limit_middleware_builder::{RateLimit, RateLimitConfig, RateLimitKey};
use crate::prelude::*;
use headless_lms_base::config::ApplicationConfiguration;
use headless_lms_utils::services::tmc::TmcClient;

#[derive(OpenApi)]
#[openapi(paths(
    get_my_credit_registrations,
    get_my_likely_ignoring_linking_emails,
    get_my_credit_registration_for_course_module,
    get_my_moocfi_completion_registration,
    get_my_credit_registration_enrolment_banners,
    request_credit_registration_enrolment_recheck,
    dismiss_credit_registration_enrolment_banner,
    get_my_verified_student_number,
    get_credit_registration_settings,
    get_my_enrolment_route,
    set_my_enrolment_route,
    confirm_my_enrolment,
    withdraw_my_enrolment_confirmation,
    choose_my_certificate,
    withdraw_my_certificate_choice,
    record_my_enrolment_page_visit,
    set_my_moocfi_completion_enrolment_route,
    confirm_my_moocfi_completion_enrolment,
    withdraw_my_moocfi_completion_enrolment_confirmation,
    choose_my_moocfi_completion_certificate,
    withdraw_my_moocfi_completion_certificate_choice,
    record_my_moocfi_completion_enrolment_page_visit,
    set_my_credit_justification,
    set_my_moocfi_completion_credit_justification,
    create_my_moocfi_handoff,
    unlink_my_student_number,
    preview_student_number_verification_token,
    claim_student_number_verification_token
))]
pub(crate) struct MainFrontendCreditRegistrationsApiDoc;

/// What we can honestly say about the linking mail: our send status, never a delivery.
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct LinkingEmailStatus {
    pub email_send_status: EmailSendStatus,
    pub sent_at: Option<DateTime<Utc>>,
    pub emailed_to_masked: String,
    pub link_state: LinkingEmailLinkState,
}

/// Whether the link in a linking mail can still be opened, and if not, whether a new mail can
/// replace it.
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone, Copy, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum LinkingEmailLinkState {
    Usable,
    /// The caps still allow another mail for this course.
    ExpiredCanResend,
    ExpiredNoResend,
    Used,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct MyCreditRegistration {
    pub id: Uuid,
    /// `None` on a mooc.fi registration, as are the slug and the module.
    pub course_id: Option<Uuid>,
    /// The course's name, or "mooc.fi: " and the mooc.fi course's.
    pub course_name: String,
    pub course_slug: Option<String>,
    pub course_module_id: Option<Uuid>,
    pub course_module_name: Option<String>,
    /// Set on a mooc.fi registration only, as is `moocfi_course_id`.
    pub external_completion_id: Option<Uuid>,
    /// The mooc.fi course whose registration page shows this registration.
    pub moocfi_course_id: Option<Uuid>,
    pub uh_course_code: Option<String>,
    pub ects_credits: Option<f32>,
    pub completion_date: DateTime<Utc>,
    pub student_facing_status: StudentFacingCreditRegistrationStatus,
    /// The registry declined this attempt because it already holds an equal or better grade. Still a
    /// `registered` stage — the credit exists — but the student raised a grade and nothing changed,
    /// so it earns a line of its own. Unlike the ledger state, this one is safe to expose: it says
    /// something about the student's own transcript and nothing about how we treat them.
    pub registry_already_held_equal_or_better: bool,
    /// Whether the pipeline is still expected to move this row: drives the status page's polling.
    pub status_is_moving: bool,
    pub error_code: Option<CreditRegistrationErrorCode>,
    pub next_attempt_at: DateTime<Utc>,
    pub registered_at: Option<DateTime<Utc>>,
    pub sisu_attainment_id: Option<String>,
    /// Registered on an attainment other than a course unit attainment, because the course's Sisu
    /// setup ends there.
    pub is_partial_attainment: bool,
    /// The student number we submitted this registration under, so a `registered` row can be
    /// checked against the student's own card; `None` before the row was ready to send.
    pub student_number: Option<String>,
    pub grade_id: Option<String>,
    /// Names the scale `grade_id` is on, without which "1" reads as a one out of five when it means
    /// a pass.
    pub grade_scale_id: Option<String>,
    pub credits: Option<f32>,
    pub attempt_number: i32,
    pub superseded: bool,
    pub can_request_enrolment_recheck: bool,
    /// Whether a usable enrolment has been settled on, which is what ticks the step rather than the
    /// name below it: a realisation with no teacher label yet leaves that name empty.
    pub enrolment_found: bool,
    /// When we last looked for an enrolment, so the page can say how fresh its answer is.
    pub enrolment_checked_at: Option<DateTime<Utc>>,
    pub enrolment_realisation_name: Option<String>,
    /// When the attainment went to the study registry. Ticks the sending step; `registered_at` is
    /// when the registry confirmed it.
    pub submitted_at: Option<DateTime<Utc>>,
    /// A `waiting_for_sisu` row Sisu has received but not finished processing into credits.
    pub is_processing_in_sisu: bool,
    /// The module's open university enrolment page, in every status: an open university student
    /// needs it before they have a student number to be looked up by.
    pub enrolment_link: Option<String>,
    /// The step list for a registration on its way to Sisu; `None` until a usable enrolment is
    /// found, and for a row that is not on its way.
    pub progress: Option<StudentRegistrationProgress>,
    /// Only on a row waiting for a student number whose account was linked at some point: the mail is
    /// addressed to a Sisu person, and a never-linked account names none.
    pub linking_email: Option<LinkingEmailStatus>,
    /// The terminal-state mail this row's status has, if one has been queued.
    pub notification_email: Option<NotificationEmailStatus>,
    /// Our team checked Sisu by hand after the student's "I have enrolled" and found no
    /// enrollment, or one on the wrong course. Gone once the student presses again or the
    /// enrollment is found.
    pub enrolment_verdict: Option<MyEnrolmentVerdict>,
    /// Canceled because the credits for the course are handled another way.
    pub is_handled_another_way: bool,
    /// The student's number may be linked to another account of theirs, and they were emailed the
    /// steps to free it.
    pub is_student_number_on_other_account: bool,
}

/// What our team found when checking the student's Sisu enrollment by hand.
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct MyEnrolmentVerdict {
    pub kind: CreditRegistrationVerdictKind,
    pub checked_at: DateTime<Utc>,
    /// Shown under "Message from our team" exactly as written.
    pub message: Option<String>,
    /// On `wrong_course`: the course the student enrolled on, as our team wrote it.
    pub wrong_course: Option<String>,
}

impl From<StandingVerdictNotice> for MyEnrolmentVerdict {
    fn from(verdict: StandingVerdictNotice) -> Self {
        Self {
            kind: verdict.kind,
            checked_at: verdict.created_at,
            message: verdict.message,
            wrong_course: verdict.wrong_course,
        }
    }
}

/// The live registration for one course module or mooc.fi completion, with the attempts a newer one
/// replaced.
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct MyCreditRegistrationForSubject {
    pub registration: MyCreditRegistration,
    /// The other rows, newest completion first. Shown because the study registry may hold an
    /// earlier attempt's attainment as well as the current one's.
    pub earlier_attempts: Vec<MyCreditRegistration>,
    /// Notices staff have put up for `registration`'s status.
    pub notices: Vec<MyCreditRegistrationNotice>,
}

/// A notice from staff, in every language it has; the page shows the one in the student's language,
/// else English, else any.
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct MyCreditRegistrationNotice {
    pub id: Uuid,
    pub translations: Vec<CreditRegistrationNoticeTranslation>,
}

/// The caller's registration of one mooc.fi completion under every course code it registers
/// under, which the registration page reads as one.
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct MyMoocfiCompletionRegistration {
    pub moocfi_completion_id: Uuid,
    /// The registration the student's own steps are about: one the study registry has listed the
    /// student for, else the one of the code `enrolment_route` is from. `None` before the pipeline
    /// has created it.
    pub registration: Option<MyCreditRegistration>,
    /// The answers the steps show: the first code's whose answers can still change, else the first
    /// code's.
    pub enrolment_route: MyEnrolmentRoute,
    /// One per code the completion registers under, lowest minimum tier first.
    pub codes: Vec<MyMoocfiCodeRegistration>,
    /// The replaced attempts under every code.
    pub earlier_attempts: Vec<MyCreditRegistration>,
    /// Notices staff have put up for the status of any code's registration, each once.
    pub notices: Vec<MyCreditRegistrationNotice>,
}

/// One course code of the caller's mooc.fi completion.
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct MyMoocfiCodeRegistration {
    pub external_completion_id: Uuid,
    /// `None` before the pipeline has created it.
    pub registration: Option<MyCreditRegistration>,
    /// The code's own copy of the answers; a write goes to every code whose answers can still
    /// change.
    pub enrolment_route: MyEnrolmentRoute,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct RequestCreditRegistrationEnrolmentRecheckResult {
    /// False when we looked so recently that asking again would tell the student nothing new.
    pub recheck_started: bool,
}

/// The account's linked student number, unmasked: it is the holder's own. Deliberately carries no
/// Sisu-held names.
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct MyVerifiedStudentNumber {
    pub student_number: String,
    pub verified_at: DateTime<Utc>,
    pub verified_via: StudentNumberVerificationMethod,
    /// The Sisu-held address the proof rests on, masked; `None` when support linked it by hand.
    pub verified_via_email_masked: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct UnlinkMyStudentNumberResult {
    /// Registrations that went back to waiting for a student number.
    pub affected_registration_count: i64,
}

/// What a mailed link would do, without doing it. Read-only on purpose: a mail scanner must not be
/// able to spend the token.
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct StudentNumberVerificationTokenPreview {
    pub student_number: String,
    /// The name Sisu holds for the student number. Sisu does not verify the address the link was
    /// mailed to, so the name is what tells someone they are about to link someone else's number.
    /// `None` unless `claimable`.
    pub sisu_full_name: Option<String>,
    pub course_name: Option<String>,
    pub emailed_to_masked: String,
    pub expires_at: DateTime<Utc>,
    pub expired: bool,
    pub already_used: bool,
    /// So the page can say "you already used this link" rather than accusing someone else.
    pub already_used_by_this_account: bool,
    /// A support case, not something the student can resolve: moving a number between accounts on
    /// mailbox access alone would let anyone detach another account's link.
    pub conflicts_with_other_account: bool,
    /// What this account is linked to now. Claiming replaces it.
    pub current_student_number: Option<String>,
    /// Shown in the confirmation: being signed in to the wrong account is the common mistake.
    pub target_account_email: String,
    /// The signed-in account's name, `None` when it has none.
    pub target_account_name: Option<String>,
    /// The name the account must take on claiming; `None` when it already uses Sisu's or the link is
    /// not `claimable`.
    pub name_change: Option<NameReplacement>,
    pub claimable: bool,
}

/// Asks what a mailed link would link.
#[derive(Debug, Deserialize, ToSchema)]
pub struct PreviewStudentNumberVerificationTokenRequest {
    /// The mailed verification token. In the body, because request logs contain the path.
    #[schema(value_type = String)]
    pub token: DbSecret,
}

/// The token and the answer to the confirmation page's name question.
#[derive(Debug, Deserialize, ToSchema)]
pub struct ClaimStudentNumberVerificationTokenRequest {
    /// The mailed verification token. In the body, because request logs contain the path.
    #[schema(value_type = String)]
    pub token: DbSecret,
    /// One of the preview's `name_change.first_name_options`; required when it has a `name_change`.
    pub first_name: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone, Copy, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ClaimStudentNumberVerificationTokenOutcome {
    Linked,
    /// The token named the number this account already holds. Consumed, and nothing changed.
    AlreadyLinkedToThisAccount,
    Expired,
    AlreadyUsed,
    /// Refused without consuming the token, so support can still act on it.
    StudentNumberAlreadyLinkedToAnotherAccount,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct ClaimStudentNumberVerificationTokenResult {
    pub outcome: ClaimStudentNumberVerificationTokenOutcome,
    pub student_number: Option<String>,
    pub linked_course_name: Option<String>,
    /// Completions that stopped waiting for a student number because of this claim.
    pub newly_unblocked_registration_count: i64,
}

/**
GET `/api/v0/main-frontend/credit-registrations/my` - Every credit registration of the signed-in
account, newest completion first.
*/
#[instrument(skip_all)]
#[utoipa::path(
    get,
    path = "/my",
    operation_id = "getMyCreditRegistrations",
    tag = "credit-registrations",
    responses(
        (status = 200, description = "The caller's credit registrations", body = Vec<MyCreditRegistration>)
    )
)]
pub async fn get_my_credit_registrations(
    user: AuthUser,
    pool: web::Data<PgPool>,
) -> ControllerResult<web::Json<Vec<MyCreditRegistration>>> {
    let mut conn = pool.acquire().await?;
    let token = skip_authorize();

    let res =
        build_my_credit_registrations(&mut conn, user.id, StudentRegistrationFilter::default())
            .await?;

    token.authorized_ok(web::Json(res))
}

/**
GET `/api/v0/main-frontend/credit-registrations/my/likely-ignoring-linking-emails` - The banner that
asks the signed-in student to look for a fresh account linking link, while one waits to be used;
null for nearly everyone.
*/
#[instrument(skip_all)]
#[utoipa::path(
    get,
    path = "/my/likely-ignoring-linking-emails",
    operation_id = "getMyLikelyIgnoringLinkingEmails",
    tag = "credit-registrations",
    responses(
        (status = 200, description = "The banner, or null when none is shown", body = Option<LikelyIgnoringBanner>)
    )
)]
pub async fn get_my_likely_ignoring_linking_emails(
    user: AuthUser,
    pool: web::Data<PgPool>,
) -> ControllerResult<web::Json<Option<LikelyIgnoringBanner>>> {
    let mut conn = pool.acquire().await?;
    let token = skip_authorize();
    let res = likely_ignoring::get_likely_ignoring_banner(&mut conn, user.id).await?;
    token.authorized_ok(web::Json(res))
}

/**
GET `/api/v0/main-frontend/credit-registrations/my/by-course-module/{course_module_id}` - The
signed-in account's registration for one course module, or null when the pipeline has not created one
yet.
*/
#[instrument(skip_all, fields(course_module_id = ?course_module_id))]
#[utoipa::path(
    get,
    path = "/my/by-course-module/{course_module_id}",
    operation_id = "getMyCreditRegistrationForCourseModule",
    tag = "credit-registrations",
    params(("course_module_id" = Uuid, Path, description = "Course module id")),
    responses(
        (status = 200, description = "The caller's registration for the module", body = Option<MyCreditRegistrationForSubject>)
    )
)]
pub async fn get_my_credit_registration_for_course_module(
    user: AuthUser,
    pool: web::Data<PgPool>,
    course_module_id: web::Path<Uuid>,
) -> ControllerResult<web::Json<Option<MyCreditRegistrationForSubject>>> {
    let mut conn = pool.acquire().await?;
    let token = skip_authorize();

    let found = build_my_credit_registration_for_subject(
        &mut conn,
        user.id,
        SubjectRef::CourseModule(*course_module_id),
    )
    .await?;
    let res = match found {
        Some(found) => {
            let notices = notices_for(&mut conn, [&found.registration]).await?;
            Some(MyCreditRegistrationForSubject {
                registration: found.registration,
                earlier_attempts: found.earlier_attempts,
                notices,
            })
        }
        None => None,
    };

    token.authorized_ok(web::Json(res))
}

/// One subject's live registration and the attempts it replaced.
struct SubjectRegistrations {
    registration: MyCreditRegistration,
    earlier_attempts: Vec<MyCreditRegistration>,
}

async fn build_my_credit_registration_for_subject(
    conn: &mut PgConnection,
    user_id: Uuid,
    subject: SubjectRef,
) -> Result<Option<SubjectRegistrations>, ControllerError> {
    let mut all =
        build_my_credit_registrations(conn, user_id, subject.registration_filter()).await?;
    let live_position = all.iter().position(|row| !row.superseded);
    Ok(live_position.map(|position| {
        let registration = all.remove(position);
        SubjectRegistrations {
            registration,
            earlier_attempts: all,
        }
    }))
}

/// The active notices for the status of any of `registrations`, each once.
async fn notices_for(
    conn: &mut PgConnection,
    registrations: impl IntoIterator<Item = &MyCreditRegistration>,
) -> Result<Vec<MyCreditRegistrationNotice>, ControllerError> {
    let registrations: Vec<&MyCreditRegistration> = registrations.into_iter().collect();
    if registrations.is_empty() {
        return Ok(Vec::new());
    }
    let notices = credit_registration_notices::get_active(conn)
        .await?
        .into_iter()
        .filter(|notice| {
            registrations.iter().any(|registration| {
                notice.applies_to(
                    registration.student_facing_status,
                    registration.course_id,
                    registration.course_module_id,
                )
            })
        })
        .map(|notice| MyCreditRegistrationNotice {
            id: notice.id,
            translations: notice.translations,
        })
        .collect();
    Ok(notices)
}

/**
GET `/api/v0/main-frontend/credit-registrations/my/enrolment-banners/by-course/{course_id}` - The
caller's registrations on one course that owe them the in-course re-enrol banner.

Scoped to the course rather than filtered from `/my` on the client, because every course-material page
view calls this. Empty is the normal answer.
*/
#[instrument(skip_all, fields(course_id = ?course_id))]
#[utoipa::path(
    get,
    path = "/my/enrolment-banners/by-course/{course_id}",
    operation_id = "getMyCreditRegistrationEnrolmentBanners",
    tag = "credit-registrations",
    params(("course_id" = Uuid, Path, description = "Course id")),
    responses(
        (status = 200, description = "The caller's undismissed enrolment banners on the course", body = Vec<MyCreditRegistration>)
    )
)]
pub async fn get_my_credit_registration_enrolment_banners(
    user: AuthUser,
    pool: web::Data<PgPool>,
    course_id: web::Path<Uuid>,
) -> ControllerResult<web::Json<Vec<MyCreditRegistration>>> {
    let mut conn = pool.acquire().await?;
    let token = skip_authorize();

    let mut res = build_my_credit_registrations(
        &mut conn,
        user.id,
        StudentRegistrationFilter {
            course_id: Some(*course_id),
            enrolment_banner_due: true,
            ..StudentRegistrationFilter::default()
        },
    )
    .await?;
    // Left out while a check the student asked for is out: its answer decides whether they must act.
    res.retain(|registration| {
        registration.student_facing_status == StudentFacingCreditRegistrationStatus::NeedsEnrolment
    });

    token.authorized_ok(web::Json(res))
}

/**
POST `/api/v0/main-frontend/credit-registrations/my/{id}/dismiss-enrolment-banner` - Puts away the
in-course re-enrol banner for one registration.

Idempotent. Not a permanent opt-out: a later entry into the same state clears the dismissal.
*/
#[instrument(skip_all, fields(id = ?id))]
#[utoipa::path(
    post,
    path = "/my/{id}/dismiss-enrolment-banner",
    operation_id = "dismissCreditRegistrationEnrolmentBanner",
    tag = "credit-registrations",
    params(("id" = Uuid, Path, description = "Credit registration id")),
    responses(
        (status = 200, description = "The banner is dismissed"),
        (status = 403, description = "Not the caller's registration")
    )
)]
pub async fn dismiss_credit_registration_enrolment_banner(
    user: AuthUser,
    pool: web::Data<PgPool>,
    id: web::Path<Uuid>,
) -> ControllerResult<web::Json<()>> {
    let mut conn = pool.acquire().await?;
    let token = skip_authorize();

    let registration = models::credit_registrations::get_by_id(&mut conn, *id).await?;
    if registration.user_id != user.id {
        return Err(controller_err!(
            Forbidden,
            "Not your registration.".to_string()
        ));
    }
    models::credit_registrations::dismiss_enrolment_banner(&mut conn, registration.id, user.id)
        .await?;

    token.authorized_ok(web::Json(()))
}

/**
POST `/api/v0/main-frontend/credit-registrations/my/{id}/recheck-enrolment` - Asks the pipeline to
look for an enrolment again, for a row parked because the study registry had none.
*/
#[instrument(skip_all, fields(id = ?id))]
#[utoipa::path(
    post,
    path = "/my/{id}/recheck-enrolment",
    operation_id = "requestCreditRegistrationEnrolmentRecheck",
    tag = "credit-registrations",
    params(("id" = Uuid, Path, description = "Credit registration id")),
    responses(
        (status = 200, description = "Whether a recheck was started", body = RequestCreditRegistrationEnrolmentRecheckResult),
        (status = 403, description = "Not the caller's registration"),
        (status = 400, description = "The registration is not waiting for an enrolment")
    )
)]
pub async fn request_credit_registration_enrolment_recheck(
    user: AuthUser,
    pool: web::Data<PgPool>,
    id: web::Path<Uuid>,
) -> ControllerResult<web::Json<RequestCreditRegistrationEnrolmentRecheckResult>> {
    let mut conn = pool.acquire().await?;
    let token = skip_authorize();

    let registration = models::credit_registrations::get_by_id(&mut conn, *id).await?;
    if registration.user_id != user.id {
        return Err(controller_err!(
            Forbidden,
            "Not your registration.".to_string()
        ));
    }
    if registration.state != CreditRegistrationState::NoUsableEnrolment {
        return Err(controller_err!(
            BadRequest,
            "This registration is not waiting for an enrolment.".to_string()
        ));
    }

    let outcome = start_student_enrolment_recheck(
        &mut conn,
        user.id,
        RecheckTarget {
            registration_id: registration.id,
            subject: SubjectId::of(&registration),
        },
        registration.created_at,
        "The student asked us to check for an enrolment again.",
    )
    .await?;

    token.authorized_ok(web::Json(RequestCreditRegistrationEnrolmentRecheckResult {
        recheck_started: outcome.started_check(),
    }))
}

/// Deployment-wide switches the credit registration views adapt to.
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct CreditRegistrationSettings {
    /// Whether linking mails are sent and can be resent. When off, students get a number only from
    /// the study registry or an admin.
    pub account_linking_enabled: bool,
}

/**
GET `/api/v0/main-frontend/credit-registrations/settings` - Deployment-wide credit registration
switches.
*/
#[instrument(skip_all)]
#[utoipa::path(
    get,
    path = "/settings",
    operation_id = "getCreditRegistrationSettings",
    tag = "credit-registrations",
    responses(
        (status = 200, description = "The switches", body = CreditRegistrationSettings)
    )
)]
pub async fn get_credit_registration_settings(
    _user: AuthUser,
    app_conf: web::Data<ApplicationConfiguration>,
) -> ControllerResult<web::Json<CreditRegistrationSettings>> {
    let token = skip_authorize();
    token.authorized_ok(web::Json(CreditRegistrationSettings {
        account_linking_enabled: app_conf.suotar_configuration.is_account_linking_enabled(),
    }))
}

/**
GET `/api/v0/main-frontend/credit-registrations/my/student-number` - The student number linked to the
signed-in account, or null.
*/
#[instrument(skip_all)]
#[utoipa::path(
    get,
    path = "/my/student-number",
    operation_id = "getMyVerifiedStudentNumber",
    tag = "credit-registrations",
    responses(
        (status = 200, description = "The caller's linked student number", body = Option<MyVerifiedStudentNumber>)
    )
)]
pub async fn get_my_verified_student_number(
    user: AuthUser,
    pool: web::Data<PgPool>,
) -> ControllerResult<web::Json<Option<MyVerifiedStudentNumber>>> {
    let mut conn = pool.acquire().await?;
    let token = skip_authorize();

    let res = verified_student_numbers::get_by_user_id(&mut conn, user.id)
        .await?
        .map(to_my_verified_student_number);

    token.authorized_ok(web::Json(res))
}

/**
DELETE `/api/v0/main-frontend/credit-registrations/my/student-number` - Unlinks the student number
from the signed-in account.

Registrations that have not been sent go back to waiting; credits already in Sisu are untouched.
*/
#[instrument(skip_all)]
#[utoipa::path(
    delete,
    path = "/my/student-number",
    operation_id = "unlinkMyStudentNumber",
    tag = "credit-registrations",
    responses(
        (status = 200, description = "How many registrations went back to waiting", body = UnlinkMyStudentNumberResult)
    )
)]
pub async fn unlink_my_student_number(
    user: AuthUser,
    pool: web::Data<PgPool>,
) -> ControllerResult<web::Json<UnlinkMyStudentNumberResult>> {
    let mut conn = pool.acquire().await?;
    let token = skip_authorize();

    let Some(linked) = verified_student_numbers::get_by_user_id(&mut conn, user.id).await? else {
        return token.authorized_ok(web::Json(UnlinkMyStudentNumberResult {
            affected_registration_count: 0,
        }));
    };

    let mut tx = conn.begin().await?;
    let affected_registration_count = student_number_change::unlink_verified_student_number(
        &mut tx,
        linked.id,
        user.id,
        Some(user.id),
        CreditRegistrationEventKind::StudentAction,
        "The student unlinked their student number.",
    )
    .await?;
    tx.commit().await?;

    token.authorized_ok(web::Json(UnlinkMyStudentNumberResult {
        affected_registration_count,
    }))
}

/**
POST `/api/v0/main-frontend/credit-registrations/student-number-verifications/preview` - What the
mailed link would link, without linking it.

Writes nothing: the link has to survive a mail scanner opening it.
*/
#[instrument(skip_all)]
#[utoipa::path(
    post,
    path = "/student-number-verifications/preview",
    operation_id = "previewStudentNumberVerificationToken",
    tag = "credit-registrations",
    request_body = PreviewStudentNumberVerificationTokenRequest,
    responses(
        (status = 200, description = "What the token would link", body = StudentNumberVerificationTokenPreview),
        (status = 404, description = "No such token")
    )
)]
pub async fn preview_student_number_verification_token(
    user: AuthUser,
    pool: web::Data<PgPool>,
    payload: web::Json<PreviewStudentNumberVerificationTokenRequest>,
) -> ControllerResult<web::Json<StudentNumberVerificationTokenPreview>> {
    let mut conn = pool.acquire().await?;
    let auth_token = skip_authorize();

    let verification_token = get_token_or_404(&mut conn, &payload.token).await?;
    let current_link = verified_student_numbers::get_by_user_id(&mut conn, user.id).await?;
    let conflict = find_conflicting_account(&mut conn, &verification_token, user.id).await?;
    let course_name = course_name_of_token(&mut conn, &verification_token).await?;
    let details = models::user_details::get_user_details_by_user_id(&mut conn, user.id).await?;
    let expired =
        verification_token.expires_at <= Utc::now() || verification_token.deleted_at.is_some();
    let already_used = verification_token.used_at.is_some();
    let claimable = !expired && !already_used && !conflict;
    // A dead link may have been forwarded, so it no longer shows whose number it is.
    let name_change = name_replacement(&verification_token, &details).filter(|_| claimable);

    auth_token.authorized_ok(web::Json(StudentNumberVerificationTokenPreview {
        student_number: verification_token.student_number.expose_secret().to_owned(),
        sisu_full_name: full_name(&verification_token).filter(|_| claimable),
        course_name,
        emailed_to_masked: mask_email(verification_token.emailed_to.expose_secret()),
        expires_at: verification_token.expires_at,
        expired,
        already_used,
        already_used_by_this_account: verification_token.claimed_by_user_id == Some(user.id),
        conflicts_with_other_account: conflict,
        current_student_number: current_link
            .map(|link| link.student_number.expose_secret().to_owned()),
        target_account_name: joined_name(
            details.first_name.as_deref(),
            details.last_name.as_deref(),
        ),
        target_account_email: details.email,
        name_change,
        claimable,
    }))
}

/**
POST `/api/v0/main-frontend/credit-registrations/student-number-verifications/claim` - Spends
a mailed link and links the student number to the signed-in account.

Any signed-in account may claim any valid token: holding it proves control of the Sisu-held mailbox,
and the session says which of our accounts the person wants to use. The account's name is set to
Sisu's in the same transaction, with the first name the student picked, and pushed to TMC.
*/
#[instrument(skip_all)]
#[utoipa::path(
    post,
    path = "/student-number-verifications/claim",
    operation_id = "claimStudentNumberVerificationToken",
    tag = "credit-registrations",
    request_body = ClaimStudentNumberVerificationTokenRequest,
    responses(
        (status = 200, description = "What the claim did", body = ClaimStudentNumberVerificationTokenResult),
        (status = 400, description = "The first name is not one the preview offered"),
        (status = 404, description = "No such token")
    )
)]
pub async fn claim_student_number_verification_token(
    user: AuthUser,
    pool: web::Data<PgPool>,
    payload: web::Json<ClaimStudentNumberVerificationTokenRequest>,
    tmc_client: web::Data<TmcClient>,
    app_conf: web::Data<ApplicationConfiguration>,
) -> ControllerResult<web::Json<ClaimStudentNumberVerificationTokenResult>> {
    let mut conn = pool.acquire().await?;
    let auth_token = skip_authorize();

    let verification_token = get_token_or_404(&mut conn, &payload.token).await?;
    let refused = |outcome| ClaimStudentNumberVerificationTokenResult {
        outcome,
        student_number: None,
        linked_course_name: None,
        newly_unblocked_registration_count: 0,
    };

    if verification_token.used_at.is_some() {
        return auth_token.authorized_ok(web::Json(refused(
            ClaimStudentNumberVerificationTokenOutcome::AlreadyUsed,
        )));
    }
    if verification_token.expires_at <= Utc::now() || verification_token.deleted_at.is_some() {
        return auth_token.authorized_ok(web::Json(refused(
            ClaimStudentNumberVerificationTokenOutcome::Expired,
        )));
    }
    if find_conflicting_account(&mut conn, &verification_token, user.id).await? {
        return auth_token.authorized_ok(web::Json(refused(
            ClaimStudentNumberVerificationTokenOutcome::StudentNumberAlreadyLinkedToAnotherAccount,
        )));
    }

    let details = models::user_details::get_user_details_by_user_id(&mut conn, user.id).await?;
    let new_name = name_replacement(&verification_token, &details)
        .map(|replacement| {
            let first_name = payload
                .first_name
                .clone()
                .filter(|first_name| replacement.allows(first_name))
                .ok_or_else(|| {
                    ControllerError::new(
                        ControllerErrorType::BadRequest,
                        "The first name must be one of those the preview offered.",
                        None,
                    )
                })?;
            Ok::<_, ControllerError>((first_name, replacement.last_name))
        })
        .transpose()?;

    let course_name = course_name_of_token(&mut conn, &verification_token).await?;
    let linking_mail_source = linking_mail_source_of_token(&mut conn, &verification_token).await?;
    let current_link = verified_student_numbers::get_by_user_id(&mut conn, user.id).await?;
    let already_ours = current_link.as_ref().is_some_and(|link| {
        link.student_number.expose_secret() == verification_token.student_number.expose_secret()
    });

    let mut tx = conn.begin().await?;
    // The atomic single-use guard: two concurrent claims cannot both win here.
    if !student_number_verification_tokens::claim(&mut tx, &verification_token.token, user.id)
        .await?
    {
        tx.rollback().await?;
        return auth_token.authorized_ok(web::Json(refused(
            ClaimStudentNumberVerificationTokenOutcome::AlreadyUsed,
        )));
    }
    let newly_unblocked_registration_count = if already_ours {
        0
    } else {
        link_token_student_number(
            &mut tx,
            &verification_token,
            linking_mail_source,
            current_link,
            user.id,
        )
        .await?
    };
    if let Some((first_name, last_name)) = &new_name {
        models::user_details::update_user_name(&mut tx, user.id, first_name, last_name).await?;
        // Last before the commit: TMC cannot be rolled back, so nothing that may fail comes after it.
        crate::domain::tmc_user_sync::copy_profile_to_tmc(
            user.upstream_id(),
            Some((first_name.clone(), last_name.clone())),
            None,
            &tmc_client,
            &app_conf,
        )
        .await?;
    }
    tx.commit().await?;

    auth_token.authorized_ok(web::Json(ClaimStudentNumberVerificationTokenResult {
        outcome: if already_ours {
            ClaimStudentNumberVerificationTokenOutcome::AlreadyLinkedToThisAccount
        } else {
            ClaimStudentNumberVerificationTokenOutcome::Linked
        },
        student_number: Some(verification_token.student_number.expose_secret().to_owned()),
        linked_course_name: course_name,
        newly_unblocked_registration_count,
    }))
}

/// Links the token's student number to `user_id`, replacing `current_link`, and returns how many
/// registrations that unblocked.
async fn link_token_student_number(
    conn: &mut PgConnection,
    verification_token: &StudentNumberVerificationToken,
    linking_mail_source: Option<LinkingMailSource>,
    current_link: Option<VerifiedStudentNumber>,
    user_id: Uuid,
) -> Result<i64, ControllerError> {
    // A student who changed programmes has a new number; the old link is retired, not deleted, so the
    // audit trail survives.
    let (_, newly_unblocked_registration_count) =
        verified_student_numbers::replace_verified_student_number(
            conn,
            current_link.map(|link| link.id),
            &NewVerifiedStudentNumber {
                user_id,
                student_number: verification_token.student_number.clone(),
                sisu_person_id: verification_token.sisu_person_id.clone(),
                first_names: verification_token.first_names.clone(),
                last_name: verification_token.last_name.clone(),
                verified_via: StudentNumberVerificationMethod::EmailedLink,
                verified_via_email: Some(verification_token.emailed_to.clone()),
                linked_by_user_id: None,
                link_reason: None,
                verified_from_course_id: verification_token.course_id,
            },
            Some(user_id),
            CreditRegistrationEventKind::StudentAction,
            "The student linked a student number.",
        )
        .await?;
    // The mail went out because the course roster lists them, which proves an enrolment.
    if let Some(source) = linking_mail_source {
        credit_registration_enrolment_check_signals::record_account_link(conn, user_id, source)
            .await?;
    }
    Ok(newly_unblocked_registration_count)
}

/// Assembles the wire rows for one account, adding the linking-mail status the ledger does not carry.
async fn build_my_credit_registrations(
    conn: &mut PgConnection,
    user_id: Uuid,
    filter: StudentRegistrationFilter,
) -> Result<Vec<MyCreditRegistration>, ControllerError> {
    let rows =
        models::credit_registrations::get_student_facing_by_user_id(conn, user_id, filter).await?;

    let ids: Vec<Uuid> = rows.iter().map(|row| row.id).collect();
    let notification_mails = student_notifications::get_for_registrations(conn, &ids).await?;
    let ids_with_enrolment: Vec<Uuid> = rows
        .iter()
        .filter(|row| row.has_usable_enrolment())
        .map(|row| row.id)
        .collect();
    let enrolment_found_entries = credit_registration_events::get_latest_state_entries(
        conn,
        &ids_with_enrolment,
        &[student_progress::ENROLMENT_FOUND_STATE],
    )
    .await?;

    let mut verdicts: HashMap<Uuid, MyEnrolmentVerdict> =
        credit_registration_verdicts::get_standing_notices_by_registration_ids(conn, &ids)
            .await?
            .into_iter()
            .map(|verdict| (verdict.credit_registration_id, verdict.into()))
            .collect();
    let handled_another_way: HashSet<Uuid> = if rows
        .iter()
        .any(|row| row.state == CreditRegistrationState::Cancelled)
    {
        credit_registration_verdicts::get_handled_another_way_registration_ids(conn, &ids)
            .await?
            .into_iter()
            .collect()
    } else {
        HashSet::new()
    };

    let mut linking_mails: Option<LinkingMailCache> = None;
    let mut has_old_account_case: Option<bool> = None;
    let mut res = Vec::with_capacity(rows.len());
    for row in rows {
        let state = row.state;
        let status = if row.is_prompted_check_unanswered() {
            StudentFacingCreditRegistrationStatus::LookingForEnrolment
        } else {
            StudentFacingCreditRegistrationStatus::of(
                state,
                row.preconditions(),
                row.enrolment_resolved,
            )
            .held_for_prerequisite(state, row.prerequisite_met)
        };
        let needs_student_number =
            status == StudentFacingCreditRegistrationStatus::NeedsStudentNumber;
        let (linking_email, is_student_number_on_other_account) = if needs_student_number {
            if has_old_account_case.is_none() {
                has_old_account_case = Some(
                    !credit_registration_old_account_cases::get_standing_by_user_ids(
                        conn,
                        &[user_id],
                    )
                    .await?
                    .is_empty(),
                );
            }
            (
                resolve_linking_email(conn, user_id, &row, &mut linking_mails).await?,
                has_old_account_case == Some(true),
            )
        } else {
            (None, false)
        };
        let notification_email =
            NotificationEmailStatus::for_state(state, row.id, &notification_mails);
        let progress = StudentRegistrationProgress::of(ProgressFacts {
            state,
            has_usable_enrolment: row.has_usable_enrolment(),
            enrolment_found_at: enrolment_found_entries
                .get(&(row.id, student_progress::ENROLMENT_FOUND_STATE))
                .copied(),
            has_submitted_attainment: row.has_submitted_attainment,
            submitted_at: row.submitted_at,
            partially_registered_at: row.partially_registered_at,
            registered_at: row.registered_at,
        });
        let marks = HandCheckMarks {
            enrolment_verdict: verdicts.remove(&row.id),
            is_handled_another_way: handled_another_way.contains(&row.id),
            is_student_number_on_other_account,
        };
        res.push(to_my_credit_registration(
            row,
            status,
            linking_email,
            notification_email,
            progress,
            marks,
        ));
    }
    Ok(res)
}

/// What staff found by hand about one of the student's rows.
struct HandCheckMarks {
    enrolment_verdict: Option<MyEnrolmentVerdict>,
    is_handled_another_way: bool,
    is_student_number_on_other_account: bool,
}

fn to_my_credit_registration(
    row: StudentCreditRegistration,
    status: StudentFacingCreditRegistrationStatus,
    linking_email: Option<LinkingEmailStatus>,
    notification_email: Option<NotificationEmailStatus>,
    progress: Option<StudentRegistrationProgress>,
    marks: HandCheckMarks,
) -> MyCreditRegistration {
    let enrolment_found = row.has_usable_enrolment();
    let can_request_enrolment_recheck = can_student_request_enrolment_recheck(
        row.state,
        row.created_at,
        row.enrolment_check_requested_at,
        row.enrolment_checked_at,
    );
    MyCreditRegistration {
        id: row.id,
        course_id: row.course_id,
        course_name: row.course_name,
        course_slug: row.course_slug,
        course_module_id: row.course_module_id,
        course_module_name: row.course_module_name,
        external_completion_id: row.external_completion_id,
        moocfi_course_id: row.moocfi_course_id,
        uh_course_code: row.uh_course_code,
        ects_credits: row.ects_credits,
        completion_date: row.completion_date,
        student_facing_status: status,
        registry_already_held_equal_or_better: row.state == CreditRegistrationState::NotImproved,
        status_is_moving: status.is_moving(),
        error_code: row.error_code,
        next_attempt_at: row.next_attempt_at,
        registered_at: row.registered_at,
        sisu_attainment_id: row.sisu_attainment_id,
        is_partial_attainment: row.is_partial_attainment,
        student_number: expose_option(&row.student_number).map(str::to_owned),
        grade_id: row.grade_id,
        grade_scale_id: row.grade_scale_id,
        credits: row.credits,
        attempt_number: row.attempt_number,
        superseded: row.superseded_by_id.is_some(),
        can_request_enrolment_recheck,
        enrolment_found,
        enrolment_checked_at: row.enrolment_checked_at,
        enrolment_realisation_name: row.enrolment_realisation_name,
        submitted_at: row.submitted_at,
        is_processing_in_sisu: status == StudentFacingCreditRegistrationStatus::WaitingForSisu
            && row.partially_registered_at.is_some(),
        enrolment_link: row.enrolment_link,
        progress,
        linking_email,
        notification_email,
        enrolment_verdict: marks.enrolment_verdict,
        is_handled_another_way: marks.is_handled_another_way,
        is_student_number_on_other_account: marks.is_student_number_on_other_account,
    }
}

/// An account's linking mails and their send status, fetched once per request rather than once per
/// row: they are the same for every one of a student's rows.
struct LinkingMailCache {
    mails: Vec<CreditRegistrationAccountLinkingEmail>,
    reports: HashMap<Uuid, EmailSendStatusReport>,
    link_states: HashMap<Uuid, LinkingMailLinkState>,
}

/// The latest linking mail for this account's Sisu person on this course or mooc.fi target. `None`
/// for an account that was never linked: the mail is addressed to a Sisu person, not to an email
/// address.
async fn resolve_linking_email(
    conn: &mut PgConnection,
    user_id: Uuid,
    row: &StudentCreditRegistration,
    cache: &mut Option<LinkingMailCache>,
) -> Result<Option<LinkingEmailStatus>, ControllerError> {
    if cache.is_none() {
        // Only a number proven through its Sisu mailbox is known to be this student's; mails found
        // through any other unlinked number may be someone else's.
        let mails =
            match verified_student_numbers::get_latest_including_deleted_by_user_id(conn, user_id)
                .await?
                .filter(|link| link.verified_via == StudentNumberVerificationMethod::EmailedLink)
                .and_then(|link| link.sisu_person_id)
            {
                Some(person_id) => {
                    credit_registration_account_linking_emails::get_by_sisu_person_id(
                        conn,
                        person_id.expose_secret(),
                    )
                    .await?
                }
                None => Vec::new(),
            };
        let ids: Vec<Uuid> = mails.iter().map(|mail| mail.id).collect();
        let reports =
            credit_registration_account_linking_emails::get_send_status_reports(conn, &ids).await?;
        let link_states =
            credit_registration_account_linking_emails::get_link_states(conn, &ids).await?;
        *cache = Some(LinkingMailCache {
            mails,
            reports,
            link_states,
        });
    }
    let cache = cache.as_ref().ok_or_else(|| {
        controller_err!(
            InternalServerError,
            "linking mail cache was not populated".to_string()
        )
    })?;
    let mut course_mails = cache.mails.iter().filter(|mail| {
        mail.course_id == row.course_id
            && mail.external_credit_target_id == row.external_credit_target_id
    });
    let Some(mail) = course_mails.next() else {
        return Ok(None);
    };
    let Some(report) = cache.reports.get(&mail.id) else {
        return Ok(None);
    };
    let mail_count = 1 + course_mails.count() as i64;
    let link_state = match cache.link_states.get(&mail.id) {
        Some(LinkingMailLinkState::Usable) => LinkingEmailLinkState::Usable,
        Some(LinkingMailLinkState::Used) => LinkingEmailLinkState::Used,
        _ if mail_count < MAX_LINKING_MAILS_PER_PERSON_AND_COURSE => {
            LinkingEmailLinkState::ExpiredCanResend
        }
        _ => LinkingEmailLinkState::ExpiredNoResend,
    };
    Ok(Some(LinkingEmailStatus {
        email_send_status: report.email_send_status,
        sent_at: report.sent_at,
        emailed_to_masked: mask_email(mail.emailed_to.expose_secret()),
        link_state,
    }))
}

fn to_my_verified_student_number(link: VerifiedStudentNumber) -> MyVerifiedStudentNumber {
    MyVerifiedStudentNumber {
        student_number: link.student_number.expose_secret().to_owned(),
        verified_at: link.verified_at,
        verified_via: link.verified_via,
        verified_via_email_masked: expose_option(&link.verified_via_email).map(mask_email),
    }
}

async fn get_token_or_404(
    conn: &mut PgConnection,
    token: &DbSecret,
) -> Result<StudentNumberVerificationToken, ControllerError> {
    student_number_verification_tokens::get_by_token_any_state(conn, token)
        .await?
        .ok_or_else(|| controller_err!(NotFound, "Not found.".to_string()))
}

/// Whether the token's holder is already live on some other account of ours.
async fn find_conflicting_account(
    conn: &mut PgConnection,
    token: &StudentNumberVerificationToken,
    user_id: Uuid,
) -> Result<bool, ControllerError> {
    let conflict = verified_student_numbers::find_link_conflict(
        conn,
        token.student_number.expose_secret(),
        token.sisu_person_id.expose_secret(),
        user_id,
    )
    .await?;
    Ok(conflict == Some(LinkConflict::AnotherAccount))
}

/// What the token's mail was sent for: the course on the token, or the mooc.fi target of the mail
/// carrying it, since a token has no column for a target.
async fn linking_mail_source_of_token(
    conn: &mut PgConnection,
    token: &StudentNumberVerificationToken,
) -> Result<Option<LinkingMailSource>, ControllerError> {
    if let Some(course_id) = token.course_id {
        return Ok(Some(LinkingMailSource::Course(course_id)));
    }
    Ok(credit_registration_account_linking_emails::get_source_by_token_id(conn, token.id).await?)
}

async fn course_name_of_token(
    conn: &mut PgConnection,
    token: &StudentNumberVerificationToken,
) -> Result<Option<String>, ControllerError> {
    let name = match linking_mail_source_of_token(conn, token).await? {
        Some(LinkingMailSource::Course(course_id)) => {
            models::courses::get_course(conn, course_id).await?.name
        }
        Some(LinkingMailSource::ExternalCreditTarget(target_id)) => {
            let target = models::external_credit_targets::get_by_id(conn, target_id).await?;
            target.display_name()
        }
        None => return Ok(None),
    };
    Ok(Some(name))
}

/// One of the caller's completions: a module's, or one code's row of a mooc.fi completion.
#[derive(Debug, Clone, Copy)]
enum SubjectRef {
    CourseModule(Uuid),
    ExternalCompletion(Uuid),
}

impl SubjectRef {
    fn registration_filter(self) -> StudentRegistrationFilter {
        match self {
            Self::CourseModule(course_module_id) => StudentRegistrationFilter {
                course_module_id: Some(course_module_id),
                ..StudentRegistrationFilter::default()
            },
            Self::ExternalCompletion(external_completion_id) => StudentRegistrationFilter {
                external_completion_id: Some(external_completion_id),
                ..StudentRegistrationFilter::default()
            },
        }
    }
}

/// The first names and last name Sisu held when the token was minted, or `None` when it held neither.
fn full_name(token: &StudentNumberVerificationToken) -> Option<String> {
    joined_name(
        expose_option(&token.first_names),
        expose_option(&token.last_name),
    )
}

/// `first` and `last` as one display name, or `None` when both are blank.
fn joined_name(first: Option<&str>, last: Option<&str>) -> Option<String> {
    let parts: Vec<&str> = [first, last]
        .into_iter()
        .flatten()
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect();
    (!parts.is_empty()).then(|| parts.join(" "))
}

/// The name claiming `token` gives the account described by `details`; `None` keeps its name.
fn name_replacement(
    token: &StudentNumberVerificationToken,
    details: &UserDetail,
) -> Option<NameReplacement> {
    sisu_name::align(
        expose_option(&token.first_names),
        expose_option(&token.last_name),
        details.first_name.as_deref(),
        details.last_name.as_deref(),
    )
}

/// The caller's answer about where they enrol for one completion, and whether it can still be
/// changed.
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct MyEnrolmentRoute {
    /// The course module completion or mooc.fi completion the answer is for.
    pub subject_id: Uuid,
    /// `None` until the student answers the question, as are the answers below.
    pub route: Option<CreditRegistrationEnrolmentRoute>,
    pub has_finnish_personal_identity_code: Option<bool>,
    pub need: Option<CreditRegistrationNeed>,
    pub identification: Option<CreditRegistrationIdentification>,
    pub need_after_reconsider: Option<CreditRegistrationNeed>,
    /// The standing "I have enrolled" press; `None` while our team's verdict answers it.
    pub enrolment_confirmed_at: Option<DateTime<Utc>>,
    pub certificate_chosen_at: Option<DateTime<Utc>>,
    /// False once a usable enrolment has been found: the answer only picks which enrolment
    /// instructions to show, so once we have the enrolment there is nothing left for it to change.
    /// A row parked on `no_usable_enrolment` is still asking the student to enrol, so it stays true.
    pub can_change: bool,
}

/// Every answer at once, replacing the stored ones: an answer left out is cleared.
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct SetEnrolmentRoutePayload {
    pub route: CreditRegistrationEnrolmentRoute,
    pub has_finnish_personal_identity_code: Option<bool>,
    pub need: Option<CreditRegistrationNeed>,
    pub identification: Option<CreditRegistrationIdentification>,
    pub need_after_reconsider: Option<CreditRegistrationNeed>,
}

/// The caller's completion for a module, whichever registration path it is on, which is also the
/// ownership check: the lookup is scoped to their own user, so a module someone else completed is a
/// not-found rather than a forbidden.
///
/// The one [`models::course_module_completions::select_registration_completion`] picks, the same
/// one the registration page itself is drawn from.
async fn my_registration_completion_for_module(
    conn: &mut PgConnection,
    user_id: Uuid,
    course_module_id: Uuid,
) -> Result<CourseModuleCompletion, ControllerError> {
    let completion =
        models::course_module_completions::get_registration_completion_by_user_and_course_module_id(
            conn,
            user_id,
            course_module_id,
        )
        .await?;
    Ok(completion)
}

/// The caller's completion behind `subject`, but only on the push path, and only their own: either
/// miss is a not-found.
///
/// A module completion the old path owns is a not-found: enrolment answers exist only for the push
/// path, which includes a taken-over completion still waiting for it to start. A mooc.fi completion
/// is always on the push path.
async fn my_pipeline_subject(
    conn: &mut PgConnection,
    user_id: Uuid,
    subject: SubjectRef,
) -> Result<SubjectId, ControllerError> {
    match subject {
        SubjectRef::CourseModule(course_module_id) => {
            let completion =
                my_registration_completion_for_module(conn, user_id, course_module_id).await?;
            if !completion.has_push_path_flow(Utc::now()) {
                return Err(controller_err!(NotFound, "Not found.".to_string()));
            }
            Ok(SubjectId::CourseModuleCompletion(completion.id))
        }
        SubjectRef::ExternalCompletion(external_completion_id) => {
            let completion = my_external_completion(conn, user_id, external_completion_id).await?;
            Ok(SubjectId::ExternalCompletion(completion.id))
        }
    }
}

/// The caller's live registration for `subject`, or `None` before the pipeline has created one.
async fn my_live_registration(
    conn: &mut PgConnection,
    user_id: Uuid,
    subject: SubjectRef,
) -> Result<Option<StudentCreditRegistration>, ControllerError> {
    let rows = models::credit_registrations::get_student_facing_by_user_id(
        conn,
        user_id,
        subject.registration_filter(),
    )
    .await?;
    Ok(rows.into_iter().find(|row| row.superseded_by_id.is_none()))
}

/// The caller's enrolment answer, with what a write to it needs besides.
struct CurrentEnrolmentRoute {
    subject: SubjectId,
    answer: MyEnrolmentRoute,
    registration: Option<StudentCreditRegistration>,
    /// An admin's verdict answers the press, which then reads as not made.
    has_standing_verdict: bool,
}

async fn build_my_enrolment_route(
    conn: &mut PgConnection,
    user_id: Uuid,
    subject: SubjectRef,
) -> Result<CurrentEnrolmentRoute, ControllerError> {
    build_my_enrolment_route_with_verdict(conn, user_id, subject, None).await
}

/// [`build_my_enrolment_route`] for a caller that already knows whether a verdict stands on the
/// live registration; `None` looks it up.
async fn build_my_enrolment_route_with_verdict(
    conn: &mut PgConnection,
    user_id: Uuid,
    subject: SubjectRef,
    has_standing_verdict: Option<bool>,
) -> Result<CurrentEnrolmentRoute, ControllerError> {
    let subject_id = my_pipeline_subject(conn, user_id, subject).await?;
    let registration = my_live_registration(conn, user_id, subject).await?;
    let answer = credit_registration_enrolment_routes::get_by_subject(conn, subject_id).await?;
    let can_change = !registration
        .as_ref()
        .is_some_and(|row| row.has_usable_enrolment());
    let has_standing_verdict = match has_standing_verdict {
        Some(known) => known,
        None => credit_registration_verdicts::has_standing_by_subject(conn, subject_id).await?,
    };
    Ok(CurrentEnrolmentRoute {
        subject: subject_id,
        answer: my_enrolment_route(subject_id, answer, can_change, has_standing_verdict),
        registration,
        has_standing_verdict,
    })
}

/// Kept apart from [`build_my_enrolment_route`] so a write can answer from the row it already
/// returned, instead of reading the completion and the registration back a second time.
fn my_enrolment_route(
    subject: SubjectId,
    answer: Option<EnrolmentRouteAnswer>,
    can_change: bool,
    has_standing_verdict: bool,
) -> MyEnrolmentRoute {
    let subject_id = subject.id();
    match answer {
        Some(answer) => MyEnrolmentRoute {
            subject_id,
            route: Some(answer.route),
            has_finnish_personal_identity_code: answer.has_finnish_personal_identity_code,
            need: answer.need,
            identification: answer.identification,
            need_after_reconsider: answer.need_after_reconsider,
            enrolment_confirmed_at: answer
                .enrolment_confirmed_at
                .filter(|_| !has_standing_verdict),
            certificate_chosen_at: answer.certificate_chosen_at,
            can_change,
        },
        None => MyEnrolmentRoute {
            subject_id,
            route: None,
            has_finnish_personal_identity_code: None,
            need: None,
            identification: None,
            need_after_reconsider: None,
            enrolment_confirmed_at: None,
            certificate_chosen_at: None,
            can_change,
        },
    }
}

async fn set_enrolment_route_for(
    conn: &mut PgConnection,
    user_id: Uuid,
    current: CurrentEnrolmentRoute,
    payload: &SetEnrolmentRoutePayload,
) -> Result<MyEnrolmentRoute, ControllerError> {
    if !current.answer.can_change {
        return Err(controller_err!(
            BadRequest,
            "We can already see your enrolment, so this answer no longer changes anything."
                .to_string()
        ));
    }
    let answer = credit_registration_enrolment_routes::set_answers(
        conn,
        current.subject,
        user_id,
        &EnrolmentAnswers {
            route: payload.route,
            has_finnish_personal_identity_code: payload.has_finnish_personal_identity_code,
            need: payload.need,
            identification: payload.identification,
            need_after_reconsider: payload.need_after_reconsider,
        },
    )
    .await?;
    Ok(my_enrolment_route(
        current.subject,
        Some(answer),
        current.answer.can_change,
        current.has_standing_verdict,
    ))
}

async fn confirm_enrolment_for(
    conn: &mut PgConnection,
    user_id: Uuid,
    current: CurrentEnrolmentRoute,
) -> Result<MyEnrolmentRoute, ControllerError> {
    if current.answer.route.is_none() {
        return Err(controller_err!(
            BadRequest,
            "Tell us where you enrol first.".to_string()
        ));
    }
    if !current.answer.can_change {
        return Err(controller_err!(
            BadRequest,
            "We can already see your enrolment.".to_string()
        ));
    }
    let answer = if current.has_standing_verdict {
        credit_registration_verdicts::clear_standing_by_subject(conn, current.subject).await?;
        credit_registration_enrolment_routes::repress_enrolment_confirmed(conn, current.subject)
            .await?
    } else {
        credit_registration_enrolment_routes::set_enrolment_confirmed(
            conn,
            current.subject,
            Some(Utc::now()),
        )
        .await?
    };
    match current.registration {
        Some(registration) if registration.is_waiting_for_enrolment() => {
            start_student_enrolment_recheck(
                conn,
                user_id,
                RecheckTarget {
                    registration_id: registration.id,
                    subject: current.subject,
                },
                registration.created_at,
                "The student said they had enrolled.",
            )
            .await?;
        }
        _ => {
            // No row waits yet: a row that starts waiting takes its group from the signal, and an
            // unlinked student's signal makes their course code's enrolment list due.
            credit_registration_enrolment_check_signals::record_check_request(
                conn,
                current.subject,
                EnrolmentCheckSource::StudentRequest,
            )
            .await?;
        }
    }
    Ok(my_enrolment_route(
        current.subject,
        Some(answer),
        current.answer.can_change,
        false,
    ))
}

async fn withdraw_enrolment_confirmation_for(
    conn: &mut PgConnection,
    current: CurrentEnrolmentRoute,
) -> Result<MyEnrolmentRoute, ControllerError> {
    if !current.answer.can_change {
        return Err(controller_err!(
            BadRequest,
            "We can already see your enrolment, so there is nothing to undo.".to_string()
        ));
    }
    let answer = match current.answer.route {
        // No answer is already what this asks for, so it is an answer rather than a 404.
        None => None,
        Some(_) => Some(
            credit_registration_enrolment_routes::set_enrolment_confirmed(
                conn,
                current.subject,
                None,
            )
            .await?,
        ),
    };
    Ok(my_enrolment_route(
        current.subject,
        answer,
        current.answer.can_change,
        current.has_standing_verdict,
    ))
}

async fn choose_certificate_for(
    conn: &mut PgConnection,
    current: CurrentEnrolmentRoute,
) -> Result<MyEnrolmentRoute, ControllerError> {
    if current.answer.route.is_none() {
        return Err(controller_err!(
            BadRequest,
            "Tell us where you enrol first.".to_string()
        ));
    }
    if !current.answer.can_change {
        return Err(controller_err!(
            BadRequest,
            "We can already see your enrolment.".to_string()
        ));
    }
    let answer =
        credit_registration_enrolment_routes::set_certificate_chosen(conn, current.subject, true)
            .await?;
    Ok(my_enrolment_route(
        current.subject,
        Some(answer),
        current.answer.can_change,
        current.has_standing_verdict,
    ))
}

async fn withdraw_certificate_choice_for(
    conn: &mut PgConnection,
    current: CurrentEnrolmentRoute,
) -> Result<MyEnrolmentRoute, ControllerError> {
    if !current.answer.can_change {
        return Err(controller_err!(
            BadRequest,
            "We can already see your enrolment, so there is nothing to undo.".to_string()
        ));
    }
    let answer = match current.answer.route {
        // No answer is already what this asks for, so it is an answer rather than a 404.
        None => None,
        Some(_) => Some(
            credit_registration_enrolment_routes::set_certificate_chosen(
                conn,
                current.subject,
                false,
            )
            .await?,
        ),
    };
    Ok(my_enrolment_route(
        current.subject,
        answer,
        current.answer.can_change,
        current.has_standing_verdict,
    ))
}

/// A write of the caller's enrolment answers, as one of the `/enrolment-route` routes asks it.
#[derive(Debug, Clone, Copy)]
enum AnswerChange<'a> {
    Set(&'a SetEnrolmentRoutePayload),
    ConfirmEnrolment,
    WithdrawEnrolmentConfirmation,
    ChooseCertificate,
    WithdrawCertificateChoice,
}

async fn change_answers(
    conn: &mut PgConnection,
    user_id: Uuid,
    current: CurrentEnrolmentRoute,
    change: AnswerChange<'_>,
) -> Result<MyEnrolmentRoute, ControllerError> {
    match change {
        AnswerChange::Set(payload) => {
            set_enrolment_route_for(conn, user_id, current, payload).await
        }
        AnswerChange::ConfirmEnrolment => confirm_enrolment_for(conn, user_id, current).await,
        AnswerChange::WithdrawEnrolmentConfirmation => {
            withdraw_enrolment_confirmation_for(conn, current).await
        }
        AnswerChange::ChooseCertificate => choose_certificate_for(conn, current).await,
        AnswerChange::WithdrawCertificateChoice => {
            withdraw_certificate_choice_for(conn, current).await
        }
    }
}

/// [`change_answers`] for the caller's completion of a module, all or none.
async fn change_module_answers(
    conn: &mut PgConnection,
    user_id: Uuid,
    course_module_id: Uuid,
    change: AnswerChange<'_>,
) -> Result<MyEnrolmentRoute, ControllerError> {
    let mut tx = conn.begin().await?;
    let current =
        build_my_enrolment_route(&mut tx, user_id, SubjectRef::CourseModule(course_module_id))
            .await?;
    let answer = change_answers(&mut tx, user_id, current, change).await?;
    tx.commit().await?;
    Ok(answer)
}

/// The answers of every code `moocfi_completion_id` registers under whose answers can still
/// change, so each code's enrolment check reads the same answers. With none left that can, the
/// first code's, which refuses the change as a single code would.
async fn changeable_moocfi_answers(
    conn: &mut PgConnection,
    user_id: Uuid,
    moocfi_completion_id: Uuid,
) -> Result<Vec<CurrentEnrolmentRoute>, ControllerError> {
    let mut currents = Vec::new();
    for row in my_registering_moocfi_rows(conn, user_id, moocfi_completion_id).await? {
        currents.push(
            build_my_enrolment_route(conn, user_id, SubjectRef::ExternalCompletion(row.id)).await?,
        );
    }
    if currents.iter().any(|current| current.answer.can_change) {
        currents.retain(|current| current.answer.can_change);
    } else {
        currents.truncate(1);
    }
    Ok(currents)
}

/// [`change_answers`] for every code of the caller's mooc.fi completion that can still change,
/// all or none.
async fn change_moocfi_completion_answers(
    conn: &mut PgConnection,
    user_id: Uuid,
    moocfi_completion_id: Uuid,
    change: AnswerChange<'_>,
) -> Result<(), ControllerError> {
    let mut tx = conn.begin().await?;
    for current in changeable_moocfi_answers(&mut tx, user_id, moocfi_completion_id).await? {
        change_answers(&mut tx, user_id, current, change).await?;
    }
    tx.commit().await?;
    Ok(())
}

async fn record_enrolment_page_visit_for(
    conn: &mut PgConnection,
    current: CurrentEnrolmentRoute,
) -> Result<(), ControllerError> {
    if current
        .registration
        .as_ref()
        .is_some_and(StudentCreditRegistration::has_usable_enrolment)
    {
        return Ok(());
    }
    credit_registration_enrolment_check_signals::record_visit(conn, current.subject).await?;
    if let Some(registration) = current.registration
        && registration.is_waiting_for_enrolment()
    {
        enrolment_checks::record_visit(conn, registration.id, Utc::now()).await?;
    }
    Ok(())
}

/**
GET `/api/v0/main-frontend/credit-registrations/my/by-course-module/{course_module_id}/enrolment-route`
- What the caller said about where they enrol this module.
*/
#[instrument(skip_all, fields(course_module_id = ?course_module_id))]
#[utoipa::path(
    get,
    path = "/my/by-course-module/{course_module_id}/enrolment-route",
    operation_id = "getMyEnrolmentRoute",
    tag = "credit-registrations",
    params(("course_module_id" = Uuid, Path, description = "Course module id")),
    responses(
        (status = 200, description = "The caller's answer for the module", body = MyEnrolmentRoute)
    )
)]
pub async fn get_my_enrolment_route(
    user: AuthUser,
    pool: web::Data<PgPool>,
    course_module_id: web::Path<Uuid>,
) -> ControllerResult<web::Json<MyEnrolmentRoute>> {
    let mut conn = pool.acquire().await?;
    let token = skip_authorize();

    let current = build_my_enrolment_route(
        &mut conn,
        user.id,
        SubjectRef::CourseModule(*course_module_id),
    )
    .await?;

    token.authorized_ok(web::Json(current.answer))
}

/**
PUT `/api/v0/main-frontend/credit-registrations/my/by-course-module/{course_module_id}/enrolment-route`
- Records which university relationship the caller has, which decides where they are told to enrol,
and their answers to the questions that follow it. Replaces every stored answer.
*/
#[instrument(skip_all, fields(course_module_id = ?course_module_id))]
#[utoipa::path(
    put,
    path = "/my/by-course-module/{course_module_id}/enrolment-route",
    operation_id = "setMyEnrolmentRoute",
    tag = "credit-registrations",
    params(("course_module_id" = Uuid, Path, description = "Course module id")),
    request_body = SetEnrolmentRoutePayload,
    responses(
        (status = 200, description = "The stored answer", body = MyEnrolmentRoute)
    )
)]
pub async fn set_my_enrolment_route(
    user: AuthUser,
    pool: web::Data<PgPool>,
    course_module_id: web::Path<Uuid>,
    payload: web::Json<SetEnrolmentRoutePayload>,
) -> ControllerResult<web::Json<MyEnrolmentRoute>> {
    let mut conn = pool.acquire().await?;
    let token = skip_authorize();

    let res = change_module_answers(
        &mut conn,
        user.id,
        *course_module_id,
        AnswerChange::Set(&payload),
    )
    .await?;

    token.authorized_ok(web::Json(res))
}

/**
POST `/api/v0/main-frontend/credit-registrations/my/by-course-module/{course_module_id}/enrolment-route/confirm`
- The caller says they have enrolled.

Counts as a check request: a waiting registration restarts its checks on the check-requested
schedule, under the limit every check request shares. Recorded against the completion too, so a
registration that starts waiting later starts on that schedule. For a caller with no linked
student number, it also makes the course code's enrolment list due sooner.
*/
#[instrument(skip_all, fields(course_module_id = ?course_module_id))]
#[utoipa::path(
    post,
    path = "/my/by-course-module/{course_module_id}/enrolment-route/confirm",
    operation_id = "confirmMyEnrolment",
    tag = "credit-registrations",
    params(("course_module_id" = Uuid, Path, description = "Course module id")),
    responses(
        (status = 200, description = "The stored answer", body = MyEnrolmentRoute)
    )
)]
pub async fn confirm_my_enrolment(
    user: AuthUser,
    pool: web::Data<PgPool>,
    course_module_id: web::Path<Uuid>,
) -> ControllerResult<web::Json<MyEnrolmentRoute>> {
    let mut conn = pool.acquire().await?;
    let token = skip_authorize();

    let res = change_module_answers(
        &mut conn,
        user.id,
        *course_module_id,
        AnswerChange::ConfirmEnrolment,
    )
    .await?;

    token.authorized_ok(web::Json(res))
}

/**
DELETE `/api/v0/main-frontend/credit-registrations/my/by-course-module/{course_module_id}/enrolment-route/confirm`
- The caller takes back saying they had enrolled.
*/
#[instrument(skip_all, fields(course_module_id = ?course_module_id))]
#[utoipa::path(
    delete,
    path = "/my/by-course-module/{course_module_id}/enrolment-route/confirm",
    operation_id = "withdrawMyEnrolmentConfirmation",
    tag = "credit-registrations",
    params(("course_module_id" = Uuid, Path, description = "Course module id")),
    responses(
        (status = 200, description = "The stored answer", body = MyEnrolmentRoute)
    )
)]
pub async fn withdraw_my_enrolment_confirmation(
    user: AuthUser,
    pool: web::Data<PgPool>,
    course_module_id: web::Path<Uuid>,
) -> ControllerResult<web::Json<MyEnrolmentRoute>> {
    let mut conn = pool.acquire().await?;
    let token = skip_authorize();

    let res = change_module_answers(
        &mut conn,
        user.id,
        *course_module_id,
        AnswerChange::WithdrawEnrolmentConfirmation,
    )
    .await?;

    token.authorized_ok(web::Json(res))
}

/**
POST `/api/v0/main-frontend/credit-registrations/my/by-course-module/{course_module_id}/enrolment-route/certificate-choice`
- The caller takes the certificate instead of registering credits.

Advisory like the other answers: the pipeline still registers the completion.
*/
#[instrument(skip_all, fields(course_module_id = ?course_module_id))]
#[utoipa::path(
    post,
    path = "/my/by-course-module/{course_module_id}/enrolment-route/certificate-choice",
    operation_id = "chooseMyCertificate",
    tag = "credit-registrations",
    params(("course_module_id" = Uuid, Path, description = "Course module id")),
    responses(
        (status = 200, description = "The stored answer", body = MyEnrolmentRoute)
    )
)]
pub async fn choose_my_certificate(
    user: AuthUser,
    pool: web::Data<PgPool>,
    course_module_id: web::Path<Uuid>,
) -> ControllerResult<web::Json<MyEnrolmentRoute>> {
    let mut conn = pool.acquire().await?;
    let token = skip_authorize();

    let res = change_module_answers(
        &mut conn,
        user.id,
        *course_module_id,
        AnswerChange::ChooseCertificate,
    )
    .await?;

    token.authorized_ok(web::Json(res))
}

/**
DELETE `/api/v0/main-frontend/credit-registrations/my/by-course-module/{course_module_id}/enrolment-route/certificate-choice`
- The caller takes back choosing the certificate.
*/
#[instrument(skip_all, fields(course_module_id = ?course_module_id))]
#[utoipa::path(
    delete,
    path = "/my/by-course-module/{course_module_id}/enrolment-route/certificate-choice",
    operation_id = "withdrawMyCertificateChoice",
    tag = "credit-registrations",
    params(("course_module_id" = Uuid, Path, description = "Course module id")),
    responses(
        (status = 200, description = "The stored answer", body = MyEnrolmentRoute)
    )
)]
pub async fn withdraw_my_certificate_choice(
    user: AuthUser,
    pool: web::Data<PgPool>,
    course_module_id: web::Path<Uuid>,
) -> ControllerResult<web::Json<MyEnrolmentRoute>> {
    let mut conn = pool.acquire().await?;
    let token = skip_authorize();

    let res = change_module_answers(
        &mut conn,
        user.id,
        *course_module_id,
        AnswerChange::WithdrawCertificateChoice,
    )
    .await?;

    token.authorized_ok(web::Json(res))
}

/// What the caller wrote about needing the credits rather than a certificate.
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct MyCreditJustification {
    pub justification: String,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct SetCreditJustificationPayload {
    pub justification: String,
}

/// Long enough for the few sentences the question asks for; a bound at all so a scripted client
/// cannot park a book in the column.
const CREDIT_JUSTIFICATION_MAX_LENGTH: usize = 4000;

/**
PUT `/api/v0/main-frontend/credit-registrations/my/by-course-module/{course_module_id}/credit-justification`
- Records why the caller needs the credits in the study registry rather than a certificate.

Advisory: nothing reads it, and it neither gates nor speeds up the registration the student goes on
to make. Asked on the old registration page, so unlike the enrolment answers it is stored for
completions on either path.
*/
#[instrument(skip_all, fields(course_module_id = ?course_module_id))]
#[utoipa::path(
    put,
    path = "/my/by-course-module/{course_module_id}/credit-justification",
    operation_id = "setMyCreditJustification",
    tag = "credit-registrations",
    params(("course_module_id" = Uuid, Path, description = "Course module id")),
    request_body = SetCreditJustificationPayload,
    responses(
        (status = 200, description = "The stored answer", body = MyCreditJustification)
    )
)]
pub async fn set_my_credit_justification(
    user: AuthUser,
    pool: web::Data<PgPool>,
    course_module_id: web::Path<Uuid>,
    payload: web::Json<SetCreditJustificationPayload>,
) -> ControllerResult<web::Json<MyCreditJustification>> {
    let mut conn = pool.acquire().await?;
    let token = skip_authorize();

    let justification = validated_justification(&payload)?;
    let completion =
        my_registration_completion_for_module(&mut conn, user.id, *course_module_id).await?;
    let stored = completion_registration_credit_justifications::upsert(
        &mut conn,
        completion.id,
        user.id,
        justification,
    )
    .await?;

    token.authorized_ok(web::Json(MyCreditJustification {
        justification: stored.justification,
        updated_at: stored.updated_at,
    }))
}

/**
PUT `/api/v0/main-frontend/credit-registrations/my/by-moocfi-completion/{moocfi_completion_id}/credit-justification`
- [`set_my_credit_justification`] for a mooc.fi completion.

Stored against the mooc.fi completion rather than a code's row, so the answer survives a tier change
that replaces the rows.
*/
#[instrument(skip_all, fields(moocfi_completion_id = ?moocfi_completion_id))]
#[utoipa::path(
    put,
    path = "/my/by-moocfi-completion/{moocfi_completion_id}/credit-justification",
    operation_id = "setMyMoocfiCompletionCreditJustification",
    tag = "credit-registrations",
    params(("moocfi_completion_id" = Uuid, Path, description = "mooc.fi completion id")),
    request_body = SetCreditJustificationPayload,
    responses(
        (status = 200, description = "The stored answer", body = MyCreditJustification),
        (status = 404, description = "No such mooc.fi completion of the caller's")
    )
)]
pub async fn set_my_moocfi_completion_credit_justification(
    user: AuthUser,
    pool: web::Data<PgPool>,
    moocfi_completion_id: web::Path<Uuid>,
    payload: web::Json<SetCreditJustificationPayload>,
) -> ControllerResult<web::Json<MyCreditJustification>> {
    let mut conn = pool.acquire().await?;
    let token = skip_authorize();

    let justification = validated_justification(&payload)?;
    my_moocfi_completion_rows(&mut conn, user.id, *moocfi_completion_id).await?;
    let stored = completion_registration_credit_justifications::upsert_for_moocfi_completion(
        &mut conn,
        user.id,
        *moocfi_completion_id,
        justification,
    )
    .await?;

    token.authorized_ok(web::Json(MyCreditJustification {
        justification: stored.justification,
        updated_at: stored.updated_at,
    }))
}

/// The trimmed answer, or a 400 for an empty or overlong one.
fn validated_justification(
    payload: &SetCreditJustificationPayload,
) -> Result<&str, ControllerError> {
    let justification = payload.justification.trim();
    if justification.is_empty() {
        return Err(controller_err!(
            BadRequest,
            "Tell us why you need the credits.".to_string()
        ));
    }
    if justification.chars().count() > CREDIT_JUSTIFICATION_MAX_LENGTH {
        return Err(controller_err!(
            BadRequest,
            format!("Keep your answer under {CREDIT_JUSTIFICATION_MAX_LENGTH} characters.")
        ));
    }
    Ok(justification)
}

/// Where the caller asks to be sent on mooc.fi.
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct CreateMoocfiHandoffPayload {
    pub destination: MoocfiHandoffDestination,
    /// The language the caller is using courses in; see
    /// [`headless_lms_base::config::MoocfiConfiguration::localized_frontend_url`].
    pub ui_language: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct MoocfiHandoff {
    /// Open it with a full navigation: the token is in the fragment, which mooc.fi's page reads.
    pub redirect_url: String,
}

/// mooc.fi's backend redeems the token within this, so it only has to cover a redirect.
const MOOCFI_HANDOFF_LIFETIME: chrono::TimeDelta = chrono::TimeDelta::seconds(60);

/**
POST `/api/v0/main-frontend/credit-registrations/my/by-moocfi-completion/{moocfi_completion_id}/moocfi-handoff`
- Mints a single-use handoff that signs the caller in on mooc.fi and sends them to `destination`.

mooc.fi's backend redeems it through [`crate::controllers::moocfi::outbound_handoffs`], learning the
student and the course from the stored completion, never from this request. Only from the IP that
minted it.
*/
#[instrument(skip_all, fields(moocfi_completion_id = ?moocfi_completion_id))]
#[utoipa::path(
    post,
    path = "/my/by-moocfi-completion/{moocfi_completion_id}/moocfi-handoff",
    operation_id = "createMyMoocfiHandoff",
    tag = "credit-registrations",
    params(("moocfi_completion_id" = Uuid, Path, description = "mooc.fi completion id")),
    request_body = CreateMoocfiHandoffPayload,
    responses(
        (status = 200, description = "Where to send the browser", body = MoocfiHandoff),
        (status = 404, description = "No such mooc.fi completion of the caller's"),
        (status = 503, description = "Handoffs to mooc.fi are not configured")
    )
)]
pub async fn create_my_moocfi_handoff(
    request: HttpRequest,
    user: AuthUser,
    pool: web::Data<PgPool>,
    app_conf: web::Data<ApplicationConfiguration>,
    jwt_key: web::Data<headless_lms_base::jwt::JwtKey>,
    moocfi_completion_id: web::Path<Uuid>,
    payload: web::Json<CreateMoocfiHandoffPayload>,
) -> ControllerResult<HttpResponse> {
    let mut conn = pool.acquire().await?;
    let token = skip_authorize();

    let moocfi = &app_conf.moocfi_configuration;
    if moocfi.handoff_secret.is_none() {
        return token.authorized_ok(HttpResponse::ServiceUnavailable().json(serde_json::json!({
            "message": "Handoffs to mooc.fi are not configured.",
        })));
    }
    // Every code's row names the same student and course, which is all mooc.fi learns from it.
    let Some(completion) = my_moocfi_completion_rows(&mut conn, user.id, *moocfi_completion_id)
        .await?
        .into_iter()
        .next()
    else {
        return Err(controller_err!(NotFound, "Not found.".to_string()));
    };
    // The account's TMC id may have changed since the row was stored, and mooc.fi signs in whoever
    // the stored id names.
    let target =
        models::external_credit_targets::get_by_id(&mut conn, completion.external_credit_target_id)
            .await?;
    if user.upstream_id() != Some(completion.moocfi_user_upstream_id) || target.enabled_at.is_none()
    {
        return Err(controller_err!(NotFound, "Not found.".to_string()));
    }
    let client_ip = crate::domain::rate_limit_middleware_builder::request_client_ip(&request)
        .ok_or_else(|| {
            controller_err!(BadRequest, "Could not tell your IP address.".to_string())
        })?;
    let handoff_token = models::library::oauth::tokens::generate_access_token();
    models::moocfi_outbound_handoffs::insert(
        &mut conn,
        &Sha256::digest(handoff_token.as_bytes()),
        completion.id,
        payload.destination,
        &headless_lms_base::jwt::client_ip_hash(client_ip, &jwt_key),
        MOOCFI_HANDOFF_LIFETIME,
    )
    .await?;

    let mut redirect_url = moocfi
        .localized_frontend_url(payload.ui_language.as_deref())
        .and_then(|url| Ok(url.join("credit-registration-handoff/")?))
        .map_err(|error| {
            ControllerError::new(
                ControllerErrorType::InternalServerError,
                "Invalid MOOCFI_FRONTEND_URL".to_string(),
                Some(error),
            )
        })?;
    redirect_url.set_fragment(Some(&format!("token={handoff_token}")));
    info!(outcome = "minted", "Minted a handoff to mooc.fi");

    token.authorized_ok(HttpResponse::Ok().json(MoocfiHandoff {
        redirect_url: redirect_url.to_string(),
    }))
}

/// The caller's own mooc.fi completion; someone else's is a not-found.
async fn my_external_completion(
    conn: &mut PgConnection,
    user_id: Uuid,
    external_completion_id: Uuid,
) -> Result<models::external_completions::ExternalCompletion, ControllerError> {
    let completion = models::external_completions::get_by_id(conn, external_completion_id).await?;
    if completion.user_id != user_id {
        return Err(controller_err!(NotFound, "Not found.".to_string()));
    }
    Ok(completion)
}

/**
POST `/api/v0/main-frontend/credit-registrations/my/by-course-module/{course_module_id}/enrolment-page-visit`
- The caller opened the registration page after completing, and it is showing them how to enrol.

Moves a waiting registration onto the schedule for students who have looked, or restarts that
schedule at most once a day. Recorded against the completion too, so a visit before there is a
registration, or before a student number is linked, still counts once there is; an unlinked
caller's visit also makes the course code's enrolment list due sooner. Idempotent enough to call on
every page load; the page sends it once per load.
*/
#[instrument(skip_all, fields(course_module_id = ?course_module_id))]
#[utoipa::path(
    post,
    path = "/my/by-course-module/{course_module_id}/enrolment-page-visit",
    operation_id = "recordMyEnrolmentPageVisit",
    tag = "credit-registrations",
    params(("course_module_id" = Uuid, Path, description = "Course module id")),
    responses(
        (status = 200, description = "The visit is recorded"),
        (status = 404, description = "No completion on the push path for this module")
    )
)]
pub async fn record_my_enrolment_page_visit(
    user: AuthUser,
    pool: web::Data<PgPool>,
    course_module_id: web::Path<Uuid>,
) -> ControllerResult<web::Json<()>> {
    let mut conn = pool.acquire().await?;
    let token = skip_authorize();

    let current = build_my_enrolment_route(
        &mut conn,
        user.id,
        SubjectRef::CourseModule(*course_module_id),
    )
    .await?;
    record_enrolment_page_visit_for(&mut conn, current).await?;

    token.authorized_ok(web::Json(()))
}

/**
GET `/api/v0/main-frontend/credit-registrations/my/by-moocfi-completion/{moocfi_completion_id}` - The
caller's registration of one mooc.fi completion under each course code courses registers it under,
with their enrolment answers.
*/
#[instrument(skip_all, fields(moocfi_completion_id = ?moocfi_completion_id))]
#[utoipa::path(
    get,
    path = "/my/by-moocfi-completion/{moocfi_completion_id}",
    operation_id = "getMyMoocfiCompletionRegistration",
    tag = "credit-registrations",
    params(("moocfi_completion_id" = Uuid, Path, description = "mooc.fi completion id")),
    responses(
        (status = 200, description = "The caller's registration of the mooc.fi completion", body = MyMoocfiCompletionRegistration),
        (status = 404, description = "No mooc.fi completion of the caller's that courses registers")
    )
)]
pub async fn get_my_moocfi_completion_registration(
    user: AuthUser,
    pool: web::Data<PgPool>,
    moocfi_completion_id: web::Path<Uuid>,
) -> ControllerResult<web::Json<MyMoocfiCompletionRegistration>> {
    let mut conn = pool.acquire().await?;
    let token = skip_authorize();
    let moocfi_completion_id = moocfi_completion_id.into_inner();

    let mut codes = Vec::new();
    let mut earlier_attempts = Vec::new();
    for row in my_registering_moocfi_rows(&mut conn, user.id, moocfi_completion_id).await? {
        let subject = SubjectRef::ExternalCompletion(row.id);
        let registration =
            build_my_credit_registration_for_subject(&mut conn, user.id, subject).await?;
        let has_standing_verdict = registration
            .as_ref()
            .is_some_and(|found| found.registration.enrolment_verdict.is_some());
        let current = build_my_enrolment_route_with_verdict(
            &mut conn,
            user.id,
            subject,
            Some(has_standing_verdict),
        )
        .await?;
        codes.push(MyMoocfiCodeRegistration {
            external_completion_id: row.id,
            registration: registration.map(|found| {
                earlier_attempts.extend(found.earlier_attempts);
                found.registration
            }),
            enrolment_route: current.answer,
        });
    }
    let answered = codes
        .iter()
        .find(|code| code.enrolment_route.can_change)
        .or(codes.first())
        .ok_or_else(|| controller_err!(NotFound, "Not found.".to_string()))?;
    let registration = codes
        .iter()
        .find_map(|code| {
            code.registration
                .as_ref()
                .filter(|registration| registration.linking_email.is_some())
        })
        .or(answered.registration.as_ref())
        .cloned();
    let enrolment_route = answered.enrolment_route.clone();
    let notices = notices_for(
        &mut conn,
        codes.iter().filter_map(|code| code.registration.as_ref()),
    )
    .await?;

    token.authorized_ok(web::Json(MyMoocfiCompletionRegistration {
        moocfi_completion_id,
        registration,
        enrolment_route,
        codes,
        earlier_attempts,
        notices,
    }))
}

/**
PUT `/api/v0/main-frontend/credit-registrations/my/by-moocfi-completion/{moocfi_completion_id}/enrolment-route`
- [`set_my_enrolment_route`] for a mooc.fi completion, under every code whose answers can still
change.
*/
#[instrument(skip_all, fields(moocfi_completion_id = ?moocfi_completion_id))]
#[utoipa::path(
    put,
    path = "/my/by-moocfi-completion/{moocfi_completion_id}/enrolment-route",
    operation_id = "setMyMoocfiCompletionEnrolmentRoute",
    tag = "credit-registrations",
    params(("moocfi_completion_id" = Uuid, Path, description = "mooc.fi completion id")),
    request_body = SetEnrolmentRoutePayload,
    responses(
        (status = 200, description = "The answers are stored"),
        (status = 404, description = "No mooc.fi completion of the caller's that courses registers")
    )
)]
pub async fn set_my_moocfi_completion_enrolment_route(
    user: AuthUser,
    pool: web::Data<PgPool>,
    moocfi_completion_id: web::Path<Uuid>,
    payload: web::Json<SetEnrolmentRoutePayload>,
) -> ControllerResult<web::Json<()>> {
    let mut conn = pool.acquire().await?;
    let token = skip_authorize();
    change_moocfi_completion_answers(
        &mut conn,
        user.id,
        *moocfi_completion_id,
        AnswerChange::Set(&payload),
    )
    .await?;
    token.authorized_ok(web::Json(()))
}

/**
POST `/api/v0/main-frontend/credit-registrations/my/by-moocfi-completion/{moocfi_completion_id}/enrolment-route/confirm`
- [`confirm_my_enrolment`] for a mooc.fi completion.
*/
#[instrument(skip_all, fields(moocfi_completion_id = ?moocfi_completion_id))]
#[utoipa::path(
    post,
    path = "/my/by-moocfi-completion/{moocfi_completion_id}/enrolment-route/confirm",
    operation_id = "confirmMyMoocfiCompletionEnrolment",
    tag = "credit-registrations",
    params(("moocfi_completion_id" = Uuid, Path, description = "mooc.fi completion id")),
    responses(
        (status = 200, description = "The answer is stored"),
        (status = 404, description = "No mooc.fi completion of the caller's that courses registers")
    )
)]
pub async fn confirm_my_moocfi_completion_enrolment(
    user: AuthUser,
    pool: web::Data<PgPool>,
    moocfi_completion_id: web::Path<Uuid>,
) -> ControllerResult<web::Json<()>> {
    let mut conn = pool.acquire().await?;
    let token = skip_authorize();
    change_moocfi_completion_answers(
        &mut conn,
        user.id,
        *moocfi_completion_id,
        AnswerChange::ConfirmEnrolment,
    )
    .await?;
    token.authorized_ok(web::Json(()))
}

/**
DELETE `/api/v0/main-frontend/credit-registrations/my/by-moocfi-completion/{moocfi_completion_id}/enrolment-route/confirm`
- [`withdraw_my_enrolment_confirmation`] for a mooc.fi completion.
*/
#[instrument(skip_all, fields(moocfi_completion_id = ?moocfi_completion_id))]
#[utoipa::path(
    delete,
    path = "/my/by-moocfi-completion/{moocfi_completion_id}/enrolment-route/confirm",
    operation_id = "withdrawMyMoocfiCompletionEnrolmentConfirmation",
    tag = "credit-registrations",
    params(("moocfi_completion_id" = Uuid, Path, description = "mooc.fi completion id")),
    responses(
        (status = 200, description = "The answer is stored"),
        (status = 404, description = "No mooc.fi completion of the caller's that courses registers")
    )
)]
pub async fn withdraw_my_moocfi_completion_enrolment_confirmation(
    user: AuthUser,
    pool: web::Data<PgPool>,
    moocfi_completion_id: web::Path<Uuid>,
) -> ControllerResult<web::Json<()>> {
    let mut conn = pool.acquire().await?;
    let token = skip_authorize();
    change_moocfi_completion_answers(
        &mut conn,
        user.id,
        *moocfi_completion_id,
        AnswerChange::WithdrawEnrolmentConfirmation,
    )
    .await?;
    token.authorized_ok(web::Json(()))
}

/**
POST `/api/v0/main-frontend/credit-registrations/my/by-moocfi-completion/{moocfi_completion_id}/enrolment-route/certificate-choice`
- [`choose_my_certificate`] for a mooc.fi completion.
*/
#[instrument(skip_all, fields(moocfi_completion_id = ?moocfi_completion_id))]
#[utoipa::path(
    post,
    path = "/my/by-moocfi-completion/{moocfi_completion_id}/enrolment-route/certificate-choice",
    operation_id = "chooseMyMoocfiCompletionCertificate",
    tag = "credit-registrations",
    params(("moocfi_completion_id" = Uuid, Path, description = "mooc.fi completion id")),
    responses(
        (status = 200, description = "The answer is stored"),
        (status = 404, description = "No mooc.fi completion of the caller's that courses registers")
    )
)]
pub async fn choose_my_moocfi_completion_certificate(
    user: AuthUser,
    pool: web::Data<PgPool>,
    moocfi_completion_id: web::Path<Uuid>,
) -> ControllerResult<web::Json<()>> {
    let mut conn = pool.acquire().await?;
    let token = skip_authorize();
    change_moocfi_completion_answers(
        &mut conn,
        user.id,
        *moocfi_completion_id,
        AnswerChange::ChooseCertificate,
    )
    .await?;
    token.authorized_ok(web::Json(()))
}

/**
DELETE `/api/v0/main-frontend/credit-registrations/my/by-moocfi-completion/{moocfi_completion_id}/enrolment-route/certificate-choice`
- [`withdraw_my_certificate_choice`] for a mooc.fi completion.
*/
#[instrument(skip_all, fields(moocfi_completion_id = ?moocfi_completion_id))]
#[utoipa::path(
    delete,
    path = "/my/by-moocfi-completion/{moocfi_completion_id}/enrolment-route/certificate-choice",
    operation_id = "withdrawMyMoocfiCompletionCertificateChoice",
    tag = "credit-registrations",
    params(("moocfi_completion_id" = Uuid, Path, description = "mooc.fi completion id")),
    responses(
        (status = 200, description = "The answer is stored"),
        (status = 404, description = "No mooc.fi completion of the caller's that courses registers")
    )
)]
pub async fn withdraw_my_moocfi_completion_certificate_choice(
    user: AuthUser,
    pool: web::Data<PgPool>,
    moocfi_completion_id: web::Path<Uuid>,
) -> ControllerResult<web::Json<()>> {
    let mut conn = pool.acquire().await?;
    let token = skip_authorize();
    change_moocfi_completion_answers(
        &mut conn,
        user.id,
        *moocfi_completion_id,
        AnswerChange::WithdrawCertificateChoice,
    )
    .await?;
    token.authorized_ok(web::Json(()))
}

/**
POST `/api/v0/main-frontend/credit-registrations/my/by-moocfi-completion/{moocfi_completion_id}/enrolment-page-visit`
- [`record_my_enrolment_page_visit`] for a mooc.fi completion, under every code whose enrolment
has not been found.
*/
#[instrument(skip_all, fields(moocfi_completion_id = ?moocfi_completion_id))]
#[utoipa::path(
    post,
    path = "/my/by-moocfi-completion/{moocfi_completion_id}/enrolment-page-visit",
    operation_id = "recordMyMoocfiCompletionEnrolmentPageVisit",
    tag = "credit-registrations",
    params(("moocfi_completion_id" = Uuid, Path, description = "mooc.fi completion id")),
    responses(
        (status = 200, description = "The visit is recorded"),
        (status = 404, description = "No mooc.fi completion of the caller's that courses registers")
    )
)]
pub async fn record_my_moocfi_completion_enrolment_page_visit(
    user: AuthUser,
    pool: web::Data<PgPool>,
    moocfi_completion_id: web::Path<Uuid>,
) -> ControllerResult<web::Json<()>> {
    let mut conn = pool.acquire().await?;
    let token = skip_authorize();
    let mut tx = conn.begin().await?;
    for current in changeable_moocfi_answers(&mut tx, user.id, *moocfi_completion_id).await? {
        record_enrolment_page_visit_for(&mut tx, current).await?;
    }
    tx.commit().await?;
    token.authorized_ok(web::Json(()))
}

pub fn _add_routes(cfg: &mut ServiceConfig) {
    cfg.route("/my", web::get().to(get_my_credit_registrations))
        .route(
            "/my/likely-ignoring-linking-emails",
            web::get().to(get_my_likely_ignoring_linking_emails),
        )
        .route("/settings", web::get().to(get_credit_registration_settings))
        .route(
            "/my/student-number",
            web::get().to(get_my_verified_student_number),
        )
        .route(
            "/my/student-number",
            web::delete().to(unlink_my_student_number),
        )
        .route(
            "/my/by-course-module/{course_module_id}",
            web::get().to(get_my_credit_registration_for_course_module),
        )
        .service(
            web::resource("/my/by-course-module/{course_module_id}/enrolment-route")
                .route(web::get().to(get_my_enrolment_route))
                .route(web::put().to(set_my_enrolment_route)),
        )
        .service(
            web::resource("/my/by-course-module/{course_module_id}/enrolment-route/confirm")
                .wrap(
                    RateLimit::new(RateLimitConfig {
                        per_minute: Some(5),
                        per_hour: Some(30),
                        ..Default::default()
                    })
                    .keyed_by(RateLimitKey::User),
                )
                .route(web::post().to(confirm_my_enrolment))
                .route(web::delete().to(withdraw_my_enrolment_confirmation)),
        )
        .service(
            web::resource(
                "/my/by-course-module/{course_module_id}/enrolment-route/certificate-choice",
            )
            .wrap(
                RateLimit::new(RateLimitConfig {
                    per_minute: Some(5),
                    per_hour: Some(30),
                    ..Default::default()
                })
                .keyed_by(RateLimitKey::User),
            )
            .route(web::post().to(choose_my_certificate))
            .route(web::delete().to(withdraw_my_certificate_choice)),
        )
        .service(
            web::resource("/my/by-course-module/{course_module_id}/credit-justification")
                .route(web::put().to(set_my_credit_justification)),
        )
        .service(
            web::resource("/my/by-course-module/{course_module_id}/enrolment-page-visit")
                .wrap(
                    RateLimit::new(RateLimitConfig {
                        per_minute: Some(10),
                        per_hour: Some(60),
                        ..Default::default()
                    })
                    .keyed_by(RateLimitKey::User),
                )
                .route(web::post().to(record_my_enrolment_page_visit)),
        )
        .route(
            "/my/by-moocfi-completion/{moocfi_completion_id}",
            web::get().to(get_my_moocfi_completion_registration),
        )
        .service(
            web::resource("/my/by-moocfi-completion/{moocfi_completion_id}/enrolment-route")
                .route(web::put().to(set_my_moocfi_completion_enrolment_route)),
        )
        .service(
            web::resource(
                "/my/by-moocfi-completion/{moocfi_completion_id}/enrolment-route/confirm",
            )
            .wrap(
                RateLimit::new(RateLimitConfig {
                    per_minute: Some(5),
                    per_hour: Some(30),
                    ..Default::default()
                })
                .keyed_by(RateLimitKey::User),
            )
            .route(web::post().to(confirm_my_moocfi_completion_enrolment))
            .route(web::delete().to(withdraw_my_moocfi_completion_enrolment_confirmation)),
        )
        .service(
            web::resource(
                "/my/by-moocfi-completion/{moocfi_completion_id}/enrolment-route/certificate-choice",
            )
            .wrap(
                RateLimit::new(RateLimitConfig {
                    per_minute: Some(5),
                    per_hour: Some(30),
                    ..Default::default()
                })
                .keyed_by(RateLimitKey::User),
            )
            .route(web::post().to(choose_my_moocfi_completion_certificate))
            .route(web::delete().to(withdraw_my_moocfi_completion_certificate_choice)),
        )
        .service(
            web::resource(
                "/my/by-moocfi-completion/{moocfi_completion_id}/enrolment-page-visit",
            )
            .wrap(
                RateLimit::new(RateLimitConfig {
                    per_minute: Some(10),
                    per_hour: Some(60),
                    ..Default::default()
                })
                .keyed_by(RateLimitKey::User),
            )
            .route(web::post().to(record_my_moocfi_completion_enrolment_page_visit)),
        )
        .service(
            web::resource(
                "/my/by-moocfi-completion/{moocfi_completion_id}/credit-justification",
            )
            .route(web::put().to(set_my_moocfi_completion_credit_justification)),
        )
        .service(
            web::resource("/my/by-moocfi-completion/{moocfi_completion_id}/moocfi-handoff")
                .wrap(
                    RateLimit::new(RateLimitConfig {
                        per_minute: Some(10),
                        per_hour: Some(60),
                        ..Default::default()
                    })
                    .keyed_by(RateLimitKey::User),
                )
                .route(web::post().to(create_my_moocfi_handoff)),
        )
        .route(
            "/my/enrolment-banners/by-course/{course_id}",
            web::get().to(get_my_credit_registration_enrolment_banners),
        )
        // `.route(web::post())`, never `.to()`: a resource's default route answers every method, so
        // these mutations would run on a GET a link can trigger with the visitor's session cookie.
        .service(
            web::resource("/my/{id}/recheck-enrolment")
                .wrap(
                    RateLimit::new(RateLimitConfig {
                        per_minute: Some(5),
                        per_hour: Some(30),
                        ..Default::default()
                    })
                    .keyed_by(RateLimitKey::User),
                )
                .route(web::post().to(request_credit_registration_enrolment_recheck)),
        )
        .service(
            web::resource("/my/{id}/dismiss-enrolment-banner")
                .route(web::post().to(dismiss_credit_registration_enrolment_banner)),
        )
        .route(
            "/student-number-verifications/preview",
            web::post().to(preview_student_number_verification_token),
        )
        .service(
            web::resource("/student-number-verifications/claim")
                .wrap(RateLimit::new(RateLimitConfig {
                    per_minute: Some(10),
                    per_hour: Some(60),
                    ..Default::default()
                }))
                .route(web::post().to(claim_student_number_verification_token)),
        );
}
