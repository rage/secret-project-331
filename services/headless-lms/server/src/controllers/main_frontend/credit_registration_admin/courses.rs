//! The Courses tab: one row per course module with a course code and per mooc.fi code, with its
//! configuration validated, and the configuration of the mooc.fi targets and their codes.

use std::collections::{HashMap, HashSet};

use headless_lms_base::config::ApplicationConfiguration;
use headless_lms_models::course_module_suotar_configurations::SuotarConfigCheck;
use headless_lms_models::course_module_suotar_configurations::{
    self, SuotarModuleOverview, get_config_facts_for_modules_with_course_code,
};
use headless_lms_models::course_modules::{CourseModule, course_code_match_key};
use headless_lms_models::credit_registration_admin_actions::{
    CreditRegistrationAdminAction, CreditRegistrationAdminActionTarget, GLOBAL_ADMIN_ROLE,
    NewCreditRegistrationAdminAction,
};
use headless_lms_models::credit_registrations::{
    self, AttentionStanding, CreditRegistrationErrorCode, StepCount,
};
use headless_lms_models::errors::MessageKey;
use headless_lms_models::external_credit_target_codes::{
    self, ExternalCreditTargetCode, ExternalCreditTargetCodeConfiguration, ExternalGrading,
};
use headless_lms_models::external_credit_targets::{
    self, ExternalCreditTarget, ExternalCreditTargetConfiguration,
};
use headless_lms_models::library::credit_registration::config_validation::{
    CourseCodeVerdict, check_module_config, check_target_code_config,
};
use headless_lms_models::sisu_catalog_codes::{self, SisuCatalogCheckOutcome};
use headless_lms_models::sisu_catalog_findings::{self, SisuSetupProblem};
use headless_lms_utils::strings::is_ietf_language_code_like;
use utoipa::ToSchema;

use crate::domain::credit_registration::linking_mail_resend::{
    CourseOrTarget, get_course_or_target,
};
use crate::prelude::*;

use super::dashboard::{CreditRegistrationStepCount, sum_step_counts};
use super::{attention_rules, authorize_credit_registration_admin, required_reason};

/// Modules with a course code, comfortably above any real deployment's count. The only admin tab
/// without a page or a limit of its own before this.
const COURSES_LIMIT: i64 = 2_000;

const NO_CHECK: CreditRegistrationCourseConfigCheck = CreditRegistrationCourseConfigCheck {
    course_code_allowed: None,
    message: None,
};

/// What the configuration check concluded about one module, freshly derived from the same facts and
/// the same rule the `config-validation` phase uses, with the course code verdict Suotar gave that
/// phase.
///
/// `course_code_allowed` is `None` while Suotar has given no verdict on the current course code:
/// never checked is not the same as checked and failed, and the two must not render alike.
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct CreditRegistrationCourseConfigCheck {
    pub course_code_allowed: Option<bool>,
    /// Every problem found, in one line. `None` means the module is fine.
    pub message: Option<String>,
}

/// One row of the Courses tab: a course module, a mooc.fi code, or a mooc.fi target with no live
/// codes.
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct CreditRegistrationCourseStats {
    /// The module's or mooc.fi code's id, which the Registrations list's `course_module_id` filter
    /// takes; a codeless target's own id.
    pub credit_unit_id: Uuid,
    /// The course, or the mooc.fi target.
    pub course_or_target_id: Uuid,
    /// `None` for a mooc.fi code, as is `course_module_id`.
    pub course_id: Option<Uuid>,
    /// The course's name, or "mooc.fi: " and the target's name.
    pub course_name: String,
    pub course_module_id: Option<Uuid>,
    /// The module's name, or the mooc.fi code's.
    pub course_module_name: Option<String>,
    /// The target's configuration, for a mooc.fi code only.
    pub external_credit_target: Option<ExternalCreditTarget>,
    /// The code's configuration; `None` on a module and on a target with no live codes.
    pub external_credit_target_code: Option<ExternalCreditTargetCode>,
    pub uh_course_code: Option<String>,
    pub ects_credits: Option<f32>,
    /// Where a student with no usable enrolment is sent to enrol.
    pub enrolment_link: Option<String>,
    pub paused_at: Option<DateTime<Utc>>,
    pub pause_reason: Option<String>,
    /// A registration ends as an assessment item attainment by design; see
    /// [`course_module_suotar_configurations::get_credit_units_completing_as_partial_attainment`].
    pub completes_as_partial_attainment: bool,
    pub last_listed_at: Option<DateTime<Utc>>,
    /// What the current facts say. Recomputed on read, so a configuration fixed a minute ago no
    /// longer shows as broken.
    pub check: CreditRegistrationCourseConfigCheck,
    /// When the `config-validation` phase last stamped its verdict on the row. `None` means never,
    /// which the stored verdict beside it cannot express on its own.
    pub config_checked_at: Option<DateTime<Utc>>,
    /// The verdict as the phase stored it, which may be older than `check`.
    pub stored_config_check_message: Option<String>,
    /// Every passed, ECTS-eligible completion on the module, whichever path owns it. Wider than
    /// what `materialize` takes, which is only the ones on the pipeline (`is_on_pipeline`), so a
    /// module keeps a gap against `registration_count` for the completions that predate the push
    /// path and are not taken over. For a mooc.fi code, exactly the completions it is responsible
    /// for, withdrawn ones left out.
    pub eligible_completion_count: i64,
    pub registration_count: i64,
    /// Registered, already in Sisu and better grade in Sisu: the denominator the failure rate is
    /// taken against, with `failed_count`.
    pub success_count: i64,
    /// Of `success_count`, registered by us.
    pub registered_count: i64,
    /// Of `success_count`, already in Sisu or with a better grade there.
    pub already_in_sisu_count: i64,
    pub in_flight_count: i64,
    pub failed_count: i64,
    /// The row's registrations counted in Needs attention: the Registrations list with
    /// `course_module_id` and `needs_attention=true` holds exactly these.
    pub needs_attention_count: i64,
    /// The module's "Where registrations stand", Not started left out; each count equals the
    /// Registrations list filtered by its step, engagement and `course_module_id`.
    pub where_registrations_stand: Vec<CreditRegistrationStepCount>,
    pub last_registered_at: Option<DateTime<Utc>>,
    pub top_error_code: Option<CreditRegistrationErrorCode>,
    /// Confirmed problems the Sisu catalog checks found with the code's setup; always empty for a
    /// disabled mooc.fi target, which registers nothing.
    pub sisu_setup_problems: Vec<SisuSetupProblem>,
    /// How the code's latest Sisu catalog check ended; `None` before the first, and without a
    /// code.
    pub sisu_check_outcome: Option<SisuCatalogCheckOutcome>,
}

