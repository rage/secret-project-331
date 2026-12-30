/*!
Handlers for HTTP requests to `/api/v0/main-frontend/course-credit-registrations`.

Teachers see the unmasked student number, but recipient addresses are masked to their domain and
nothing here can override a rate cap. Of the study registry's error text, only Sisu's rejection
reasons are returned, and a reason we do not recognize comes in Sisu's words after `scrub_text`.

Every handler with a student in it authorizes on `ViewAndManageCreditRegistrations`, which an
assistant does not hold: `ViewUserProgressOrDetails` and `Edit` would both let a course's assistants —
often students on the same programme — list and export every classmate's national study registry
identity. The one exception is the module configuration, which names no student.

Every mutating handler writes exactly one `credit_registration_admin_actions` row with
`actor_role = 'course_teacher'`, in the transaction that has the effect.
*/

mod actions;
mod enrolment_recheck;
mod export;
mod retry;

use headless_lms_models::course_modules::CourseModuleCreditRegistrationConfig;
use headless_lms_models::credit_registration_account_linking_emails::LinkingMailSource;
use headless_lms_models::credit_registration_admin_actions::{
    COURSE_TEACHER_ROLE, CreditRegistrationAdminAction, CreditRegistrationAdminActionTarget,
    NewCreditRegistrationAdminAction,
};
use headless_lms_models::credit_registration_events::{
    CreditRegistrationEventKind, NotImprovedAttainment,
};
use headless_lms_models::credit_registration_verdicts::{
    self, CreditRegistrationVerdictKind, StandingVerdictNotice,
};
use headless_lms_models::credit_registrations::{
    CourseModuleStateCount, CreditRegistrationErrorCode, CreditRegistrationState,
    ResubmissionRefusal, ResubmissionStrictness, TeacherCreditRegistration,
    TeacherCreditRegistrationFilters,
};
use headless_lms_models::email_deliveries::{EmailSendStatus, EmailSendStatusReport};
use headless_lms_models::library::credit_registration::account_linking::MAX_LINKING_MAILS_PER_PERSON_AND_COURSE;
use headless_lms_models::library::credit_registration::sisu_rejection::SisuRejectionReason;
use headless_lms_models::library::credit_registration::student_notifications;
use headless_lms_models::library::credit_registration::{
    PendingPreconditions, StudentFacingCreditRegistrationStatus,
};
use headless_lms_models::sisu_catalog_findings::{self, ModuleSisuSetupProblems};
use headless_lms_models::verified_student_numbers::StudentNumberVerificationMethod;
use headless_lms_models::{
    credit_registration_account_linking_emails::{self, CreditRegistrationAccountLinkingEmail},
    verified_student_numbers,
};
use headless_lms_utils::secret_string::expose_option;
use secrecy::{ExposeSecret, SecretString};
use std::collections::{HashMap, HashSet};
use utoipa::{OpenApi, ToSchema};

use crate::domain::credit_registration::linking_mail_resend::{
    ResendOutcome, ensure_resend_possible,
};
use crate::prelude::*;
use headless_lms_base::config::ApplicationConfiguration;
use headless_lms_credit_registration::account_linking::{
    ManualActionContext, ResendAttempt, resend_linking_mail_for_target,
};
use headless_lms_utils::services::suotar::SuotarClient;

use crate::domain::credit_registration::enrolment_recheck::can_request_enrolment_recheck;
use crate::domain::credit_registration::mail_status::{NotificationEmailStatus, mask_email};

/// Every handler here that names a student gates on this; see the module doc for why
/// `ViewAndManageCreditRegistrations` and not a broader course permission.
pub(crate) async fn authorize_credit_registration_teacher(
    conn: &mut PgConnection,
    user_id: Uuid,
    course_id: Uuid,
) -> Result<crate::domain::authorization::AuthorizationToken, ControllerError> {
    authorize(
        conn,
        Act::ViewAndManageCreditRegistrations,
        Some(user_id),
        Res::Course(course_id),
    )
    .await
    .map_err(Into::into)
}

/// A fat-finger guard on top of the per-person caps, which this endpoint cannot relax.
const MAX_TEACHER_RESENDS_PER_HOUR: i64 = 20;

/// Marks the resend's study registry call in the call log as a manual action, not worker traffic.
const RESEND_CALLER: &str = "teacher-resend";

/// The by-user-ids lookup is bounded by what the caller names rather than by a page, so the payload
/// itself has to be bounded. Comfortably above the students tab's page size.
const MAX_USER_IDS_PER_REQUEST: usize = 500;

/// `MAX_USER_IDS_PER_REQUEST` * a generous per-student attempt count would allow a ~25,000-row join
/// per request; this is the real ceiling. A course with this many attempts across the named students
/// needs a narrower request, not a bigger response.
const MAX_ROWS_PER_REQUEST: i64 = 2_000;

#[derive(OpenApi)]
#[openapi(paths(
    get_course_credit_registration_module_configs,
    get_course_sisu_setup_problems,
    get_course_credit_registration_summary,
    get_course_credit_registrations_for_users,
    get_course_credit_registrations,
    get_credit_registration_details,
    resend_course_credit_registration_linking_email,
    retry::retry_credit_registration,
    retry::retry_failed_credit_registrations_for_course,
    enrolment_recheck::recheck_credit_registration_enrolment,
    actions::get_course_credit_registration_actions,
    export::export_course_credit_registrations
))]
pub(crate) struct MainFrontendCourseCreditRegistrationsApiDoc;

