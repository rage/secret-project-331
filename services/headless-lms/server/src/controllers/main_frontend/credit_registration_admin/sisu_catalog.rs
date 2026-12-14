//! The Sisu catalog checks as admins see them: one course code's Sisu setup and findings, the
//! stored Sisu documents behind them, and the checks' own health on the System tab.

use std::collections::BTreeSet;

use headless_lms_models::course_modules::course_code_match_key;
use headless_lms_models::credit_registration_admin_actions::{
    self, CreditRegistrationAdminAction, CreditRegistrationAdminActionTarget, GLOBAL_ADMIN_ROLE,
    NewCreditRegistrationAdminAction,
};
use headless_lms_models::library::sisu_catalog::checks::{
    CheckSpec, DegreeMethodSelection, degree_method_selection,
};
use headless_lms_models::library::sisu_catalog::documents::{CourseUnit, parse};
use headless_lms_models::sisu_api_calls::{self, SisuDailyCalls};
use headless_lms_models::sisu_catalog_codes::{self, SisuCatalogCheckOutcome, SisuCatalogCode};
use headless_lms_models::sisu_catalog_documents::{self, SisuDocumentKind, StoredSisuDocument};
use headless_lms_models::sisu_catalog_findings::{self, SisuCatalogFinding, SisuCheckCounts};
use headless_lms_models::sisu_tracked_realisations::{self, TrackedRealisation};
use serde_json::Value;
use utoipa::ToSchema;

use crate::prelude::*;

use super::authorize_credit_registration_admin;

/// A finding with what its check means.
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct SisuFindingView {
    #[serde(flatten)]
    pub finding: SisuCatalogFinding,
    pub spec: CheckSpec,
}

/// One course unit version as the stored copy has it.
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct SisuVersionSummary {
    pub id: String,
    pub group_id: Option<String>,
    pub code: Option<String>,
    pub name: Option<String>,
    /// `YYYY-MM-DD`; `None` is open-ended.
    pub validity_start: Option<String>,
    /// `YYYY-MM-DD`, exclusive; `None` is open-ended.
    pub validity_end: Option<String>,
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

    let key = course_code_match_key(&course_code);
    let codes = vec![key.clone()];
    let check = sisu_catalog_codes::get(&mut conn, Some(&codes))
        .await?
        .into_iter()
        .next();
    let findings = sisu_catalog_findings::get_open(&mut conn, Some(&codes))
        .await?
        .into_iter()
        .map(|finding| SisuFindingView {
            spec: finding.check_id.spec(),
            finding,
        })
        .collect();
    let tracked_realisations = sisu_tracked_realisations::get_for_codes(&mut conn, &codes).await?;
    let version_ids = check
        .as_ref()
        .map(|check| check.course_unit_ids.clone())
        .unwrap_or_default();
    let versions =
        sisu_catalog_documents::get_many(&mut conn, SisuDocumentKind::CourseUnit, &version_ids)
            .await?
            .iter()
            .filter_map(version_summary)
            .collect();
    let now = Utc::now();
    token.authorized_ok(web::Json(SisuCodeSetup {
        next_check_at: check.as_ref().map(|check| check.next_check_at(now)),
        course_code: key,
        check,
        findings,
        tracked_realisations,
        versions,
    }))
}

fn version_summary(stored: &StoredSisuDocument) -> Option<SisuVersionSummary> {
    let document = stored.document.as_ref()?;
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
    Some(SisuVersionSummary {
        id: stored.sisu_id.clone(),
        group_id: text("/groupId"),
        code: text("/code"),
        name,
        validity_start: text("/validityPeriod/startDate"),
        validity_end: text("/validityPeriod/endDate"),
        document_state: text("/documentState"),
        first_curriculum_period_id: text("/curriculumPeriodIds/0"),
        degree_method_selection: parse::<CourseUnit>("course unit", &stored.sisu_id, document)
            .ok()
            .map(|unit| degree_method_selection(&unit)),
    })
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
    let version_ids = sisu_catalog_codes::get(&mut conn, Some(&codes))
        .await?
        .into_iter()
        .next()
        .map(|check| check.course_unit_ids)
        .unwrap_or_default();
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

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct AdminSetSisuFindingReportedPayload {
    pub is_reported: bool,
}

/**
POST `/api/v0/main-frontend/credit-registration-admin/sisu-catalog/findings/{finding_id}/reported` -
Marks a finding as reported to study services, or takes the mark off. A reported finding stays
listed but stops counting toward the course configuration alert.
*/
#[instrument(skip_all, fields(finding_id = ?finding_id))]
#[utoipa::path(
    post,
    path = "/sisu-catalog/findings/{finding_id}/reported",
    operation_id = "adminSetSisuFindingReported",
    tag = "credit-registration-admin",
    params(("finding_id" = Uuid, Path, description = "The finding's id")),
    request_body = AdminSetSisuFindingReportedPayload,
    responses(
        (status = 200, description = "Saved", body = SisuCatalogFinding),
        (status = 404, description = "No such finding")
    )
)]
pub async fn admin_set_sisu_finding_reported(
    user: AuthUser,
    pool: web::Data<PgPool>,
    finding_id: web::Path<Uuid>,
    payload: web::Json<AdminSetSisuFindingReportedPayload>,
) -> ControllerResult<web::Json<SisuCatalogFinding>> {
    let mut conn = pool.acquire().await?;
    let token = authorize_credit_registration_admin(&mut conn, user.id).await?;

    let id = *finding_id;
    let mut tx = conn.begin().await?;
    let finding = sisu_catalog_findings::get_by_id(&mut tx, id).await?;
    sisu_catalog_findings::set_reported(&mut tx, id, payload.is_reported.then_some(user.id))
        .await?;
    credit_registration_admin_actions::record(
        &mut tx,
        &NewCreditRegistrationAdminAction {
            target_id: Some(id),
            details: Some(serde_json::json!({
                "course_code": finding.course_code,
                "check_id": finding.check_id,
                "subject_id": finding.subject_id,
            })),
            ..NewCreditRegistrationAdminAction::new(
                if payload.is_reported {
                    CreditRegistrationAdminAction::MarkSisuFindingReported
                } else {
                    CreditRegistrationAdminAction::ClearSisuFindingReported
                },
                CreditRegistrationAdminActionTarget::SisuCatalogFinding,
                user.id,
                GLOBAL_ADMIN_ROLE,
            )
        },
    )
    .await?;
    let finding = sisu_catalog_findings::get_by_id(&mut tx, id).await?;
    tx.commit().await?;
    token.authorized_ok(web::Json(finding))
}

#[derive(Debug, Deserialize, ToSchema, utoipa::IntoParams)]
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
        is_disabled: headless_lms_base::config::bool_env_false_by_default("SISU_CALLS_DISABLED"),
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
        "/sisu-catalog/findings/{finding_id}/reported",
        web::post().to(admin_set_sisu_finding_reported),
    )
    .route(
        "/sisu-catalog/system",
        web::get().to(get_sisu_catalog_system),
    );
}