impl CreditRegistrationCourseStats {
    /// Counted in the tab badge: the configuration fails its check, or the code has a Sisu setup
    /// problem.
    fn is_misconfigured(&self) -> bool {
        self.check.message.is_some() || !self.sisu_setup_problems.is_empty()
    }
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct CreditRegistrationStatsByCourse {
    /// Modules first, then mooc.fi codes.
    pub credit_units: Vec<CreditRegistrationCourseStats>,
    /// Modules and mooc.fi codes whose current facts fail the check or whose code has a Sisu setup
    /// problem, which is the tab badge.
    pub misconfigured_count: i64,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct AdminPauseCourseModulePayload {
    pub reason: String,
}

/// The body of `POST /courses/{course_module_id}/partial-attainment`.
#[derive(Debug, Deserialize, ToSchema)]
pub struct AdminSetCourseModulePartialAttainmentPayload {
    pub completes_as_partial_attainment: bool,
    pub reason: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct AdminResumeCourseModulePayload {
    pub reason: Option<String>,
}

/// A mooc.fi target's configuration as the admin form sends it, with the audit reason. Its course
/// codes are configured apart; see [`AdminExternalCreditTargetCodesPayload`].
#[derive(Debug, Deserialize, ToSchema)]
pub struct AdminExternalCreditTargetPayload {
    /// The handler course on mooc.fi, which the completions are stored on. One live target each.
    pub moocfi_course_id: Uuid,
    pub moocfi_course_slug: String,
    pub name: String,
    /// BCP 47, e.g. `fi-FI`.
    pub language_code: String,
    /// Must equal mooc.fi's `credit_registration_delegated_at`. Cannot change once the target has
    /// registrations.
    pub delegated_at: DateTime<Utc>,
    pub enabled: bool,
    pub reason: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct AdminDeleteExternalCreditTargetPayload {
    pub reason: String,
}

/// Every course code a mooc.fi target is to have, as the admin form sends them, with the audit
/// reason.
#[derive(Debug, Deserialize, ToSchema)]
pub struct AdminExternalCreditTargetCodesPayload {
    /// A live code of the target left out is deleted.
    pub codes: Vec<AdminExternalCreditTargetCodePayload>,
    pub reason: String,
}

/// One course code of a mooc.fi target as the admin form sends it.
#[derive(Debug, Deserialize, ToSchema)]
pub struct AdminExternalCreditTargetCodePayload {
    /// A live code's id updates that code. Any other id adds a code with it, so a new code can be
    /// another one's prerequisite in the same save; it must not be an id any code ever had.
    pub id: Uuid,
    /// The name students see for these credits, such as "Building AI, intermediate".
    pub name: String,
    /// Unique among the target's live codes.
    pub uh_course_code: String,
    /// The lowest completion tier that earns the code; higher tiers earn it too. `None` for a code
    /// every completion earns, tiered or not.
    pub minimum_tier: Option<i32>,
    pub ects_credits: f32,
    pub grading: ExternalGrading,
    pub enrolment_link: Option<String>,
    /// The id of another code in the payload that must be in Sisu first. Its minimum tier must
    /// not be above this code's, and the prerequisites must not go round in a circle.
    pub prerequisite_code_id: Option<Uuid>,
    /// Older course codes an attainment of which counts as holding this one.
    #[serde(default)]
    pub equivalent_course_codes: Vec<String>,
    /// See [`ExternalCreditTargetCode::completes_as_partial_attainment`].
    #[serde(default)]
    pub completes_as_partial_attainment: bool,
}

/// One module that registers credits, or a mooc.fi code, with its course code.
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct AdminCreditUnitCourseCode {
    pub credit_unit_id: Uuid,
    /// The module's name, or the mooc.fi code's; `None` for a course's default module.
    pub course_module_name: Option<String>,
    pub uh_course_code: Option<String>,
}

impl From<&CourseModule> for AdminCreditUnitCourseCode {
    fn from(module: &CourseModule) -> Self {
        Self {
            credit_unit_id: module.id,
            course_module_name: module.name.clone(),
            uh_course_code: module.uh_course_code.clone(),
        }
    }
}

impl From<&ExternalCreditTargetCode> for AdminCreditUnitCourseCode {
    fn from(code: &ExternalCreditTargetCode) -> Self {
        Self {
            credit_unit_id: code.id,
            course_module_name: Some(code.name.clone()),
            uh_course_code: Some(code.uh_course_code.clone()),
        }
    }
}

/// A course's or mooc.fi target's name and course codes.
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct AdminCreditRegistrationCourseSummary {
    /// `None` for a mooc.fi target.
    pub course_id: Option<Uuid>,
    /// The course's name, or "mooc.fi: " and the target's name.
    pub course_name: String,
    /// The course's modules that register credits, or the mooc.fi target's codes.
    pub credit_units: Vec<AdminCreditUnitCourseCode>,
}

/**
GET `/api/v0/main-frontend/credit-registration-admin/courses/{course_or_target_id}/summary` - One
course's or mooc.fi target's name and course codes.
*/
#[instrument(skip_all, fields(course_or_target_id = ?course_or_target_id))]
#[utoipa::path(
    get,
    path = "/courses/{course_or_target_id}/summary",
    operation_id = "getCreditRegistrationCourseSummary",
    tag = "credit-registration-admin",
    params(("course_or_target_id" = Uuid, Path, description = "Course or mooc.fi target id")),
    responses(
        (status = 200, description = "The course's name and course codes", body = AdminCreditRegistrationCourseSummary),
        (status = 404, description = "No such course or mooc.fi target")
    )
)]
pub async fn get_credit_registration_course_summary(
    user: AuthUser,
    pool: web::Data<PgPool>,
    course_or_target_id: web::Path<Uuid>,
) -> ControllerResult<web::Json<AdminCreditRegistrationCourseSummary>> {
    let mut conn = pool.acquire().await?;
    let token = authorize_credit_registration_admin(&mut conn, user.id).await?;
    let course_or_target_id = course_or_target_id.into_inner();

    let summary = match get_course_or_target(&mut conn, course_or_target_id).await? {
        CourseOrTarget::Course(course) => {
            let credit_units = models::course_modules::get_by_course_id(&mut conn, course.id)
                .await?
                .iter()
                .filter(|module| {
                    models::course_modules::registers_credits(
                        module.uh_course_code.as_deref(),
                        module.credit_registration_route,
                    )
                })
                .map(AdminCreditUnitCourseCode::from)
                .collect();
            AdminCreditRegistrationCourseSummary {
                course_id: Some(course.id),
                course_name: course.name,
                credit_units,
            }
        }
        CourseOrTarget::Target(target) => AdminCreditRegistrationCourseSummary {
            course_id: None,
            course_name: target.display_name(),
            credit_units: external_credit_target_codes::get_by_target_id(&mut conn, target.id)
                .await?
                .iter()
                .map(AdminCreditUnitCourseCode::from)
                .collect(),
        },
    };

    token.authorized_ok(web::Json(summary))
}

/**
GET `/api/v0/main-frontend/credit-registration-admin/courses` - Every course module with a course code,
its validated configuration and its volumes.
*/
#[instrument(skip_all)]
#[utoipa::path(
    get,
    path = "/courses",
    operation_id = "getCreditRegistrationStatsByCourse",
    tag = "credit-registration-admin",
    responses(
        (status = 200, description = "One row per course module with a course code", body = CreditRegistrationStatsByCourse)
    )
)]
pub async fn get_credit_registration_stats_by_course(
    user: AuthUser,
    pool: web::Data<PgPool>,
    app_conf: web::Data<ApplicationConfiguration>,
) -> ControllerResult<web::Json<CreditRegistrationStatsByCourse>> {
    let mut conn = pool.acquire().await?;
    let token = authorize_credit_registration_admin(&mut conn, user.id).await?;

    let overviews =
        course_module_suotar_configurations::get_module_overviews(&mut conn, COURSES_LIMIT).await?;
    let mut checks: HashMap<Uuid, CreditRegistrationCourseConfigCheck> =
        get_config_facts_for_modules_with_course_code(&mut conn, None)
            .await?
            .into_iter()
            .map(|facts| {
                let check = check_module_config(&facts, CourseCodeVerdict::stored(&facts).as_ref());
                (facts.course_module_id, config_check_stats(check))
            })
            .collect();
    let mut totals: HashMap<Uuid, _> = credit_registrations::count_by_credit_unit(&mut conn)
        .await?
        .into_iter()
        .map(|row| (row.credit_unit_id, row))
        .collect();

    let rules = attention_rules(&mut conn, &app_conf).await?;
    let mut needs_attention: HashMap<Uuid, i64> = HashMap::new();
    for row in credit_registrations::get_attention_items(&mut conn, &rules, None).await? {
        if row.standing(&rules.blocking) == AttentionStanding::NeedsAttention {
            *needs_attention.entry(row.credit_unit_id).or_insert(0) += 1;
        }
    }
    let mut step_counts: HashMap<Uuid, Vec<StepCount>> = HashMap::new();
    for row in credit_registrations::count_by_step_and_engagement(
        &mut conn,
        app_conf.suotar_configuration.account_linking_since,
    )
    .await?
    {
        step_counts.entry(row.credit_unit_id).or_default().push(row);
    }

    let mut unit_stats = |stats: &mut CreditRegistrationCourseStats| {
        stats.needs_attention_count = needs_attention.remove(&stats.credit_unit_id).unwrap_or(0);
        stats.where_registrations_stand =
            sum_step_counts(step_counts.remove(&stats.credit_unit_id).iter().flatten());
    };

    let mut credit_units: Vec<CreditRegistrationCourseStats> = overviews
        .into_iter()
        .map(|overview| {
            let module_id = overview.course_module_id;
            let mut stats = to_course_stats(
                overview,
                checks.remove(&module_id).unwrap_or(NO_CHECK),
                totals.remove(&module_id),
            );
            unit_stats(&mut stats);
            stats
        })
        .collect();

    let mut eligible_counts =
        external_credit_target_codes::count_eligible_completions_by_code(&mut conn).await?;
    let targets: HashMap<Uuid, ExternalCreditTarget> = external_credit_targets::get_all(&mut conn)
        .await?
        .into_iter()
        .map(|target| (target.id, target))
        .collect();
    let codes = external_credit_target_codes::get_all(&mut conn).await?;
    let targets_with_codes: HashSet<Uuid> = codes
        .iter()
        .map(|code| code.external_credit_target_id)
        .collect();
    for code in codes {
        let Some(target) = targets.get(&code.external_credit_target_id) else {
            continue;
        };
        // As the config-validation phase does, only codes of enabled targets are checked.
        let check = if target.enabled_at.is_some() {
            let facts = code.config_facts();
            config_check_stats(check_target_code_config(
                &facts,
                CourseCodeVerdict::stored_for_target_code(&facts).as_ref(),
            ))
        } else {
            NO_CHECK
        };
        let id = code.id;
        let mut stats = target_code_course_stats(
            target.clone(),
            code,
            check,
            eligible_counts.remove(&id).unwrap_or(0),
            totals.remove(&id),
        );
        unit_stats(&mut stats);
        credit_units.push(stats);
    }
    // Listed so a target whose codes are all gone can still be opened to add one.
    let mut codeless_targets: Vec<ExternalCreditTarget> = targets
        .into_values()
        .filter(|target| !targets_with_codes.contains(&target.id))
        .collect();
    codeless_targets.sort_by(|a, b| a.name.cmp(&b.name));
    credit_units.extend(
        codeless_targets
            .into_iter()
            .map(codeless_target_course_stats),
    );

    let codes: Vec<String> = credit_units
        .iter()
        .filter_map(|row| row.uh_course_code.as_deref().map(course_code_match_key))
        .collect();
    let sisu_problems =
        sisu_catalog_findings::get_setup_problems_by_code(&mut conn, Some(&codes)).await?;
    let sisu_outcomes: HashMap<String, Option<SisuCatalogCheckOutcome>> =
        sisu_catalog_codes::get(&mut conn, Some(&codes))
            .await?
            .into_iter()
            .map(|code| (code.course_code, code.last_outcome))
            .collect();
    for row in &mut credit_units {
        if let Some(code) = row.uh_course_code.as_deref() {
            let key = course_code_match_key(code);
            // Matches `get_credit_unit_ids_with_setup_problems`, so the badge and the alert agree.
            let is_registering = row
                .external_credit_target
                .as_ref()
                .is_none_or(|target| target.enabled_at.is_some());
            if is_registering {
                row.sisu_setup_problems = sisu_problems.get(&key).cloned().unwrap_or_default();
            }
            row.sisu_check_outcome = sisu_outcomes.get(&key).copied().flatten();
        }
    }
    token.authorized_ok(web::Json(CreditRegistrationStatsByCourse {
        misconfigured_count: credit_units
            .iter()
            .filter(|row| row.is_misconfigured())
            .count() as i64,
        credit_units,
    }))
}