/// What we can honestly say about a linking mail: our send status and the address's domain.
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct TeacherLinkingEmailStatus {
    pub email_send_status: EmailSendStatus,
    pub sent_at: Option<DateTime<Utc>>,
    pub last_attempt_at: Option<DateTime<Utc>>,
    pub retry_count: i32,
    pub next_retry_at: Option<DateTime<Utc>>,
    pub emailed_to_masked: String,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct CourseCreditRegistration {
    pub id: Uuid,
    pub user_id: Uuid,
    pub first_name: Option<String>,
    pub last_name: Option<String>,
    pub email: Option<String>,
    pub course_id: Uuid,
    pub course_module_id: Uuid,
    pub course_module_name: Option<String>,
    pub course_instance_id: Uuid,
    pub course_module_completion_id: Uuid,
    pub completion_date: DateTime<Utc>,
    pub state: CreditRegistrationState,
    pub state_entered_at: DateTime<Utc>,
    /// The same collapsed stage the student is shown, so both audiences read one classification.
    pub student_facing_status: StudentFacingCreditRegistrationStatus,
    pub error_code: Option<CreditRegistrationErrorCode>,
    /// What Sisu objected to, when `error_code` is `sisu_validation_failed`; empty otherwise.
    pub sisu_rejection_reasons: Vec<SisuRejectionReason>,
    pub needs_admin_attention: bool,
    pub next_attempt_at: DateTime<Utc>,
    pub registered_at: Option<DateTime<Utc>>,
    pub sisu_attainment_id: Option<String>,
    /// Registered on an attainment other than a course unit attainment, because the course's Sisu
    /// setup ends there.
    pub is_partial_attainment: bool,
    pub grade_id: Option<String>,
    pub credits: Option<f32>,
    pub attempt_number: i32,
    pub superseded: bool,
    /// Why a teacher's retry would refuse this row, or `null` if it would put it back on the
    /// pipeline: what the row's retry control renders from.
    pub resubmission_refusal: Option<ResubmissionRefusal>,
    /// Whether the row's "check enrolment again" action is available now; it shares the student's
    /// button's allowance.
    pub can_request_enrolment_recheck: bool,
    /// In full: a masked number cannot be checked against a student card.
    pub student_number: Option<String>,
    pub student_number_verified_at: Option<DateTime<Utc>>,
    /// `admin_manual` means support established the link rather than the student proving it.
    pub student_number_verified_via: Option<StudentNumberVerificationMethod>,
    pub enrolment_realisation_name: Option<String>,
    /// Only where we can join the account to a Sisu person, which needs a link past or present.
    pub linking_email: Option<TeacherLinkingEmailStatus>,
    /// The terminal-state mail this row's status has, if one has been queued. Same derivation the
    /// student sees, so a teacher answering "did they hear from you" cannot be told something else.
    pub notification_email: Option<NotificationEmailStatus>,
    /// Support checked Sisu by hand after the student's "I have enrolled" and found no
    /// enrollment, or one on the wrong course. Gone once the student presses again.
    pub enrolment_verdict: Option<TeacherEnrolmentVerdict>,
    /// Canceled by support because the credits are handled another way.
    pub is_handled_another_way: bool,
}

/// What support found when checking the student's Sisu enrollment by hand.
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct TeacherEnrolmentVerdict {
    pub kind: CreditRegistrationVerdictKind,
    pub checked_at: DateTime<Utc>,
    /// To the student, as written.
    pub message: Option<String>,
    pub wrong_course: Option<String>,
}

impl From<StandingVerdictNotice> for TeacherEnrolmentVerdict {
    fn from(verdict: StandingVerdictNotice) -> Self {
        Self {
            kind: verdict.kind,
            checked_at: verdict.created_at,
            message: verdict.message,
            wrong_course: verdict.wrong_course,
        }
    }
}

/// One module's live registrations, split so a teacher can add the columns up.
///
/// `registered_count`, `in_progress_count`, `waiting_on_student_count`, `failed_count` and
/// `not_registering_count` partition `registration_count`: every live row falls in exactly one, and
/// each is the same classification the row's own badge shows. `needs_admin_attention_count` is not
/// one of them — it cuts across all five — so it is never added to them.
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct CourseCreditRegistrationModuleSummary {
    pub course_module_id: Uuid,
    pub course_module_name: Option<String>,
    pub paused: bool,
    /// Live registrations of this module, replaced attempts excluded. Registrations, not
    /// completions: one per student per module, and a regrade replaces rather than adds.
    pub registration_count: i64,
    /// The credit exists in the study registry, whoever put it there.
    pub registered_count: i64,
    /// The pipeline is working on it and nobody has to do anything.
    pub in_progress_count: i64,
    /// Waiting for the student: their completion, their student number or their enrolment.
    pub waiting_on_student_count: i64,
    pub failed_count: i64,
    /// Blocked, cancelled or held until the course's settings are fixed: nothing is moving.
    pub not_registering_count: i64,
    /// Rows the pipeline handed to support. Nothing for a teacher to do; shown so a module's
    /// failures do not read as unattended.
    pub needs_admin_attention_count: i64,
}

/// The teacher-facing credit registration overview of one course. Both student-number totals are
/// zero unless some module of the course registers credits.
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct CourseCreditRegistrationSummary {
    pub modules: Vec<CourseCreditRegistrationModuleSummary>,
    /// Course-wide, whatever the per-module counts were narrowed to: enrolled students we hold no
    /// student number for.
    pub unlinked_enrolled_student_count: i64,
    /// Of the unlinked enrolled students, the ones whose linking mail we never managed to hand over.
    pub linking_emails_failed_to_send_count: i64,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct CourseCreditRegistrationsPage {
    pub data: Vec<CourseCreditRegistration>,
    pub total_pages: u32,
}

/// Body for the students-tab batch: the users of the current identity-list page.
#[derive(Debug, Deserialize, ToSchema)]
pub struct CourseCreditRegistrationUserIdsPayload {
    pub user_ids: Vec<Uuid>,
    pub course_instance_id: Option<Uuid>,
}

#[derive(Debug, Deserialize)]
pub struct GetCourseCreditRegistrationsQuery {
    page: Option<u32>,
    limit: Option<u32>,
    search: Option<SecretString>,
    state: Option<CreditRegistrationState>,
    status: Option<Vec<StudentFacingCreditRegistrationStatus>>,
    course_instance_id: Option<Uuid>,
}

/// One event of the item timeline, without the stored request and response bodies: those are the
/// admin dashboard's, and the study registry's own wording is never rendered.
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct CourseCreditRegistrationEvent {
    pub id: Uuid,
    pub created_at: DateTime<Utc>,
    pub kind: CreditRegistrationEventKind,
    pub from_state: Option<CreditRegistrationState>,
    pub to_state: Option<CreditRegistrationState>,
    pub error_code: Option<CreditRegistrationErrorCode>,
    /// Our own wording, written by the pipeline or by whoever acted.
    pub message: Option<String>,
    pub actor_user_id: Option<Uuid>,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct CreditRegistrationDetails {
    pub course_id: Uuid,
    pub course_name: String,
    pub registration: CourseCreditRegistration,
    /// Every attempt for the same completion, newest first, this one included.
    pub attempts: Vec<CourseCreditRegistration>,
    pub events: Vec<CourseCreditRegistrationEvent>,
    /// The grade the registry already held, for a row it declined as no improvement. The
    /// registration's own grade is what we sent.
    pub not_improved_attainment: Option<NotImprovedAttainment>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ResendLinkingEmailPayload {
    /// One of the two names the person; `user_id` only resolves for an account that has held a number.
    pub user_id: Option<Uuid>,
    #[schema(value_type = Option<String>)]
    pub student_number: Option<SecretString>,
    pub reason: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct ResendLinkingEmailResult {
    pub outcome: ResendOutcome,
    /// The latest mail for this person and course after the attempt, whatever the outcome.
    pub linking_email: Option<TeacherLinkingEmailStatus>,
    pub mails_sent_for_this_course: i64,
    pub max_mails_per_person_and_course: i64,
}

/**
GET `/api/v0/main-frontend/course-credit-registrations/courses/{course_id}/module-configs` - The
course's per-module credit registration configuration.
*/
#[instrument(skip_all, fields(course_id = ?course_id))]
#[utoipa::path(
    get,
    path = "/courses/{course_id}/module-configs",
    operation_id = "getCourseCreditRegistrationModuleConfigs",
    tag = "course-credit-registrations",
    params(("course_id" = Uuid, Path, description = "Course id")),
    responses(
        (status = 200, description = "Every module of the course with its Suotar configuration", body = Vec<CourseModuleCreditRegistrationConfig>)
    )
)]
pub async fn get_course_credit_registration_module_configs(
    user: AuthUser,
    pool: web::Data<PgPool>,
    course_id: web::Path<Uuid>,
) -> ControllerResult<web::Json<Vec<CourseModuleCreditRegistrationConfig>>> {
    let mut conn = pool.acquire().await?;
    let token = authorize(
        &mut conn,
        Act::ViewInternalCourseStructure,
        Some(user.id),
        Res::Course(*course_id),
    )
    .await?;

    let modules =
        models::course_modules::get_credit_registration_configs_by_course_id(&mut conn, *course_id)
            .await?;
    token.authorized_ok(web::Json(modules))
}

/**
GET `/api/v0/main-frontend/course-credit-registrations/courses/{course_id}/sisu-setup-problems` -
The confirmed problems the Sisu catalog checks found with the course's module codes. Modules
without one are left out. Empty for anyone who does not administrate credit registrations, since
the checks are not yet proven against real Sisu data.
*/
#[instrument(skip_all, fields(course_id = ?course_id))]
#[utoipa::path(
    get,
    path = "/courses/{course_id}/sisu-setup-problems",
    operation_id = "getCourseSisuSetupProblems",
    tag = "course-credit-registrations",
    params(("course_id" = Uuid, Path, description = "Course id")),
    responses(
        (status = 200, description = "Problems per module", body = Vec<ModuleSisuSetupProblems>)
    )
)]
pub async fn get_course_sisu_setup_problems(
    user: AuthUser,
    pool: web::Data<PgPool>,
    course_id: web::Path<Uuid>,
) -> ControllerResult<web::Json<Vec<ModuleSisuSetupProblems>>> {
    let mut conn = pool.acquire().await?;
    let token = authorize(
        &mut conn,
        Act::ViewInternalCourseStructure,
        Some(user.id),
        Res::Course(*course_id),
    )
    .await?;

    let user_roles = models::roles::get_roles(&mut conn, user.id).await?;
    let is_credit_registration_admin = crate::domain::authorization::is_permitted(
        &mut conn,
        Act::AdministrateCreditRegistrations,
        Res::GlobalPermissions,
        &user_roles,
    )
    .await?;
    let problems = if is_credit_registration_admin {
        sisu_catalog_findings::get_setup_problems_for_course_modules(&mut conn, *course_id).await?
    } else {
        Vec::new()
    };
    token.authorized_ok(web::Json(problems))
}

/// One count group's stage, the same classification the group's own rows carry.
pub(crate) fn stage_of(group: &CourseModuleStateCount) -> StudentFacingCreditRegistrationStatus {
    StudentFacingCreditRegistrationStatus::of(
        group.state,
        PendingPreconditions {
            completion_eligible: group.completion_eligible,
            has_verified_student_number: group.has_verified_student_number,
            course_code_allowed: group.course_code_allowed,
        },
        group.enrolment_resolved,
    )
}

#[derive(Debug, Deserialize)]
pub struct CourseCreditRegistrationSummaryQuery {
    course_instance_id: Option<Uuid>,
}

/**
GET `/api/v0/main-frontend/course-credit-registrations/courses/{course_id}/summary` - Per-module
counts plus the two reasons a student of this course will not get credits.

Course-wide unless `course_instance_id` narrows the per-module counts to one instance. The two
student-number totals are course-wide either way: a student holds one number, not one per instance.
*/
#[instrument(skip_all, fields(course_id = ?course_id))]
#[utoipa::path(
    get,
    path = "/courses/{course_id}/summary",
    operation_id = "getCourseCreditRegistrationSummary",
    tag = "course-credit-registrations",
    params(
        ("course_id" = Uuid, Path, description = "Course id"),
        ("course_instance_id" = Option<Uuid>, Query, description = "Narrows the per-module counts to one instance")
    ),
    responses(
        (status = 200, description = "The course's credit registration summary", body = CourseCreditRegistrationSummary)
    )
)]
pub async fn get_course_credit_registration_summary(
    user: AuthUser,
    pool: web::Data<PgPool>,
    course_id: web::Path<Uuid>,
    query: web::Query<CourseCreditRegistrationSummaryQuery>,
) -> ControllerResult<web::Json<CourseCreditRegistrationSummary>> {
    let mut conn = pool.acquire().await?;
    let token = authorize_credit_registration_teacher(&mut conn, user.id, *course_id).await?;

    let configs: Vec<_> =
        models::course_modules::get_credit_registration_configs_by_course_id(&mut conn, *course_id)
            .await?
            .into_iter()
            .filter(|config| {
                models::course_modules::registers_credits(
                    config.uh_course_code.as_deref(),
                    config.credit_registration_route,
                )
            })
            .collect();
    let on_push_path = !configs.is_empty();
    let module_names: HashMap<Uuid, Option<String>> =
        models::course_modules::get_by_course_id(&mut conn, *course_id)
            .await?
            .into_iter()
            .map(|module| (module.id, module.name))
            .collect();
    let counts = models::credit_registrations::count_by_module_and_state_for_course(
        &mut conn,
        *course_id,
        query.course_instance_id,
    )
    .await?;

    use StudentFacingCreditRegistrationStatus as Stage;
    let modules = configs
        .into_iter()
        .map(|config| {
            let groups: Vec<&CourseModuleStateCount> = counts
                .iter()
                .filter(|group| group.course_module_id == config.course_module_id)
                .collect();
            let mut by_stage: HashMap<Stage, i64> = HashMap::new();
            for group in &groups {
                *by_stage.entry(stage_of(group)).or_default() += group.count;
            }
            let in_stage = |stage: Stage| -> i64 { by_stage.get(&stage).copied().unwrap_or(0) };
            CourseCreditRegistrationModuleSummary {
                course_module_id: config.course_module_id,
                course_module_name: module_names
                    .get(&config.course_module_id)
                    .cloned()
                    .unwrap_or_default(),
                paused: config.credit_registration_paused_at.is_some(),
                registration_count: groups.iter().map(|group| group.count).sum(),
                registered_count: in_stage(Stage::Registered),
                in_progress_count: in_stage(Stage::LookingForEnrolment)
                    + in_stage(Stage::Sending)
                    + in_stage(Stage::WaitingForSisu),
                waiting_on_student_count: in_stage(Stage::WaitingForCompletion)
                    + in_stage(Stage::NeedsStudentNumber)
                    + in_stage(Stage::NeedsEnrolment),
                failed_count: in_stage(Stage::Failed),
                not_registering_count: in_stage(Stage::NotRegistering)
                    + in_stage(Stage::WaitingForCourseSetup),
                needs_admin_attention_count: groups
                    .iter()
                    .map(|group| group.needs_admin_attention_count)
                    .sum(),
            }
        })
        .collect();

    // On a course that registers nothing these would report the whole roster as a backlog.
    let unlinked_enrolled_student_count = if on_push_path {
        verified_student_numbers::count_unlinked_enrolled_students_for_course(&mut conn, *course_id)
            .await?
    } else {
        0
    };
    let linking_emails_failed_to_send_count = if on_push_path {
        count_failed_linking_emails(&mut conn, *course_id).await?
    } else {
        0
    };

    token.authorized_ok(web::Json(CourseCreditRegistrationSummary {
        modules,
        unlinked_enrolled_student_count,
        linking_emails_failed_to_send_count,
    }))
}

