//! The Sisu catalog checks as admins see them: one course code's Sisu setup and findings, the
//! stored Sisu documents behind them, and the checks' own health on the System tab.

use std::collections::BTreeSet;

use chrono::NaiveDate;
use headless_lms_models::course_module_suotar_configurations;
use headless_lms_models::course_modules::course_code_match_key;
use headless_lms_models::library::sisu_catalog::checks::{
    CheckSpec, DegreeMethodSelection, RegistrationFacts, SisuCatalogCheck, SisuSubjectKind,
    bearing_on_registration, degree_method_selection,
};
use headless_lms_models::library::sisu_catalog::documents::{CourseUnit, Realisation, parse};
use headless_lms_models::sisu_api_calls::{self, SisuDailyCalls};
use headless_lms_models::sisu_catalog_codes::{self, SisuCatalogCheckOutcome, SisuCatalogCode};
use headless_lms_models::sisu_catalog_documents::{self, SisuDocumentKind, StoredSisuDocument};
use headless_lms_models::sisu_catalog_findings::{self, SisuCatalogFinding, SisuCheckCounts};
use headless_lms_models::sisu_tracked_realisations::{self, TrackedRealisation};
use headless_lms_utils::services::sisu::kori::KoriClient;
use serde_json::Value;
use utoipa::ToSchema;

use crate::prelude::*;

use super::authorize_credit_registration_admin;

/// A finding with how its check is handled.
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct SisuFindingView {
    #[serde(flatten)]
    pub finding: SisuCatalogFinding,
    pub spec: CheckSpec,
    /// For a version or completion method subject, the version's validity; `None` for other
    /// subjects and for a version with no stored copy.
    pub subject_validity: Option<SisuValidityPeriod>,
}

/// A Kori validity period, `YYYY-MM-DD` dates as Kori gives them; a missing date is open-ended.
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct SisuValidityPeriod {
    pub start_date: Option<String>,
    /// Exclusive.
    pub end_date: Option<String>,
}

/// One course unit version as the stored copy has it.
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct SisuVersionSummary {
    pub id: String,
    pub group_id: Option<String>,
    pub code: Option<String>,
    pub name: Option<String>,
    pub validity: SisuValidityPeriod,
    /// Valid today in Helsinki.
    pub is_current: bool,
    /// Kori's `documentState`, e.g. `ACTIVE` or `DRAFT`.
    pub document_state: Option<String>,
    /// For the staff link, which needs a curriculum period.
    pub first_curriculum_period_id: Option<String>,
    pub degree_method_selection: Option<DegreeMethodSelection>,
}

/// One course code's Sisu setup, as the last check stored it.
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct SisuCodeSetup {
    pub course_code: String,
    /// `None` when no module or mooc.fi code with this code has been checked yet.
    pub check: Option<SisuCatalogCode>,
    pub next_check_at: Option<DateTime<Utc>>,
    /// Open findings, confirmed and informational.
    pub findings: Vec<SisuFindingView>,
    pub tracked_realisations: Vec<TrackedRealisation>,
    pub versions: Vec<SisuVersionSummary>,
    /// Some module or mooc.fi code with this code expects its registrations to end as an
    /// assessment item attainment, which the checks about shared assessment items point to.
    pub completes_as_partial_attainment: bool,
}

/**
GET `/api/v0/main-frontend/credit-registration-admin/sisu-catalog/codes/{course_code}` - One course
code's Sisu setup: the last check, its open findings, tracked realisations and stored versions.
*/
#[instrument(skip_all)]
#[utoipa::path(
    get,
    path = "/sisu-catalog/codes/{course_code}",
    operation_id = "getSisuCodeSetup",
    tag = "credit-registration-admin",
    params(("course_code" = String, Path, description = "The course code")),
    responses((status = 200, description = "The code's Sisu setup", body = SisuCodeSetup))
)]
pub async fn get_sisu_code_setup(
    user: AuthUser,
    pool: web::Data<PgPool>,
    course_code: web::Path<String>,
) -> ControllerResult<web::Json<SisuCodeSetup>> {
    let mut conn = pool.acquire().await?;
    let token = authorize_credit_registration_admin(&mut conn, user.id).await?;

    let today = sisu_api_calls::helsinki_today(&mut conn).await?;
    let (setup, _) = load_code_setup(&mut conn, &course_code, false, today).await?;
    token.authorized_ok(web::Json(setup))
}