/**
POST `/api/v0/main-frontend/credit-registration-admin/courses/{course_module_id}/pause` - Stops every
phase from claiming this module's rows.

Freezes the rows where they stand rather than cancelling them, so resuming picks up what was already
in flight.
*/
#[instrument(skip_all, fields(course_module_id = ?course_module_id))]
#[utoipa::path(
    post,
    path = "/courses/{course_module_id}/pause",
    operation_id = "adminPauseCourseModuleCreditRegistration",
    tag = "credit-registration-admin",
    params(("course_module_id" = Uuid, Path, description = "Course module id")),
    request_body = AdminPauseCourseModulePayload,
    responses(
        (status = 200, description = "Paused"),
        (status = 422, description = "No reason given, or the module has no Suotar configuration")
    )
)]
pub async fn admin_pause_course_module_credit_registration(
    user: AuthUser,
    pool: web::Data<PgPool>,
    course_module_id: web::Path<Uuid>,
    payload: web::Json<AdminPauseCourseModulePayload>,
) -> ControllerResult<web::Json<bool>> {
    let mut conn = pool.acquire().await?;
    let token = authorize_credit_registration_admin(&mut conn, user.id).await?;

    let reason = required_reason(&payload.reason)?;
    let module_id = *course_module_id;
    require_suotar_configuration(&mut conn, module_id).await?;

    let mut tx = conn.begin().await?;
    course_module_suotar_configurations::set_paused(
        &mut tx,
        module_id,
        Some(course_module_suotar_configurations::SuotarPause {
            paused_at: Utc::now(),
            paused_by_user_id: user.id,
            reason: Some(reason),
        }),
    )
    .await?;
    record_module_action(
        &mut tx,
        CreditRegistrationAdminAction::PauseCourseModule,
        module_id,
        user.id,
        Some(reason),
    )
    .await?;
    tx.commit().await?;

    token.authorized_ok(web::Json(true))
}