/**
POST `/api/v0/main-frontend/course-credit-registrations/courses/{course_id}/by-user-ids` - The
registrations of the named students, for the students tab's current page.
*/
#[instrument(skip_all, fields(course_id = ?course_id))]
#[utoipa::path(
    post,
    path = "/courses/{course_id}/by-user-ids",
    operation_id = "getCourseCreditRegistrationsForUsers",
    tag = "course-credit-registrations",
    params(("course_id" = Uuid, Path, description = "Course id")),
    request_body = CourseCreditRegistrationUserIdsPayload,
    responses(
        (status = 200, description = "The named students' registrations", body = Vec<CourseCreditRegistration>)
    )
)]
pub async fn get_course_credit_registrations_for_users(
    user: AuthUser,
    pool: web::Data<PgPool>,
    course_id: web::Path<Uuid>,
    payload: web::Json<CourseCreditRegistrationUserIdsPayload>,
) -> ControllerResult<web::Json<Vec<CourseCreditRegistration>>> {
    let mut conn = pool.acquire().await?;
    let token = authorize_credit_registration_teacher(&mut conn, user.id, *course_id).await?;

    if payload.user_ids.len() > MAX_USER_IDS_PER_REQUEST {
        return Err(controller_err!(
            BadRequest,
            format!("Name at most {MAX_USER_IDS_PER_REQUEST} students per request.")
        ));
    }
    let rows = models::credit_registrations::get_teacher_facing_by_course_id(
        &mut conn,
        *course_id,
        &TeacherCreditRegistrationFilters {
            user_ids: Some(&payload.user_ids),
            course_instance_id: payload.course_instance_id,
            ..TeacherCreditRegistrationFilters::default()
        },
        // Every attempt of every named student, not a page: the tab renders one cell per student and
        // a student's superseded attempts belong in it. Bounded by the cap above rather than by a
        // page size, which is why the sibling endpoints' `Pagination` does not apply. Queried one row
        // over the real cap so exceeding it is detectable rather than silently truncated.
        MAX_ROWS_PER_REQUEST + 1,
        0,
    )
    .await?;
    if rows.len() as i64 > MAX_ROWS_PER_REQUEST {
        return Err(controller_err!(
            BadRequest,
            format!(
                "This request would return more than {MAX_ROWS_PER_REQUEST} registration rows. Name fewer students per request."
            )
        ));
    }
    let res = build_teacher_registrations(&mut conn, *course_id, rows).await?;

    token.authorized_ok(web::Json(res))
}