/// [`SisuCodeSetup`] for `course_code`, in any spelling, with its findings narrowed to confirmed
/// ones when `confirmed_only`, and the versions' stored copies that parse. `today` is Helsinki's.
async fn load_code_setup(
    conn: &mut PgConnection,
    course_code: &str,
    confirmed_only: bool,
    today: NaiveDate,
) -> ModelResult<(SisuCodeSetup, Vec<CourseUnit>)> {
    let key = course_code_match_key(course_code);
    let codes = vec![key.clone()];
    let check = sisu_catalog_codes::get(conn, Some(&codes))
        .await?
        .into_iter()
        .next();
    let tracked_realisations = sisu_tracked_realisations::get_for_codes(conn, &codes).await?;
    let version_ids = check
        .as_ref()
        .map(|check| check.course_unit_ids.clone())
        .unwrap_or_default();
    let mut units = Vec::new();
    let versions: Vec<SisuVersionSummary> =
        sisu_catalog_documents::get_many(conn, SisuDocumentKind::CourseUnit, &version_ids)
            .await?
            .iter()
            .filter_map(|stored| {
                let document = stored.document.as_ref()?;
                let unit = parse::<CourseUnit>("course unit", &stored.sisu_id, document).ok();
                let summary = version_summary(&stored.sisu_id, document, unit.as_ref(), today);
                units.extend(unit);
                Some(summary)
            })
            .collect();
    let findings = sisu_catalog_findings::get_open(conn, Some(&codes), confirmed_only)
        .await?
        .into_iter()
        .map(|finding| finding_view(finding, &versions))
        .collect();
    let completes_as_partial_attainment =
        course_module_suotar_configurations::get_course_codes_completing_as_partial_attainment(
            conn, &codes,
        )
        .await?
        .contains(&key);
    let now = Utc::now();
    let setup = SisuCodeSetup {
        completes_as_partial_attainment,
        next_check_at: check.as_ref().map(|check| check.next_check_at(now)),
        course_code: key,
        check,
        findings,
        tracked_realisations,
        versions,
    };
    Ok((setup, units))
}

fn finding_view(finding: SisuCatalogFinding, versions: &[SisuVersionSummary]) -> SisuFindingView {
    let spec = finding.check_id.spec();
    let version_id = match spec.subject_kind {
        SisuSubjectKind::CourseUnitVersion => Some(finding.subject_id.as_str()),
        SisuSubjectKind::CompletionMethod => finding
            .subject_id
            .split_once('#')
            .map(|(version_id, _)| version_id),
        _ => None,
    };
    let subject_validity = version_id.and_then(|id| {
        versions
            .iter()
            .find(|version| version.id == id)
            .map(|version| version.validity.clone())
    });
    SisuFindingView {
        finding,
        spec,
        subject_validity,
    }
}

/// `unit` is `document` parsed, when it parses.
fn version_summary(
    sisu_id: &str,
    document: &Value,
    unit: Option<&CourseUnit>,
    today: NaiveDate,
) -> SisuVersionSummary {
    let text = |pointer: &str| {
        document
            .pointer(pointer)
            .and_then(Value::as_str)
            .map(str::to_string)
    };
    let name = document.get("name").and_then(|name| {
        ["en", "fi", "sv"]
            .into_iter()
            .find_map(|language| name.get(language).and_then(Value::as_str))
            .map(str::to_string)
    });
    SisuVersionSummary {
        id: sisu_id.to_string(),
        group_id: text("/groupId"),
        code: text("/code"),
        name,
        validity: SisuValidityPeriod {
            start_date: text("/validityPeriod/startDate"),
            end_date: text("/validityPeriod/endDate"),
        },
        is_current: unit.is_some_and(|unit| unit.is_valid_on(today)),
        document_state: text("/documentState"),
        first_curriculum_period_id: text("/curriculumPeriodIds/0"),
        degree_method_selection: unit.map(degree_method_selection),
    }
}