/**
POST `/api/v0/main-frontend/credit-registration-admin/courses/{course_module_id}/resume` - Lets the
phases claim this module's rows again.
*/
#[instrument(skip_all, fields(course_module_id = ?course_module_id))]
#[utoipa::path(
    post,
    path = "/courses/{course_module_id}/resume",
    operation_id = "adminResumeCourseModuleCreditRegistration",
    tag = "credit-registration-admin",
    params(("course_module_id" = Uuid, Path, description = "Course module id")),
    request_body = AdminResumeCourseModulePayload,
    responses(
        (status = 200, description = "Resumed"),
        (status = 422, description = "The module has no Suotar configuration")
    )
)]
pub async fn admin_resume_course_module_credit_registration(
    user: AuthUser,
    pool: web::Data<PgPool>,
    course_module_id: web::Path<Uuid>,
    payload: web::Json<AdminResumeCourseModulePayload>,
) -> ControllerResult<web::Json<bool>> {
    let mut conn = pool.acquire().await?;
    let token = authorize_credit_registration_admin(&mut conn, user.id).await?;

    let module_id = *course_module_id;
    require_suotar_configuration(&mut conn, module_id).await?;

    let mut tx = conn.begin().await?;
    course_module_suotar_configurations::set_paused(&mut tx, module_id, None).await?;
    record_module_action(
        &mut tx,
        CreditRegistrationAdminAction::ResumeCourseModule,
        module_id,
        user.id,
        payload.reason.as_deref(),
    )
    .await?;
    tx.commit().await?;

    token.authorized_ok(web::Json(true))
}

/**
POST `/api/v0/main-frontend/credit-registration-admin/courses/{course_module_id}/partial-attainment`
- Sets whether the module's registrations end as an assessment item attainment by design.

Takes effect at each row's next verify poll: a row Sisu holds only the assessment item attainment
for is then registered on it instead of waiting for a course unit attainment.
*/
#[instrument(skip_all, fields(course_module_id = ?course_module_id))]
#[utoipa::path(
    post,
    path = "/courses/{course_module_id}/partial-attainment",
    operation_id = "adminSetCourseModulePartialAttainment",
    tag = "credit-registration-admin",
    params(("course_module_id" = Uuid, Path, description = "Course module id")),
    request_body = AdminSetCourseModulePartialAttainmentPayload,
    responses(
        (status = 200, description = "Set"),
        (status = 400, description = "No reason given, or the module has no Suotar configuration")
    )
)]
pub async fn admin_set_course_module_partial_attainment(
    user: AuthUser,
    pool: web::Data<PgPool>,
    course_module_id: web::Path<Uuid>,
    payload: web::Json<AdminSetCourseModulePartialAttainmentPayload>,
) -> ControllerResult<web::Json<bool>> {
    let mut conn = pool.acquire().await?;
    let token = authorize_credit_registration_admin(&mut conn, user.id).await?;

    let reason = required_reason(&payload.reason)?;
    let module_id = *course_module_id;

    let mut tx = conn.begin().await?;
    if !course_module_suotar_configurations::set_completes_as_partial_attainment(
        &mut tx,
        module_id,
        payload.completes_as_partial_attainment,
    )
    .await?
    {
        return Err(no_suotar_configuration());
    }
    record_module_action(
        &mut tx,
        CreditRegistrationAdminAction::SetCourseModulePartialAttainment,
        module_id,
        user.id,
        Some(reason),
    )
    .await?;
    tx.commit().await?;

    token.authorized_ok(web::Json(true))
}

/// A module with no configuration row has nothing to pause: `set_paused` would update no rows and
/// the call would report a pause that never happened.
async fn require_suotar_configuration(
    conn: &mut PgConnection,
    course_module_id: Uuid,
) -> Result<(), ControllerError> {
    if course_module_suotar_configurations::exists(conn, course_module_id).await? {
        return Ok(());
    }
    Err(no_suotar_configuration())
}

fn no_suotar_configuration() -> ControllerError {
    controller_err!(
        BadRequest,
        "This course module has no credit registration configuration.".to_string()
    )
}

async fn record_module_action(
    tx: &mut PgConnection,
    action: CreditRegistrationAdminAction,
    course_module_id: Uuid,
    actor_user_id: Uuid,
    reason: Option<&str>,
) -> Result<(), ControllerError> {
    record_action(
        tx,
        action,
        CreditRegistrationAdminActionTarget::CourseModule,
        course_module_id,
        actor_user_id,
        reason,
        None,
    )
    .await
}

fn config_check_stats(check: SuotarConfigCheck) -> CreditRegistrationCourseConfigCheck {
    CreditRegistrationCourseConfigCheck {
        course_code_allowed: check.course_code_allowed,
        message: check.message,
    }
}

fn to_course_stats(
    overview: SuotarModuleOverview,
    check: CreditRegistrationCourseConfigCheck,
    totals: Option<credit_registrations::CreditUnitRegistrationTotals>,
) -> CreditRegistrationCourseStats {
    let totals = totals.unwrap_or_default();
    CreditRegistrationCourseStats {
        credit_unit_id: overview.course_module_id,
        course_or_target_id: overview.course_id,
        course_id: Some(overview.course_id),
        course_name: overview.course_name,
        course_module_id: Some(overview.course_module_id),
        course_module_name: overview.course_module_name,
        external_credit_target: None,
        external_credit_target_code: None,
        uh_course_code: overview.uh_course_code,
        ects_credits: overview.ects_credits,
        enrolment_link: overview.enrolment_link,
        paused_at: overview.paused_at,
        pause_reason: overview.pause_reason,
        completes_as_partial_attainment: overview.completes_as_partial_attainment,
        last_listed_at: overview.last_listed_at,
        check,
        config_checked_at: overview.config_checked_at,
        stored_config_check_message: overview.config_check_message,
        eligible_completion_count: overview.eligible_completion_count,
        registration_count: totals.total_count,
        success_count: totals.success_count,
        registered_count: totals.registered_count,
        already_in_sisu_count: totals.already_in_sisu_count,
        in_flight_count: totals.in_flight_count,
        failed_count: totals.failed_count,
        needs_attention_count: 0,
        where_registrations_stand: Vec::new(),
        last_registered_at: totals.last_registered_at,
        top_error_code: totals.top_error_code,
        sisu_setup_problems: Vec::new(),
        sisu_check_outcome: None,
    }
}