/**
GET `/api/v0/main-frontend/course-credit-registrations/courses/{course_id}/list` - A page of the
course's registrations, filtered by state and searched by student name, email or student number.
*/
#[instrument(skip_all, fields(course_id = ?course_id))]
#[utoipa::path(
    get,
    path = "/courses/{course_id}/list",
    operation_id = "getCourseCreditRegistrations",
    tag = "course-credit-registrations",
    params(
        ("course_id" = Uuid, Path, description = "Course id"),
        ("page" = Option<u32>, Query, description = "Page number, from 1"),
        ("limit" = Option<u32>, Query, description = "Rows per page"),
        ("search" = Option<String>, Query, description = "Student name, email or student number"),
        ("state" = Option<CreditRegistrationState>, Query, description = "Ledger state filter"),
        ("status" = Option<Vec<StudentFacingCreditRegistrationStatus>>, Query, description = "Student-facing stage filter; repeat the parameter for several"),
        ("course_instance_id" = Option<Uuid>, Query, description = "Course instance filter")
    ),
    responses(
        (status = 200, description = "A page of the course's registrations", body = CourseCreditRegistrationsPage)
    )
)]
pub async fn get_course_credit_registrations(
    user: AuthUser,
    pool: web::Data<PgPool>,
    course_id: web::Path<Uuid>,
    query: MultiQuery<GetCourseCreditRegistrationsQuery>,
) -> ControllerResult<web::Json<CourseCreditRegistrationsPage>> {
    let mut conn = pool.acquire().await?;
    let token = authorize_credit_registration_teacher(&mut conn, user.id, *course_id).await?;

    let pagination = parse_pagination(query.page, query.limit, 100)?;
    let search = non_empty(expose_option(&query.search));
    let filters = TeacherCreditRegistrationFilters {
        state: query.state,
        stages: query.status.as_deref().unwrap_or_default(),
        search,
        course_instance_id: query.course_instance_id,
        ..TeacherCreditRegistrationFilters::default()
    };
    let total = models::credit_registrations::count_teacher_facing_by_course_id(
        &mut conn, *course_id, &filters,
    )
    .await?;
    let rows = models::credit_registrations::get_teacher_facing_by_course_id(
        &mut conn,
        *course_id,
        &filters,
        pagination.limit(),
        pagination.offset(),
    )
    .await?;
    let data = build_teacher_registrations(&mut conn, *course_id, rows).await?;

    token.authorized_ok(web::Json(CourseCreditRegistrationsPage {
        data,
        total_pages: pagination.total_pages(u32::try_from(total).unwrap_or(u32::MAX)),
    }))
}