/// A stored Sisu document, `None` in `document` when Sisu did not have it.
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct SisuRawDocument {
    pub kind: SisuDocumentKind,
    pub sisu_id: String,
    pub fetched_at: DateTime<Utc>,
    pub document: Option<Value>,
}

impl From<StoredSisuDocument> for SisuRawDocument {
    fn from(stored: StoredSisuDocument) -> Self {
        Self {
            kind: stored.kind,
            sisu_id: stored.sisu_id,
            fetched_at: stored.fetched_at,
            document: stored.document,
        }
    }
}

fn string_ids<'a>(values: impl Iterator<Item = &'a Value>) -> impl Iterator<Item = String> {
    values.filter_map(Value::as_str).map(str::to_string)
}

fn array<'a>(document: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    document
        .get(key)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
}

/**
GET `/api/v0/main-frontend/credit-registration-admin/sisu-catalog/codes/{course_code}/documents` -
Every stored Sisu document the code's last check used.
*/
#[instrument(skip_all)]
#[utoipa::path(
    get,
    path = "/sisu-catalog/codes/{course_code}/documents",
    operation_id = "getSisuCodeDocuments",
    tag = "credit-registration-admin",
    params(("course_code" = String, Path, description = "The course code")),
    responses((status = 200, description = "The stored documents", body = Vec<SisuRawDocument>))
)]
pub async fn get_sisu_code_documents(
    user: AuthUser,
    pool: web::Data<PgPool>,
    course_code: web::Path<String>,
) -> ControllerResult<web::Json<Vec<SisuRawDocument>>> {
    let mut conn = pool.acquire().await?;
    let token = authorize_credit_registration_admin(&mut conn, user.id).await?;

    let codes = vec![course_code_match_key(&course_code)];
    let mut version_ids = sisu_catalog_codes::get(&mut conn, Some(&codes))
        .await?
        .into_iter()
        .next()
        .map(|check| check.course_unit_ids)
        .unwrap_or_default();
    // Other course units sharing our items are not this code's versions, so only the finding
    // that used them names them.
    for finding in sisu_catalog_findings::get_open(&mut conn, Some(&codes), false).await? {
        if finding.check_id == SisuCatalogCheck::AssessmentItemUsedByOtherCourseUnit {
            version_ids.extend(string_ids(
                array(&finding.evidence, "courseUnits").filter_map(|unit| unit.get("courseUnitId")),
            ));
        }
    }
    version_ids.sort();
    version_ids.dedup();
    let versions =
        sisu_catalog_documents::get_many(&mut conn, SisuDocumentKind::CourseUnit, &version_ids)
            .await?;

    let mut item_ids = BTreeSet::new();
    let mut product_ids = BTreeSet::new();
    let mut person_ids = BTreeSet::new();
    let mut organisation_ids = BTreeSet::new();
    for version in &versions {
        product_ids.extend(version.linked_ids.iter().flatten().cloned());
        let Some(document) = &version.document else {
            continue;
        };
        for method in array(document, "completionMethods") {
            item_ids.extend(string_ids(array(method, "assessmentItemIds")));
        }
        person_ids.extend(string_ids(
            array(document, "responsibilityInfos").filter_map(|info| info.get("personId")),
        ));
        organisation_ids.extend(string_ids(
            array(document, "organisations").filter_map(|share| share.get("organisationId")),
        ));
    }
    let items = sisu_catalog_documents::get_many(
        &mut conn,
        SisuDocumentKind::AssessmentItem,
        &item_ids.into_iter().collect::<Vec<_>>(),
    )
    .await?;
    let mut realisation_ids: BTreeSet<String> = items
        .iter()
        .flat_map(|item| item.linked_ids.iter().flatten().cloned())
        .collect();
    realisation_ids.extend(
        sisu_tracked_realisations::get_for_codes(&mut conn, &codes)
            .await?
            .into_iter()
            .map(|tracked| tracked.realisation_id),
    );

    let mut documents: Vec<SisuRawDocument> = versions.into_iter().map(Into::into).collect();
    documents.extend(items.into_iter().map(Into::into));
    for (kind, ids) in [
        (SisuDocumentKind::CourseUnitRealisation, realisation_ids),
        (SisuDocumentKind::OpenUniversityProduct, product_ids),
        (SisuDocumentKind::Person, person_ids),
        (SisuDocumentKind::Organisation, organisation_ids),
    ] {
        let ids: Vec<String> = ids.into_iter().collect();
        documents.extend(
            sisu_catalog_documents::get_many(&mut conn, kind, &ids)
                .await?
                .into_iter()
                .map(Into::into),
        );
    }
    token.authorized_ok(web::Json(documents))
}