fn target_code_course_stats(
    target: ExternalCreditTarget,
    code: ExternalCreditTargetCode,
    check: CreditRegistrationCourseConfigCheck,
    eligible_completion_count: i64,
    totals: Option<credit_registrations::CreditUnitRegistrationTotals>,
) -> CreditRegistrationCourseStats {
    let totals = totals.unwrap_or_default();
    CreditRegistrationCourseStats {
        credit_unit_id: code.id,
        course_or_target_id: target.id,
        course_id: None,
        course_name: target.display_name(),
        course_module_id: None,
        course_module_name: Some(code.name.clone()),
        uh_course_code: Some(code.uh_course_code.clone()),
        ects_credits: Some(code.ects_credits),
        enrolment_link: code.enrolment_link.clone(),
        paused_at: target.paused_at,
        pause_reason: target.pause_reason.clone(),
        completes_as_partial_attainment: code.completes_as_partial_attainment,
        last_listed_at: code.last_listed_at,
        check,
        config_checked_at: code.config_checked_at,
        stored_config_check_message: code.config_check_message.clone(),
        eligible_completion_count,
        registration_count: totals.total_count,
        success_count: totals.success_count,
        registered_count: totals.registered_count,
        already_in_sisu_count: totals.already_in_sisu_count,
        in_flight_count: totals.in_flight_count,
        failed_count: totals.failed_count,
        needs_attention_count: 0,
        where_registrations_stand: Vec::new(),
        last_registered_at: totals.last_registered_at,
        top_error_code: totals.top_error_code,
        sisu_setup_problems: Vec::new(),
        sisu_check_outcome: None,
        external_credit_target: Some(target),
        external_credit_target_code: Some(code),
    }
}

/// A Courses tab row for a mooc.fi target with no live codes, under the target's own id.
fn codeless_target_course_stats(target: ExternalCreditTarget) -> CreditRegistrationCourseStats {
    CreditRegistrationCourseStats {
        credit_unit_id: target.id,
        course_or_target_id: target.id,
        course_id: None,
        course_name: target.display_name(),
        course_module_id: None,
        course_module_name: None,
        uh_course_code: None,
        ects_credits: None,
        enrolment_link: None,
        paused_at: target.paused_at,
        pause_reason: target.pause_reason.clone(),
        completes_as_partial_attainment: false,
        last_listed_at: None,
        check: NO_CHECK,
        config_checked_at: None,
        stored_config_check_message: None,
        eligible_completion_count: 0,
        registration_count: 0,
        success_count: 0,
        registered_count: 0,
        already_in_sisu_count: 0,
        in_flight_count: 0,
        failed_count: 0,
        needs_attention_count: 0,
        where_registrations_stand: Vec::new(),
        last_registered_at: None,
        top_error_code: None,
        sisu_setup_problems: Vec::new(),
        sisu_check_outcome: None,
        external_credit_target: Some(target),
        external_credit_target_code: None,
    }
}

/**
POST `/api/v0/main-frontend/credit-registration-admin/courses/external-targets` - Adds a mooc.fi
course whose credits courses registers.
*/
#[instrument(skip_all)]
#[utoipa::path(
    post,
    path = "/courses/external-targets",
    operation_id = "adminCreateExternalCreditTarget",
    tag = "credit-registration-admin",
    request_body = AdminExternalCreditTargetPayload,
    responses(
        (status = 200, description = "The new target's id", body = Uuid),
        (status = 422, description = "Invalid configuration, or a mooc.fi course that already has a target")
    )
)]
pub async fn admin_create_external_credit_target(
    user: AuthUser,
    pool: web::Data<PgPool>,
    payload: web::Json<AdminExternalCreditTargetPayload>,
) -> ControllerResult<web::Json<Uuid>> {
    let mut conn = pool.acquire().await?;
    let token = authorize_credit_registration_admin(&mut conn, user.id).await?;

    let reason = required_reason(&payload.reason)?;
    let configuration = target_configuration(&payload, None)?;

    let mut tx = conn.begin().await?;
    let id = external_credit_targets::insert(&mut tx, PKeyPolicy::Generate, &configuration).await?;
    record_target_action(
        &mut tx,
        CreditRegistrationAdminAction::ConfigureExternalCreditTarget,
        id,
        user.id,
        Some(reason),
        Some(serde_json::json!({ "change": "create", "after": configuration })),
    )
    .await?;
    tx.commit().await?;

    token.authorized_ok(web::Json(id))
}

/**
PUT `/api/v0/main-frontend/credit-registration-admin/courses/external-targets/{external_credit_target_id}`
- Replaces a mooc.fi target's configuration.
*/
#[instrument(skip_all, fields(external_credit_target_id = ?external_credit_target_id))]
#[utoipa::path(
    put,
    path = "/courses/external-targets/{external_credit_target_id}",
    operation_id = "adminUpdateExternalCreditTarget",
    tag = "credit-registration-admin",
    params(("external_credit_target_id" = Uuid, Path, description = "mooc.fi target id")),
    request_body = AdminExternalCreditTargetPayload,
    responses(
        (status = 200, description = "Saved"),
        (status = 422, description = "Invalid configuration, a mooc.fi course that already has a target, a cutoff change on a target with registrations, or a mooc.fi course change on a target with completions")
    )
)]
pub async fn admin_update_external_credit_target(
    user: AuthUser,
    pool: web::Data<PgPool>,
    external_credit_target_id: web::Path<Uuid>,
    payload: web::Json<AdminExternalCreditTargetPayload>,
) -> ControllerResult<web::Json<bool>> {
    let mut conn = pool.acquire().await?;
    let token = authorize_credit_registration_admin(&mut conn, user.id).await?;

    let reason = required_reason(&payload.reason)?;
    let id = *external_credit_target_id;

    let mut tx = conn.begin().await?;
    let before = external_credit_targets::get_by_id(&mut tx, id).await?;
    let configuration = target_configuration(&payload, Some(&before))?;
    // Moving the cutoff of a target with registrations is a hand-run procedure on both platforms.
    if configuration.delegated_at != before.delegated_at
        && external_credit_targets::has_credit_registrations(&mut tx, id).await?
    {
        return Err(controller_err!(
            BadRequest,
            "The cutoff cannot change once the target has registrations.".to_string()
        ));
    }
    // Its completions and their ledger rows were read from the old course.
    if configuration.moocfi_course_id != before.moocfi_course_id
        && external_credit_targets::has_completions(&mut tx, id).await?
    {
        return Err(controller_err!(
            BadRequest,
            "The mooc.fi course cannot change once the target has completions.".to_string()
        )
        .with_message_key(
            headless_lms_models::errors::MessageKey::ExternalCreditTargetMoocfiCourseFixed,
        ));
    }
    external_credit_targets::update(&mut tx, id, &configuration).await?;
    record_target_action(
        &mut tx,
        CreditRegistrationAdminAction::ConfigureExternalCreditTarget,
        id,
        user.id,
        Some(reason),
        Some(serde_json::json!({
            "change": "update",
            "before": before,
            "after": configuration,
        })),
    )
    .await?;
    tx.commit().await?;

    token.authorized_ok(web::Json(true))
}