/**
GET `/api/v0/main-frontend/course-credit-registrations/registrations/{credit_registration_id}` - One
registration with its timeline and the other attempts for the same completion.

Authorized on the row's own course: a course id from the caller would let a teacher of one course pair
it with a foreign registration id.
*/
#[instrument(skip_all, fields(credit_registration_id = ?credit_registration_id))]
#[utoipa::path(
    get,
    path = "/registrations/{credit_registration_id}",
    operation_id = "getCreditRegistrationDetails",
    tag = "course-credit-registrations",
    params(("credit_registration_id" = Uuid, Path, description = "Credit registration id")),
    responses(
        (status = 200, description = "The registration with its timeline", body = CreditRegistrationDetails),
        (status = 404, description = "No such registration")
    )
)]
pub async fn get_credit_registration_details(
    user: AuthUser,
    pool: web::Data<PgPool>,
    credit_registration_id: web::Path<Uuid>,
) -> ControllerResult<web::Json<CreditRegistrationDetails>> {
    let mut conn = pool.acquire().await?;
    let row =
        models::credit_registrations::get_teacher_facing_by_id(&mut conn, *credit_registration_id)
            .await?
            .ok_or_else(|| controller_err!(NotFound, "Not found.".to_string()))?;
    let token = authorize_credit_registration_teacher(&mut conn, user.id, row.course_id).await?;

    let course = models::courses::get_course(&mut conn, row.course_id).await?;
    let registration_id = row.id;
    let attempt_rows =
        models::credit_registrations::get_teacher_facing_attempts_for_completion(&mut conn, &row)
            .await?;
    // `attempt_rows` already contains `row`, so it is picked out of `attempts` rather than fetched
    // a second time.
    let attempts = build_teacher_registrations(&mut conn, row.course_id, attempt_rows).await?;
    let registration = attempts
        .iter()
        .find(|attempt| attempt.id == registration_id)
        .cloned()
        .ok_or_else(|| controller_err!(NotFound, "Not found.".to_string()))?;
    let events = models::credit_registration_events::get_by_registration_id(
        &mut conn,
        *credit_registration_id,
    )
    .await?
    .into_iter()
    .map(|event| CourseCreditRegistrationEvent {
        id: event.id,
        created_at: event.created_at,
        kind: event.kind,
        from_state: event.from_state,
        to_state: event.to_state,
        error_code: event.error_code,
        message: event.message,
        actor_user_id: event.actor_user_id,
    })
    .collect();

    let not_improved_attainment = models::credit_registration_events::get_not_improved_attainment(
        &mut conn,
        *credit_registration_id,
    )
    .await?;

    token.authorized_ok(web::Json(CreditRegistrationDetails {
        course_id: course.id,
        course_name: course.name,
        registration,
        attempts,
        events,
        not_improved_attainment,
    }))
}