/**
GET `/api/v0/main-frontend/credit-registration-admin/sisu-catalog/documents/{kind}/{sisu_id}` - One
stored Sisu document.
*/
#[instrument(skip_all)]
#[utoipa::path(
    get,
    path = "/sisu-catalog/documents/{kind}/{sisu_id}",
    operation_id = "getSisuDocument",
    tag = "credit-registration-admin",
    params(
        ("kind" = SisuDocumentKind, Path, description = "What the document is"),
        ("sisu_id" = String, Path, description = "Sisu's id for it"),
    ),
    responses(
        (status = 200, description = "The stored document", body = SisuRawDocument),
        (status = 404, description = "Nothing stored under that id")
    )
)]
pub async fn get_sisu_document(
    user: AuthUser,
    pool: web::Data<PgPool>,
    path: web::Path<(SisuDocumentKind, String)>,
) -> ControllerResult<web::Json<SisuRawDocument>> {
    let mut conn = pool.acquire().await?;
    let token = authorize_credit_registration_admin(&mut conn, user.id).await?;

    let (kind, sisu_id) = path.into_inner();
    let stored = sisu_catalog_documents::get(&mut conn, kind, &sisu_id)
        .await?
        .ok_or_else(|| {
            controller_err!(
                NotFound,
                "No Sisu document is stored under that id.".to_string()
            )
        })?;
    token.authorized_ok(web::Json(stored.into()))
}

/// One Sisu catalog check and how it is handled. Its wording is in the frontend's translations.
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct SisuCheckDefinition {
    pub check_id: SisuCatalogCheck,
    pub spec: CheckSpec,
}

/**
GET `/api/v0/main-frontend/credit-registration-admin/sisu-catalog/checks` - Every Sisu catalog check,
confirmed and informational, in check order, so a view can list the checks that found nothing.
*/
#[instrument(skip_all)]
#[utoipa::path(
    get,
    path = "/sisu-catalog/checks",
    operation_id = "getSisuCatalogChecks",
    tag = "credit-registration-admin",
    responses((status = 200, description = "Every check", body = Vec<SisuCheckDefinition>))
)]
pub async fn get_sisu_catalog_checks(
    user: AuthUser,
    pool: web::Data<PgPool>,
) -> ControllerResult<web::Json<Vec<SisuCheckDefinition>>> {
    let mut conn = pool.acquire().await?;
    let token = authorize_credit_registration_admin(&mut conn, user.id).await?;

    let checks = SisuCatalogCheck::ALL
        .into_iter()
        .map(|check_id| SisuCheckDefinition {
            check_id,
            spec: check_id.spec(),
        })
        .collect();
    token.authorized_ok(web::Json(checks))
}