/**
POST `/api/v0/main-frontend/credit-registration-admin/courses/external-targets/{external_credit_target_id}/delete`
- Soft-deletes a mooc.fi target, which withdraws its completions not yet submitted.
*/
#[instrument(skip_all, fields(external_credit_target_id = ?external_credit_target_id))]
#[utoipa::path(
    post,
    path = "/courses/external-targets/{external_credit_target_id}/delete",
    operation_id = "adminDeleteExternalCreditTarget",
    tag = "credit-registration-admin",
    params(("external_credit_target_id" = Uuid, Path, description = "mooc.fi target id")),
    request_body = AdminDeleteExternalCreditTargetPayload,
    responses(
        (status = 200, description = "Deleted"),
        (status = 422, description = "No reason given")
    )
)]
pub async fn admin_delete_external_credit_target(
    user: AuthUser,
    pool: web::Data<PgPool>,
    external_credit_target_id: web::Path<Uuid>,
    payload: web::Json<AdminDeleteExternalCreditTargetPayload>,
) -> ControllerResult<web::Json<bool>> {
    let mut conn = pool.acquire().await?;
    let token = authorize_credit_registration_admin(&mut conn, user.id).await?;

    let reason = required_reason(&payload.reason)?;
    let id = *external_credit_target_id;

    let mut tx = conn.begin().await?;
    let before = external_credit_targets::get_by_id(&mut tx, id).await?;
    external_credit_targets::delete(&mut tx, id).await?;
    record_target_action(
        &mut tx,
        CreditRegistrationAdminAction::ConfigureExternalCreditTarget,
        id,
        user.id,
        Some(reason),
        Some(serde_json::json!({ "change": "delete", "before": before })),
    )
    .await?;
    tx.commit().await?;

    token.authorized_ok(web::Json(true))
}

/**
POST `/api/v0/main-frontend/credit-registration-admin/courses/external-targets/{external_credit_target_id}/pause`
- Stops every phase from claiming this mooc.fi target's rows, freezing them where they stand.
*/
#[instrument(skip_all, fields(external_credit_target_id = ?external_credit_target_id))]
#[utoipa::path(
    post,
    path = "/courses/external-targets/{external_credit_target_id}/pause",
    operation_id = "adminPauseExternalCreditTarget",
    tag = "credit-registration-admin",
    params(("external_credit_target_id" = Uuid, Path, description = "mooc.fi target id")),
    request_body = AdminPauseCourseModulePayload,
    responses(
        (status = 200, description = "Paused"),
        (status = 422, description = "No reason given")
    )
)]
pub async fn admin_pause_external_credit_target(
    user: AuthUser,
    pool: web::Data<PgPool>,
    external_credit_target_id: web::Path<Uuid>,
    payload: web::Json<AdminPauseCourseModulePayload>,
) -> ControllerResult<web::Json<bool>> {
    let mut conn = pool.acquire().await?;
    let token = authorize_credit_registration_admin(&mut conn, user.id).await?;

    let reason = required_reason(&payload.reason)?;
    let id = *external_credit_target_id;

    let mut tx = conn.begin().await?;
    external_credit_targets::set_paused(
        &mut tx,
        id,
        Some(course_module_suotar_configurations::SuotarPause {
            paused_at: Utc::now(),
            paused_by_user_id: user.id,
            reason: Some(reason),
        }),
    )
    .await?;
    record_target_action(
        &mut tx,
        CreditRegistrationAdminAction::PauseExternalCreditTarget,
        id,
        user.id,
        Some(reason),
        None,
    )
    .await?;
    tx.commit().await?;

    token.authorized_ok(web::Json(true))
}

/**
POST `/api/v0/main-frontend/credit-registration-admin/courses/external-targets/{external_credit_target_id}/resume`
- Lets the phases claim this mooc.fi target's rows again.
*/
#[instrument(skip_all, fields(external_credit_target_id = ?external_credit_target_id))]
#[utoipa::path(
    post,
    path = "/courses/external-targets/{external_credit_target_id}/resume",
    operation_id = "adminResumeExternalCreditTarget",
    tag = "credit-registration-admin",
    params(("external_credit_target_id" = Uuid, Path, description = "mooc.fi target id")),
    request_body = AdminResumeCourseModulePayload,
    responses(
        (status = 200, description = "Resumed")
    )
)]
pub async fn admin_resume_external_credit_target(
    user: AuthUser,
    pool: web::Data<PgPool>,
    external_credit_target_id: web::Path<Uuid>,
    payload: web::Json<AdminResumeCourseModulePayload>,
) -> ControllerResult<web::Json<bool>> {
    let mut conn = pool.acquire().await?;
    let token = authorize_credit_registration_admin(&mut conn, user.id).await?;

    let id = *external_credit_target_id;

    let mut tx = conn.begin().await?;
    external_credit_targets::set_paused(&mut tx, id, None).await?;
    record_target_action(
        &mut tx,
        CreditRegistrationAdminAction::ResumeExternalCreditTarget,
        id,
        user.id,
        payload.reason.as_deref(),
        None,
    )
    .await?;
    tx.commit().await?;

    token.authorized_ok(web::Json(true))
}

/**
GET `/api/v0/main-frontend/credit-registration-admin/courses/external-targets/{external_credit_target_id}/codes`
- The live course codes of a mooc.fi target, lowest minimum tier first.
*/
#[instrument(skip_all, fields(external_credit_target_id = ?external_credit_target_id))]
#[utoipa::path(
    get,
    path = "/courses/external-targets/{external_credit_target_id}/codes",
    operation_id = "adminGetExternalCreditTargetCodes",
    tag = "credit-registration-admin",
    params(("external_credit_target_id" = Uuid, Path, description = "mooc.fi target id")),
    responses(
        (status = 200, description = "The target's codes", body = Vec<ExternalCreditTargetCode>)
    )
)]
pub async fn admin_get_external_credit_target_codes(
    user: AuthUser,
    pool: web::Data<PgPool>,
    external_credit_target_id: web::Path<Uuid>,
) -> ControllerResult<web::Json<Vec<ExternalCreditTargetCode>>> {
    let mut conn = pool.acquire().await?;
    let token = authorize_credit_registration_admin(&mut conn, user.id).await?;
    let target = external_credit_targets::get_by_id(&mut conn, *external_credit_target_id).await?;
    let codes = external_credit_target_codes::get_by_target_id(&mut conn, target.id).await?;
    token.authorized_ok(web::Json(codes))
}