/**
POST
`/api/v0/main-frontend/course-credit-registrations/courses/{course_id}/resend-linking-email` - Sets off
another account-linking mail for one person on this course.

The target has to be on this course's roster in the study registry and hold no link with us. The caps
of the ordinary claim path apply and nothing here relaxes them.
*/
#[instrument(skip_all, fields(course_id = ?course_id))]
#[utoipa::path(
    post,
    path = "/courses/{course_id}/resend-linking-email",
    operation_id = "resendCourseCreditRegistrationLinkingEmail",
    tag = "course-credit-registrations",
    params(("course_id" = Uuid, Path, description = "Course id")),
    request_body = ResendLinkingEmailPayload,
    responses(
        (status = 200, description = "What the attempt did", body = ResendLinkingEmailResult),
        (status = 400, description = "Nothing named, or this teacher has set off too many mails this hour")
    )
)]
pub async fn resend_course_credit_registration_linking_email(
    user: AuthUser,
    pool: web::Data<PgPool>,
    course_id: web::Path<Uuid>,
    payload: web::Json<ResendLinkingEmailPayload>,
    app_conf: web::Data<ApplicationConfiguration>,
    suotar_client: web::Data<SuotarClient>,
) -> ControllerResult<web::Json<ResendLinkingEmailResult>> {
    let mut conn = pool.acquire().await?;
    let token = authorize_credit_registration_teacher(&mut conn, user.id, *course_id).await?;
    ensure_resend_possible(&mut conn, &app_conf, LinkingMailSource::Course(*course_id)).await?;

    let recent = models::credit_registration_admin_actions::count_by_actor_since(
        &mut conn,
        user.id,
        CreditRegistrationAdminAction::ResendLinkEmail,
        Utc::now() - chrono::Duration::hours(1),
    )
    .await?;
    if recent >= MAX_TEACHER_RESENDS_PER_HOUR {
        return Err(controller_err!(
            BadRequest,
            "You have sent too many confirmation emails in the last hour. Try again later."
                .to_string()
        ));
    }

    let student_number = resolve_resend_target(&mut conn, *course_id, &payload).await?;
    let Some(student_number) = student_number else {
        return finish_resend(&mut conn, &user, *course_id, &payload, None, token).await;
    };

    let ctx = ManualActionContext::new(&pool, &suotar_client, RESEND_CALLER);
    // Released first: the call below takes connections of its own and can hold the request for the
    // whole Suotar timeout, so keeping this one would tie up three of the pool per resend.
    drop(conn);
    info!(actor = %user.id, course_id = %*course_id, "Teacher requested a linking mail resend");
    let attempt = resend_linking_mail_for_target(
        &ctx,
        LinkingMailSource::Course(*course_id),
        &student_number,
        None,
    )
    .await?;
    let mut conn = pool.acquire().await?;
    info!(outcome = ?attempt.outcome, "Teacher linking mail resend finished");

    finish_resend(
        &mut conn,
        &user,
        *course_id,
        &payload,
        Some((&student_number, &attempt)),
        token,
    )
    .await
}

/// The person the body names, as a student number. `None` when the account has never held one.
///
/// A `user_id` is only answered for an account with a registration on `course_id`. The caller is
/// authorized on the course and the study registry roster is only consulted later, so without this one
/// course's teacher could hand in any account's uuid and read off, from which outcome came back,
/// whether that account holds a verified student number.
async fn resolve_resend_target(
    conn: &mut PgConnection,
    course_id: Uuid,
    payload: &ResendLinkingEmailPayload,
) -> Result<Option<SecretString>, ControllerError> {
    if let Some(student_number) = non_empty(expose_option(&payload.student_number)) {
        return Ok(Some(SecretString::from(student_number)));
    }
    let Some(user_id) = payload.user_id else {
        return Err(controller_err!(
            BadRequest,
            "Name either a user or a student number.".to_string()
        ));
    };
    if !models::credit_registrations::exists_for_user_and_course(conn, user_id, course_id).await? {
        // Deliberately the same answer for an account that does not exist: the two must not be
        // distinguishable.
        return Err(controller_err!(
            BadRequest,
            "That account has no credit registration on this course.".to_string()
        ));
    }
    Ok(
        verified_student_numbers::get_latest_including_deleted_by_user_id(conn, user_id)
            .await?
            .map(|link| link.student_number.into()),
    )
}