/// An open confirmed finding on a registration's course code, and how it bears on the registration.
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct RegistrationSisuFinding {
    #[serde(flatten)]
    pub finding: SisuFindingView,
    /// It affects students of the registration's enrolment kind, or the kind is not known.
    pub affects_student: bool,
    /// It accounts for where the registration is stuck: the missing course unit attainment of a
    /// partly registered row, or the error of a failed one.
    pub holds_up_registration: bool,
}

/// The Sisu setup of a registration's course code, for the registration's Sisu panel.
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct RegistrationSisuSetup {
    pub course_code: String,
    /// `None` when the code has not been checked yet.
    pub check: Option<SisuCatalogCode>,
    pub next_check_at: Option<DateTime<Utc>>,
    /// Open confirmed findings only; informational ones stay on the course page.
    pub findings: Vec<RegistrationSisuFinding>,
    pub versions: Vec<SisuVersionSummary>,
    /// The assessment item of the registration's realisation that one of `versions` holds.
    /// `None` without a realisation, or when no stored copy says.
    pub assessment_item_id: Option<String>,
    /// The version holding `assessment_item_id`, the one valid today when several do.
    pub assessment_item_course_unit_id: Option<String>,
}

/// What [`load_registration_sisu_setup`] needs to know about the registration.
pub(super) struct RegistrationSisuFacts<'a> {
    pub course_code: &'a str,
    pub realisation_id: Option<&'a str>,
    pub registration: RegistrationFacts<'a>,
}

/// [`RegistrationSisuSetup`] for one registration.
pub(super) async fn load_registration_sisu_setup(
    conn: &mut PgConnection,
    facts: &RegistrationSisuFacts<'_>,
) -> ModelResult<RegistrationSisuSetup> {
    let today = sisu_api_calls::helsinki_today(conn).await?;
    let (setup, units) = load_code_setup(conn, facts.course_code, true, today).await?;
    let findings = bearing_on_registration(
        setup.findings,
        |finding| finding.finding.check_id,
        &facts.registration,
    )
    .into_iter()
    .map(|(finding, bearing)| RegistrationSisuFinding {
        finding,
        affects_student: bearing.affects_student,
        holds_up_registration: bearing.holds_up_registration,
    })
    .collect();

    let (assessment_item_id, assessment_item_course_unit_id) = match facts.realisation_id {
        Some(realisation_id) => {
            realisation_item_and_version(conn, realisation_id, &units, today).await?
        }
        None => (None, None),
    };
    Ok(RegistrationSisuSetup {
        course_code: setup.course_code,
        check: setup.check,
        next_check_at: setup.next_check_at,
        findings,
        versions: setup.versions,
        assessment_item_id,
        assessment_item_course_unit_id,
    })
}

/// The realisation's assessment item that one of the code's `versions` holds, and that version.
async fn realisation_item_and_version(
    conn: &mut PgConnection,
    realisation_id: &str,
    versions: &[CourseUnit],
    today: NaiveDate,
) -> ModelResult<(Option<String>, Option<String>)> {
    let Some(realisation) = sisu_catalog_documents::get(
        conn,
        SisuDocumentKind::CourseUnitRealisation,
        realisation_id,
    )
    .await?
    .and_then(|stored| {
        parse::<Realisation>("realisation", &stored.sisu_id, stored.document.as_ref()?).ok()
    }) else {
        return Ok((None, None));
    };
    let held = realisation.assessment_item_ids.iter().find_map(|item_id| {
        versions
            .iter()
            .filter(|unit| unit.contains(item_id))
            .max_by_key(|unit| (unit.is_valid_on(today), unit.validity_period.start_date))
            .map(|unit| (item_id, unit))
    });
    Ok(match held {
        Some((item_id, unit)) => (
            Some(item_id.as_str().to_string()),
            Some(unit.id.as_str().to_string()),
        ),
        None => (
            realisation
                .assessment_item_ids
                .first()
                .map(|item_id| item_id.as_str().to_string()),
            None,
        ),
    })
}