/**
PUT `/api/v0/main-frontend/credit-registration-admin/courses/external-targets/{external_credit_target_id}/codes`
- Replaces the course codes of a mooc.fi target in one transaction: adds, updates and deletes
codes so the target has exactly the ones sent. Deleting a code withdraws its completions not yet
submitted.
*/
#[instrument(skip_all, fields(external_credit_target_id = ?external_credit_target_id))]
#[utoipa::path(
    put,
    path = "/courses/external-targets/{external_credit_target_id}/codes",
    operation_id = "adminSaveExternalCreditTargetCodes",
    tag = "credit-registration-admin",
    params(("external_credit_target_id" = Uuid, Path, description = "mooc.fi target id")),
    request_body = AdminExternalCreditTargetCodesPayload,
    responses(
        (status = 200, description = "Saved"),
        (status = 422, description = "No reason given, an invalid configuration, a course code twice, or a prerequisite that is not another code sent, has a higher minimum tier, or leads round in a circle")
    )
)]
pub async fn admin_save_external_credit_target_codes(
    user: AuthUser,
    pool: web::Data<PgPool>,
    external_credit_target_id: web::Path<Uuid>,
    payload: web::Json<AdminExternalCreditTargetCodesPayload>,
) -> ControllerResult<web::Json<bool>> {
    let mut conn = pool.acquire().await?;
    let token = authorize_credit_registration_admin(&mut conn, user.id).await?;

    let reason = required_reason(&payload.reason)?;
    let target_id = *external_credit_target_id;
    let codes = payload
        .codes
        .iter()
        .map(|code| Ok((code.id, code_configuration(code)?)))
        .collect::<Result<Vec<_>, ControllerError>>()?;
    require_valid_prerequisites(&codes)?;

    let mut tx = conn.begin().await?;
    external_credit_targets::get_by_id_for_update(&mut tx, target_id).await?;
    let live = external_credit_target_codes::get_by_target_id(&mut tx, target_id).await?;
    let live_by_id: HashMap<Uuid, &ExternalCreditTargetCode> =
        live.iter().map(|code| (code.id, code)).collect();
    let wanted: HashMap<Uuid, &ExternalCreditTargetCodeConfiguration> = codes
        .iter()
        .map(|(id, configuration)| (*id, configuration))
        .collect();
    let new_ids: Vec<Uuid> = codes
        .iter()
        .map(|(id, _)| *id)
        .filter(|id| !live_by_id.contains_key(id))
        .collect();
    if !external_credit_target_codes::get_by_ids_including_deleted(&mut tx, &new_ids)
        .await?
        .is_empty()
    {
        return Err(controller_err!(
            BadRequest,
            "A code sent belongs to another course or has been deleted.".to_string()
        ));
    }

    // Prerequisites that change are cleared first and set last, so no write in between sees a
    // cycle, a dependent of a deleted code, or a prerequisite not added yet.
    for code in &live {
        let wanted_prerequisite = wanted
            .get(&code.id)
            .and_then(|configuration| configuration.prerequisite_code_id);
        if code.prerequisite_code_id.is_some() && code.prerequisite_code_id != wanted_prerequisite {
            external_credit_target_codes::clear_prerequisite(&mut tx, code.id).await?;
        }
    }
    let audit = AuditCodeChange {
        target_id,
        actor_user_id: user.id,
        reason,
    };
    for code in live.iter().filter(|code| !wanted.contains_key(&code.id)) {
        external_credit_target_codes::delete(&mut tx, code.id).await?;
        audit
            .record(&mut tx, serde_json::json!({ "change": "delete_code", "external_credit_target_code_id": code.id, "before": code }))
            .await?;
    }
    for (id, configuration) in codes.iter().filter(|(id, _)| new_ids.contains(id)) {
        let without_prerequisite = ExternalCreditTargetCodeConfiguration {
            prerequisite_code_id: None,
            ..configuration.clone()
        };
        external_credit_target_codes::insert(
            &mut tx,
            PKeyPolicy::Fixed(*id),
            target_id,
            &without_prerequisite,
        )
        .await?;
        audit
            .record(&mut tx, serde_json::json!({ "change": "create_code", "external_credit_target_code_id": id, "after": configuration }))
            .await?;
    }
    for (id, configuration) in &codes {
        let before = live_by_id.get(id);
        let is_new = before.is_none();
        if before.is_some_and(|code| code.configuration() == *configuration)
            || (is_new && configuration.prerequisite_code_id.is_none())
        {
            continue;
        }
        external_credit_target_codes::update(&mut tx, *id, configuration).await?;
        if let Some(before) = before {
            audit
                .record(&mut tx, serde_json::json!({ "change": "update_code", "external_credit_target_code_id": id, "before": before, "after": configuration }))
                .await?;
        }
    }
    tx.commit().await?;

    token.authorized_ok(web::Json(true))
}

/// The audit record of one code change in [`admin_save_external_credit_target_codes`].
struct AuditCodeChange<'a> {
    target_id: Uuid,
    actor_user_id: Uuid,
    reason: &'a str,
}

impl AuditCodeChange<'_> {
    async fn record(
        &self,
        tx: &mut PgConnection,
        details: serde_json::Value,
    ) -> Result<(), ControllerError> {
        record_target_action(
            tx,
            CreditRegistrationAdminAction::ConfigureExternalCreditTarget,
            self.target_id,
            self.actor_user_id,
            Some(self.reason),
            Some(details),
        )
        .await
    }
}

/// Refuses a code sent twice, and a prerequisite that is not another of `codes`, that a completion
/// earning the dependent may not earn, or that leads round in a circle.
fn require_valid_prerequisites(
    codes: &[(Uuid, ExternalCreditTargetCodeConfiguration)],
) -> Result<(), ControllerError> {
    let find = |id: Uuid| codes.iter().find(|(other, _)| *other == id);
    for (index, (id, configuration)) in codes.iter().enumerate() {
        if codes[..index].iter().any(|(other, _)| other == id) {
            return Err(controller_err!(
                BadRequest,
                "The same code was sent twice.".to_string()
            ));
        }
        let Some(prerequisite_code_id) = configuration.prerequisite_code_id else {
            continue;
        };
        let Some((_, prerequisite)) =
            find(prerequisite_code_id).filter(|_| prerequisite_code_id != *id)
        else {
            return Err(controller_err!(
                BadRequest,
                "The prerequisite must be another code of the same course.".to_string()
            ));
        };
        // A completion that earns the dependent must be able to earn the prerequisite too.
        if !external_credit_target_codes::is_tier_earned(
            prerequisite.minimum_tier,
            configuration.minimum_tier,
        ) {
            return Err(controller_err!(
                BadRequest,
                "A prerequisite cannot need a higher tier than the code that waits for it."
                    .to_string()
            )
            .with_message_key(MessageKey::ExternalCreditTargetCodePrerequisiteTierAbove));
        }
        let mut next = Some(prerequisite_code_id);
        // Bounded: a cycle that misses this code is refused when one of its own codes is checked.
        for _ in 0..=codes.len() {
            let Some(step) = next else {
                break;
            };
            if step == *id {
                return Err(controller_err!(
                    BadRequest,
                    "The prerequisites of this course go round in a circle.".to_string()
                )
                .with_message_key(MessageKey::ExternalCreditTargetCodePrerequisitesCircular));
            }
            next = find(step).and_then(|(_, code)| code.prerequisite_code_id);
        }
    }
    Ok(())
}