/// Audits the attempt whatever it did, and reports where the person's linking mail now stands.
/// `attempted` is `None` when no student number was known to try.
async fn finish_resend(
    conn: &mut PgConnection,
    user: &AuthUser,
    course_id: Uuid,
    payload: &ResendLinkingEmailPayload,
    attempted: Option<(&SecretString, &ResendAttempt)>,
    token: crate::domain::authorization::AuthorizationToken,
) -> ControllerResult<web::Json<ResendLinkingEmailResult>> {
    let student_number = attempted.map(|(number, _)| number.expose_secret());
    let outcome = attempted.map_or(ResendOutcome::NoStudentNumberKnown, |(_, attempt)| {
        ResendOutcome::from(attempt.outcome)
    });
    let emailed_to = attempted
        .and_then(|(_, attempt)| attempt.emailed_to.as_ref())
        .map(ExposeSecret::expose_secret);
    let (mails, mails_sent_for_this_course) = record_resend_and_fetch_mails(
        conn,
        LinkingMailSource::Course(course_id),
        student_number,
        user.id,
        COURSE_TEACHER_ROLE,
        Some(course_id),
        payload.reason.clone(),
        serde_json::json!({
            "outcome": outcome,
            "student_number": student_number,
            "emailed_to": emailed_to,
        }),
    )
    .await?;
    let linking_email = match mails.first() {
        Some(mail) => latest_linking_email_status(conn, mail).await?,
        None => None,
    };

    token.authorized_ok(web::Json(ResendLinkingEmailResult {
        outcome,
        linking_email,
        mails_sent_for_this_course,
        max_mails_per_person_and_course: MAX_LINKING_MAILS_PER_PERSON_AND_COURSE,
    }))
}

/// Records a `ResendLinkEmail` action against the course or mooc.fi target and fetches this
/// student's linking mails for it. Shared by the teacher and admin resend endpoints, which differ
/// only in who they blame it on, whether they widen the action to the whole course
/// (`actor_course_id`), and what extra detail goes into `details`.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn record_resend_and_fetch_mails(
    conn: &mut PgConnection,
    source: LinkingMailSource,
    student_number: Option<&str>,
    actor_user_id: Uuid,
    actor_role: &str,
    actor_course_id: Option<Uuid>,
    reason: Option<String>,
    details: serde_json::Value,
) -> Result<(Vec<CreditRegistrationAccountLinkingEmail>, i64), ControllerError> {
    models::credit_registration_admin_actions::record(
        conn,
        &NewCreditRegistrationAdminAction {
            target_id: Some(source.id()),
            actor_course_id,
            reason,
            details: Some(details),
            ..NewCreditRegistrationAdminAction::new(
                CreditRegistrationAdminAction::ResendLinkEmail,
                match source {
                    LinkingMailSource::Course(_) => CreditRegistrationAdminActionTarget::Course,
                    LinkingMailSource::ExternalCreditTarget(_) => {
                        CreditRegistrationAdminActionTarget::ExternalCreditTarget
                    }
                },
                actor_user_id,
                actor_role,
            )
        },
    )
    .await?;

    let mails = match student_number {
        Some(number) => {
            credit_registration_account_linking_emails::get_by_source_and_student_number(
                conn, source, number,
            )
            .await?
        }
        None => Vec::new(),
    };
    let mails_sent_for_this_course = mails.len() as i64;
    Ok((mails, mails_sent_for_this_course))
}

async fn latest_linking_email_status(
    conn: &mut PgConnection,
    mail: &CreditRegistrationAccountLinkingEmail,
) -> Result<Option<TeacherLinkingEmailStatus>, ControllerError> {
    let reports =
        credit_registration_account_linking_emails::get_send_status_reports(conn, &[mail.id])
            .await?;
    Ok(reports
        .get(&mail.id)
        .map(|report| linking_email_status_of(report, mail)))
}

fn linking_email_status_of(
    report: &EmailSendStatusReport,
    mail: &CreditRegistrationAccountLinkingEmail,
) -> TeacherLinkingEmailStatus {
    TeacherLinkingEmailStatus {
        email_send_status: report.email_send_status,
        sent_at: report.sent_at,
        last_attempt_at: report.last_attempt_at,
        retry_count: report.retry_count,
        next_retry_at: report.next_retry_at,
        emailed_to_masked: mask_email(mail.emailed_to.expose_secret()),
    }
}

/// The newest linking mail's send status for each row waiting for a number, by row id. A fixed number
/// of queries whatever the page holds, because only the listed people are looked up.
async fn linking_email_statuses(
    conn: &mut PgConnection,
    course_id: Uuid,
    waiting: &[&TeacherCreditRegistration],
) -> Result<HashMap<Uuid, TeacherLinkingEmailStatus>, ControllerError> {
    if waiting.is_empty() {
        return Ok(HashMap::new());
    }
    let need_lookup: Vec<Uuid> = waiting
        .iter()
        .filter(|row| row.sisu_person_id.is_none())
        .map(|row| row.user_id)
        .collect();
    let latest_links: HashMap<Uuid, String> = if need_lookup.is_empty() {
        HashMap::new()
    } else {
        verified_student_numbers::get_latest_including_deleted_by_user_ids(conn, &need_lookup)
            .await?
            .into_iter()
            .filter_map(|link| {
                let person_id = link.sisu_person_id?.expose_secret().to_owned();
                Some((link.user_id, person_id))
            })
            .collect()
    };
    let per_row: Vec<(Uuid, String)> = waiting
        .iter()
        .filter_map(|row| {
            let person_id = row
                .sisu_person_id
                .as_ref()
                .map(|id| id.expose_secret().to_owned())
                .or_else(|| latest_links.get(&row.user_id).cloned())?;
            Some((row.id, person_id))
        })
        .collect();
    if per_row.is_empty() {
        return Ok(HashMap::new());
    }
    let person_ids: Vec<String> = per_row
        .iter()
        .map(|(_, person_id)| person_id.clone())
        .collect();
    let mails = credit_registration_account_linking_emails::get_latest_by_course_and_persons(
        conn,
        course_id,
        &person_ids,
    )
    .await?;
    let matched: Vec<(Uuid, &CreditRegistrationAccountLinkingEmail)> = per_row
        .iter()
        .filter_map(|(row_id, person_id)| Some((*row_id, mails.get(person_id)?)))
        .collect();
    if matched.is_empty() {
        return Ok(HashMap::new());
    }
    let mail_ids: Vec<Uuid> = matched.iter().map(|(_, mail)| mail.id).collect();
    let reports =
        credit_registration_account_linking_emails::get_send_status_reports(conn, &mail_ids)
            .await?;
    Ok(matched
        .into_iter()
        .filter_map(|(row_id, mail)| {
            let report = reports.get(&mail.id)?;
            Some((row_id, linking_email_status_of(report, mail)))
        })
        .collect())
}