#[derive(Debug, Deserialize, ToSchema, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct SisuCatalogSystemQuery {
    /// How many Helsinki days of calls to return, today included. Default 30.
    pub days: Option<i32>,
}

/// The Sisu catalog checks' own health.
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct SisuCatalogSystem {
    pub daily_calls: Vec<SisuDailyCalls>,
    pub background_calls_today: i64,
    pub daily_background_cap: i64,
    /// `SISU_CALLS_DISABLED` is set.
    pub is_disabled: bool,
    pub checked_code_count: i64,
    pub not_in_sisu_code_count: i64,
    pub could_not_check_code_count: i64,
    pub never_checked_code_count: i64,
    /// Over every code's last check.
    pub documents_fetched: i64,
    pub documents_reused: i64,
    pub check_counts: Vec<SisuCheckCounts>,
}

/**
GET `/api/v0/main-frontend/credit-registration-admin/sisu-catalog/system` - Calls to Sisu per day and
caller, the daily cap, how the codes' last checks went, and how often each check fires.
*/
#[instrument(skip_all)]
#[utoipa::path(
    get,
    path = "/sisu-catalog/system",
    operation_id = "getSisuCatalogSystem",
    tag = "credit-registration-admin",
    params(SisuCatalogSystemQuery),
    responses((status = 200, description = "The checks' health", body = SisuCatalogSystem))
)]
pub async fn get_sisu_catalog_system(
    user: AuthUser,
    pool: web::Data<PgPool>,
    kori_client: web::Data<KoriClient>,
    query: web::Query<SisuCatalogSystemQuery>,
) -> ControllerResult<web::Json<SisuCatalogSystem>> {
    let mut conn = pool.acquire().await?;
    let token = authorize_credit_registration_admin(&mut conn, user.id).await?;

    let days = query.days.unwrap_or(30).clamp(1, 90);
    let daily_calls = sisu_api_calls::get_daily_calls(&mut conn, days).await?;
    let background_calls_today = sisu_api_calls::count_background_calls_today(&mut conn).await?;
    let codes = sisu_catalog_codes::get(&mut conn, None).await?;
    let count_outcome = |outcome: Option<SisuCatalogCheckOutcome>| {
        codes
            .iter()
            .filter(|code| code.last_outcome == outcome)
            .count() as i64
    };
    let check_counts = sisu_catalog_findings::get_check_counts(&mut conn).await?;
    token.authorized_ok(web::Json(SisuCatalogSystem {
        daily_calls,
        background_calls_today,
        daily_background_cap: sisu_api_calls::DAILY_BACKGROUND_CAP,
        is_disabled: kori_client.is_disabled(),
        checked_code_count: count_outcome(Some(SisuCatalogCheckOutcome::Checked)),
        not_in_sisu_code_count: count_outcome(Some(SisuCatalogCheckOutcome::NotInSisu)),
        could_not_check_code_count: count_outcome(Some(SisuCatalogCheckOutcome::CouldNotCheck)),
        never_checked_code_count: count_outcome(None),
        documents_fetched: codes
            .iter()
            .map(|code| i64::from(code.documents_fetched_last_check))
            .sum(),
        documents_reused: codes
            .iter()
            .map(|code| i64::from(code.documents_reused_last_check))
            .sum(),
        check_counts,
    }))
}

pub fn _add_routes(cfg: &mut ServiceConfig) {
    cfg.route(
        "/sisu-catalog/codes/{course_code}",
        web::get().to(get_sisu_code_setup),
    )
    .route(
        "/sisu-catalog/codes/{course_code}/documents",
        web::get().to(get_sisu_code_documents),
    )
    .route(
        "/sisu-catalog/documents/{kind}/{sisu_id}",
        web::get().to(get_sisu_document),
    )
    .route(
        "/sisu-catalog/checks",
        web::get().to(get_sisu_catalog_checks),
    )
    .route(
        "/sisu-catalog/system",
        web::get().to(get_sisu_catalog_system),
    );
}