/// The payload as a code configuration to store, trimmed and checked.
fn code_configuration(
    payload: &AdminExternalCreditTargetCodePayload,
) -> Result<ExternalCreditTargetCodeConfiguration, ControllerError> {
    if !(payload.ects_credits.is_finite() && payload.ects_credits > 0.0) {
        return Err(controller_err!(
            BadRequest,
            "ECTS credits must be more than zero.".to_string()
        ));
    }
    if payload.minimum_tier.is_some_and(|tier| tier < 0) {
        return Err(controller_err!(
            BadRequest,
            "The minimum tier cannot be negative.".to_string()
        ));
    }
    let uh_course_code = required_text(&payload.uh_course_code, "The course code")?;
    let mut equivalent_course_codes: Vec<String> = Vec::new();
    for equivalent in &payload.equivalent_course_codes {
        let equivalent = equivalent.trim();
        if equivalent.is_empty()
            || equivalent.eq_ignore_ascii_case(&uh_course_code)
            || equivalent_course_codes
                .iter()
                .any(|kept| kept.eq_ignore_ascii_case(equivalent))
        {
            continue;
        }
        equivalent_course_codes.push(equivalent.to_string());
    }
    Ok(ExternalCreditTargetCodeConfiguration {
        name: required_text(&payload.name, "The name")?,
        uh_course_code,
        minimum_tier: payload.minimum_tier,
        ects_credits: payload.ects_credits,
        grading: payload.grading,
        enrolment_link: enrolment_link(payload.enrolment_link.as_deref())?,
        prerequisite_code_id: payload.prerequisite_code_id,
        equivalent_course_codes,
        completes_as_partial_attainment: payload.completes_as_partial_attainment,
    })
}

/// `value` trimmed; refused when blank, naming `field` in the error.
fn required_text(value: &str, field: &str) -> Result<String, ControllerError> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(controller_err!(BadRequest, format!("{field} is required.")));
    }
    Ok(trimmed.to_string())
}

/// The link trimmed, `None` when blank. Students open it as a link, where a `javascript:` URL
/// would run as our page.
fn enrolment_link(link: Option<&str>) -> Result<Option<String>, ControllerError> {
    let Some(link) = link.map(str::trim).filter(|link| !link.is_empty()) else {
        return Ok(None);
    };
    if !url::Url::parse(link).is_ok_and(|url| url.scheme() == "https" && url.has_host()) {
        return Err(controller_err!(
            BadRequest,
            "The enrolment link must be a web address that starts with https://.".to_string()
        ));
    }
    Ok(Some(link.to_string()))
}

/// The payload as a configuration to store, trimmed and checked. `existing` keeps the time an
/// already enabled target was switched on.
fn target_configuration(
    payload: &AdminExternalCreditTargetPayload,
    existing: Option<&ExternalCreditTarget>,
) -> Result<ExternalCreditTargetConfiguration, ControllerError> {
    let language_code = required_text(&payload.language_code, "The language")?;
    if !is_ietf_language_code_like(&language_code) {
        return Err(controller_err!(
            BadRequest,
            "The language must be a language code such as fi or en-US.".to_string()
        ));
    }
    let moocfi_course_slug = required_text(&payload.moocfi_course_slug, "The mooc.fi course slug")?;
    if !is_plain_slug(&moocfi_course_slug) {
        return Err(controller_err!(
            BadRequest,
            "The mooc.fi course slug may only have letters, numbers, - and _.".to_string()
        ));
    }
    Ok(ExternalCreditTargetConfiguration {
        moocfi_course_id: payload.moocfi_course_id,
        moocfi_course_slug,
        name: required_text(&payload.name, "The name")?,
        language_code,
        delegated_at: payload.delegated_at,
        enabled_at: payload.enabled.then(|| {
            existing
                .and_then(|target| target.enabled_at)
                .unwrap_or_else(Utc::now)
        }),
    })
}

/// Whether `slug` can be put in a mooc.fi path as it is.
fn is_plain_slug(slug: &str) -> bool {
    slug.len() <= 255
        && slug
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

async fn record_target_action(
    tx: &mut PgConnection,
    action: CreditRegistrationAdminAction,
    external_credit_target_id: Uuid,
    actor_user_id: Uuid,
    reason: Option<&str>,
    details: Option<serde_json::Value>,
) -> Result<(), ControllerError> {
    record_action(
        tx,
        action,
        CreditRegistrationAdminActionTarget::ExternalCreditTarget,
        external_credit_target_id,
        actor_user_id,
        reason,
        details,
    )
    .await
}

async fn record_action(
    tx: &mut PgConnection,
    action: CreditRegistrationAdminAction,
    target: CreditRegistrationAdminActionTarget,
    target_id: Uuid,
    actor_user_id: Uuid,
    reason: Option<&str>,
    details: Option<serde_json::Value>,
) -> Result<(), ControllerError> {
    models::credit_registration_admin_actions::record(
        tx,
        &NewCreditRegistrationAdminAction {
            target_id: Some(target_id),
            reason: reason.map(str::to_string),
            details,
            ..NewCreditRegistrationAdminAction::new(
                action,
                target,
                actor_user_id,
                GLOBAL_ADMIN_ROLE,
            )
        },
    )
    .await?;
    Ok(())
}

pub fn _add_routes(cfg: &mut ServiceConfig) {
    cfg.route(
        "/courses",
        web::get().to(get_credit_registration_stats_by_course),
    )
    .route(
        "/courses/{course_or_target_id}/summary",
        web::get().to(get_credit_registration_course_summary),
    )
    .route(
        "/courses/{course_module_id}/pause",
        web::post().to(admin_pause_course_module_credit_registration),
    )
    .route(
        "/courses/{course_module_id}/resume",
        web::post().to(admin_resume_course_module_credit_registration),
    )
    .route(
        "/courses/{course_module_id}/partial-attainment",
        web::post().to(admin_set_course_module_partial_attainment),
    )
    .route(
        "/courses/external-targets",
        web::post().to(admin_create_external_credit_target),
    )
    .route(
        "/courses/external-targets/{external_credit_target_id}",
        web::put().to(admin_update_external_credit_target),
    )
    .route(
        "/courses/external-targets/{external_credit_target_id}/delete",
        web::post().to(admin_delete_external_credit_target),
    )
    .route(
        "/courses/external-targets/{external_credit_target_id}/pause",
        web::post().to(admin_pause_external_credit_target),
    )
    .route(
        "/courses/external-targets/{external_credit_target_id}/resume",
        web::post().to(admin_resume_external_credit_target),
    )
    .route(
        "/courses/external-targets/{external_credit_target_id}/codes",
        web::get().to(admin_get_external_credit_target_codes),
    )
    .route(
        "/courses/external-targets/{external_credit_target_id}/codes",
        web::put().to(admin_save_external_credit_target_codes),
    );
}