/// Enriches the ledger rows with the linking-mail status. A row only gets one when the account holds —
/// or once held — a link, because the mail is addressed to a Sisu person.
///
/// Shared with the csv export so the file and the table cannot disagree about a row's status or
/// about how much of an address is shown.
pub(crate) async fn build_teacher_registrations(
    conn: &mut PgConnection,
    course_id: Uuid,
    rows: Vec<TeacherCreditRegistration>,
) -> Result<Vec<CourseCreditRegistration>, ControllerError> {
    let waiting: Vec<&TeacherCreditRegistration> = rows
        .iter()
        .filter(|row| {
            StudentFacingCreditRegistrationStatus::of(
                row.state,
                row.preconditions(),
                row.enrolment_resolved,
            ) == StudentFacingCreditRegistrationStatus::NeedsStudentNumber
        })
        .collect();
    let mut statuses = linking_email_statuses(conn, course_id, &waiting).await?;
    let ids: Vec<Uuid> = rows.iter().map(|row| row.id).collect();
    let notification_mails = student_notifications::get_for_registrations(conn, &ids).await?;
    let mut verdicts: HashMap<Uuid, TeacherEnrolmentVerdict> =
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
    Ok(rows
        .into_iter()
        .map(|row| {
            let linking_email = statuses.remove(&row.id);
            let enrolment_verdict = verdicts.remove(&row.id);
            let is_handled_another_way = handled_another_way.contains(&row.id);
            // The teacher's own retry strictness, so the row says exactly what that button would do.
            let resubmission_refusal = row
                .resubmission_facts()
                .resubmission_refusal(ResubmissionStrictness::OnlyFailedPermanent);
            let state = row.state;
            let base = CourseCreditRegistration::from(row);
            let notification_email =
                NotificationEmailStatus::for_state(state, base.id, &notification_mails);
            CourseCreditRegistration {
                linking_email,
                notification_email,
                resubmission_refusal,
                enrolment_verdict,
                is_handled_another_way,
                ..base
            }
        })
        .collect())
}

impl From<TeacherCreditRegistration> for CourseCreditRegistration {
    fn from(row: TeacherCreditRegistration) -> Self {
        let can_request_enrolment_recheck = can_request_enrolment_recheck(
            row.state,
            row.enrolment_check_requested_at,
            row.enrolment_checked_at,
        );
        let sisu_rejection_reasons = row.sisu_rejection_reasons();
        Self {
            can_request_enrolment_recheck,
            student_facing_status: StudentFacingCreditRegistrationStatus::of(
                row.state,
                row.preconditions(),
                row.enrolment_resolved,
            ),
            superseded: row.superseded_by_id.is_some(),
            linking_email: None,
            notification_email: None,
            resubmission_refusal: None,
            enrolment_verdict: None,
            is_handled_another_way: false,
            id: row.id,
            user_id: row.user_id,
            first_name: row.first_name,
            last_name: row.last_name,
            email: row.email,
            course_id: row.course_id,
            course_module_id: row.course_module_id,
            course_module_name: row.course_module_name,
            course_instance_id: row.course_instance_id,
            course_module_completion_id: row.course_module_completion_id,
            completion_date: row.completion_date,
            state: row.state,
            state_entered_at: row.state_entered_at,
            sisu_rejection_reasons,
            error_code: row.error_code,
            needs_admin_attention: row.needs_admin_attention,
            next_attempt_at: row.next_attempt_at,
            registered_at: row.registered_at,
            sisu_attainment_id: row.sisu_attainment_id,
            is_partial_attainment: row.is_partial_attainment,
            grade_id: row.grade_id,
            credits: row.credits,
            attempt_number: row.attempt_number,
            student_number: expose_option(&row.student_number).map(str::to_owned),
            student_number_verified_at: row.student_number_verified_at,
            student_number_verified_via: row.student_number_verified_via,
            enrolment_realisation_name: row.enrolment_realisation_name,
        }
    }
}

/// Linking mails of this course we could not hand over at all.
async fn count_failed_linking_emails(
    conn: &mut PgConnection,
    course_id: Uuid,
) -> Result<i64, ControllerError> {
    Ok(
        credit_registration_account_linking_emails::count_send_failed_for_source(
            conn,
            LinkingMailSource::Course(course_id),
            Utc::now(),
        )
        .await?,
    )
}

pub fn _add_routes(cfg: &mut ServiceConfig) {
    cfg.route(
        "/courses/{course_id}/module-configs",
        web::get().to(get_course_credit_registration_module_configs),
    )
    .route(
        "/courses/{course_id}/sisu-setup-problems",
        web::get().to(get_course_sisu_setup_problems),
    )
    .route(
        "/courses/{course_id}/summary",
        web::get().to(get_course_credit_registration_summary),
    )
    .route(
        "/courses/{course_id}/by-user-ids",
        web::post().to(get_course_credit_registrations_for_users),
    )
    .route(
        "/courses/{course_id}/list",
        web::get().to(get_course_credit_registrations),
    )
    .route(
        "/courses/{course_id}/resend-linking-email",
        web::post().to(resend_course_credit_registration_linking_email),
    )
    .route(
        "/registrations/{credit_registration_id}",
        web::get().to(get_credit_registration_details),
    );
    retry::_add_routes(cfg);
    enrolment_recheck::_add_routes(cfg);
    actions::_add_routes(cfg);
    export::_add_routes(cfg);
}
