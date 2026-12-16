//! The Sisu catalog checks: pure functions from one course code's stored documents, its tracked
//! realisations and its modules' settings to findings.
//!
//! "Our assessment items" are those of the code's active tracked realisations, so no check guesses
//! which item or version is the MOOC one. A code without one gets the code-level checks only.

use std::collections::{BTreeSet, HashMap};

use chrono::{NaiveDate, TimeDelta};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use utoipa::ToSchema;
use uuid::Uuid;

use super::documents::{
    AssessmentItem, AssessmentItemId, CourseUnit, CourseUnitGroupId, DocumentState, FlowState,
    Product, Realisation, RealisationId, StudyType, TypeOfRequire,
};
use crate::credit_registrations::{CreditRegistrationErrorCode, CreditRegistrationState};
use crate::library::credit_registration::enrolment_selection::credits_fit;
use crate::library::credit_registration::grade_mapping::{
    GradeScaleFamily, grade_scale_family, same_grade_scale,
};
use crate::library::credit_registration::sisu_rejection::SisuRejectionReason;

/// A tracked realisation counts as active this long after anyone last used it, even once its
/// activity period has ended.
pub const ACTIVE_TRACKED_REALISATION_WINDOW: TimeDelta = TimeDelta::days(30);
/// An open university product ending sooner than this is flagged, since MOOC students take months.
const PRODUCT_VALIDITY_WARNING: TimeDelta = TimeDelta::days(60);
/// An enrolment period ending this much before the activity period shuts out late starters.
const ENROLMENT_END_SLACK: TimeDelta = TimeDelta::days(7);

const RESPONSIBLE_TEACHER_ROLE: &str = "responsible-teacher";
const TEACHER_ROLE: &str = "teacher";
const RESPONSIBLE_ORGANISATION_ROLE: &str = "responsible-organisation";
const APPROVED_SUFFIX: &str = ":approved";
const LANGUAGE_URN_PREFIX: &str = "urn:code:language:";

/// One Sisu catalog check. Its rules are [`SisuCatalogCheck::spec`]; its wording is in the
/// frontend's translations, keyed by the snake_case name.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    PartialOrd,
    Ord,
    Serialize,
    Deserialize,
    sqlx::Type,
    ToSchema,
)]
#[sqlx(type_name = "sisu_catalog_check", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum SisuCatalogCheck {
    OpenUniversityMethodNotAutomatic,
    DegreeMethodNotAutomatic,
    NoResponsibleTeacher,
    CourseUnitNotActive,
    AssessmentItemNotActive,
    NoLiveRealisation,
    TrackedRealisationEnded,
    ProductOnOtherVersion,
    ModuleGradeScaleMismatch,
    MethodCreditsMismatch,
    OpenUniversityMethodWithoutProduct,
    ProductExcludesLiveRealisation,
    ProductValidityEndsSoon,
    CourseUnitNotApproved,
    BorrowedAssessmentItem,
    GradeScaleDiffers,
    StudyFieldCount,
    NoResponsibleOrganisation,
    AssessmentItemInSeveralVersions,
    LiveVersionsDiffer,
    RealisationOnOldVersion,
    SeveralCourseUnitGroups,
    RealisationCoverageGap,
    NoContinuousEnrolment,
    EnrolmentEndsEarly,
    RealisationWithoutTeacher,
    RealisationShared,
    CourseUnitInCooperationNetwork,
    RealisationInCooperationNetwork,
    StudyGroupRequired,
    UnexpectedRealisation,
    ModuleCreditsOutsideAssessmentItem,
    AttainmentLanguageNotAllowed,
    AssessmentItemUsedByOtherCourseUnit,
    MethodNeedsOtherAssessmentItems,
}

/// Whether a check is backed by a documented failure reason seen in real data, or only worth
/// watching. Only confirmed findings reach Needs attention, alerts and teachers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum CheckTier {
    Confirmed,
    Informational,
}

/// Who can fix what a check finds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum FixedBy {
    /// The course's Sisu setup, which study services maintain.
    StudyServices,
    /// The course module's settings here, which the teacher can change.
    CourseModuleSettings,
}

/// Which students a finding holds up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum AffectedStudents {
    All,
    Degree,
    OpenUniversity,
}

impl AffectedStudents {
    /// Whether a row whose enrolment kind is `kind` is affected; a row with no known kind is.
    pub fn includes_kind(self, kind: Option<&str>) -> bool {
        match (self, kind) {
            (Self::All, _) | (_, None) => true,
            (Self::Degree, Some(kind)) => is_degree_kind(kind),
            (Self::OpenUniversity, Some(kind)) => !is_degree_kind(kind),
        }
    }
}

/// Suotar's enrolment `kind` for a degree student; everything else is open university.
pub fn is_degree_kind(kind: &str) -> bool {
    kind.eq_ignore_ascii_case(crate::library::credit_registration::enrolment_selection::DEGREE_KIND)
}

/// What a finding's `subject_id` names. Each check has one kind of subject.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum SisuSubjectKind {
    CourseCode,
    CourseUnitVersion,
    /// `<course unit version id>#<method local id>`.
    CompletionMethod,
    AssessmentItem,
    Realisation,
    OpenUniversityProduct,
    /// A course module, or a mooc.fi target code.
    CreditUnit,
}

/// How a check is handled: who sees it, who fixes it, whom it holds up and what it is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
pub struct CheckSpec {
    pub tier: CheckTier,
    pub fixed_by: FixedBy,
    pub affects: AffectedStudents,
    pub subject_kind: SisuSubjectKind,
}

impl SisuCatalogCheck {
    pub const ALL: [Self; 35] = [
        Self::OpenUniversityMethodNotAutomatic,
        Self::DegreeMethodNotAutomatic,
        Self::NoResponsibleTeacher,
        Self::CourseUnitNotActive,
        Self::AssessmentItemNotActive,
        Self::NoLiveRealisation,
        Self::TrackedRealisationEnded,
        Self::ProductOnOtherVersion,
        Self::ModuleGradeScaleMismatch,
        Self::MethodCreditsMismatch,
        Self::OpenUniversityMethodWithoutProduct,
        Self::ProductExcludesLiveRealisation,
        Self::ProductValidityEndsSoon,
        Self::CourseUnitNotApproved,
        Self::BorrowedAssessmentItem,
        Self::GradeScaleDiffers,
        Self::StudyFieldCount,
        Self::NoResponsibleOrganisation,
        Self::AssessmentItemInSeveralVersions,
        Self::LiveVersionsDiffer,
        Self::RealisationOnOldVersion,
        Self::SeveralCourseUnitGroups,
        Self::RealisationCoverageGap,
        Self::NoContinuousEnrolment,
        Self::EnrolmentEndsEarly,
        Self::RealisationWithoutTeacher,
        Self::RealisationShared,
        Self::CourseUnitInCooperationNetwork,
        Self::RealisationInCooperationNetwork,
        Self::StudyGroupRequired,
        Self::UnexpectedRealisation,
        Self::ModuleCreditsOutsideAssessmentItem,
        Self::AttainmentLanguageNotAllowed,
        Self::AssessmentItemUsedByOtherCourseUnit,
        Self::MethodNeedsOtherAssessmentItems,
    ];

    /// Promoting a check is changing its tier here and deciding what it explains: see
    /// [`Self::holds_up_course_unit_attainment`], [`Self::explains_error_code`] and
    /// [`Self::explains_rejection`].
    pub const fn spec(self) -> CheckSpec {
        use AffectedStudents::{All, Degree, OpenUniversity};
        use CheckTier::{Confirmed, Informational};
        use FixedBy::{CourseModuleSettings, StudyServices};
        use SisuSubjectKind::{
            AssessmentItem, CompletionMethod, CourseCode, CourseUnitVersion, CreditUnit,
            OpenUniversityProduct, Realisation,
        };
        let (tier, fixed_by, affects, subject_kind) = match self {
            Self::OpenUniversityMethodNotAutomatic => (
                Confirmed,
                StudyServices,
                OpenUniversity,
                OpenUniversityProduct,
            ),
            Self::DegreeMethodNotAutomatic => (Confirmed, StudyServices, Degree, CompletionMethod),
            Self::NoResponsibleTeacher => (Confirmed, StudyServices, All, CourseUnitVersion),
            Self::CourseUnitNotActive => (Confirmed, StudyServices, All, CourseUnitVersion),
            Self::AssessmentItemNotActive => (Confirmed, StudyServices, All, AssessmentItem),
            Self::NoLiveRealisation => (Confirmed, StudyServices, All, AssessmentItem),
            Self::TrackedRealisationEnded => (Confirmed, StudyServices, All, Realisation),
            Self::ProductOnOtherVersion => (
                Confirmed,
                StudyServices,
                OpenUniversity,
                OpenUniversityProduct,
            ),
            Self::ModuleGradeScaleMismatch => (Confirmed, CourseModuleSettings, All, CreditUnit),
            Self::MethodCreditsMismatch => (Confirmed, StudyServices, All, CompletionMethod),
            Self::OpenUniversityMethodWithoutProduct => (
                Informational,
                StudyServices,
                OpenUniversity,
                CompletionMethod,
            ),
            Self::ProductExcludesLiveRealisation => (
                Informational,
                StudyServices,
                OpenUniversity,
                OpenUniversityProduct,
            ),
            Self::ProductValidityEndsSoon => (
                Informational,
                StudyServices,
                OpenUniversity,
                OpenUniversityProduct,
            ),
            Self::CourseUnitNotApproved => (Informational, StudyServices, All, CourseUnitVersion),
            Self::BorrowedAssessmentItem => (Informational, StudyServices, Degree, AssessmentItem),
            Self::GradeScaleDiffers => (Informational, StudyServices, All, AssessmentItem),
            Self::StudyFieldCount => (Informational, StudyServices, All, CourseUnitVersion),
            Self::NoResponsibleOrganisation => {
                (Informational, StudyServices, All, CourseUnitVersion)
            }
            Self::AssessmentItemInSeveralVersions => {
                (Informational, StudyServices, All, AssessmentItem)
            }
            Self::LiveVersionsDiffer => (Informational, StudyServices, All, CourseCode),
            Self::RealisationOnOldVersion => (Informational, StudyServices, All, AssessmentItem),
            Self::SeveralCourseUnitGroups => (Informational, StudyServices, All, CourseCode),
            Self::RealisationCoverageGap => (Informational, StudyServices, All, AssessmentItem),
            Self::NoContinuousEnrolment => (Informational, StudyServices, All, Realisation),
            Self::EnrolmentEndsEarly => (Informational, StudyServices, All, Realisation),
            Self::RealisationWithoutTeacher => (Informational, StudyServices, All, Realisation),
            Self::RealisationShared => (Informational, StudyServices, All, Realisation),
            Self::CourseUnitInCooperationNetwork => {
                (Informational, StudyServices, All, CourseUnitVersion)
            }
            Self::RealisationInCooperationNetwork => {
                (Informational, StudyServices, All, Realisation)
            }
            Self::StudyGroupRequired => (Informational, StudyServices, All, Realisation),
            Self::UnexpectedRealisation => (Informational, StudyServices, All, Realisation),
            Self::ModuleCreditsOutsideAssessmentItem => {
                (Informational, CourseModuleSettings, All, CreditUnit)
            }
            Self::AttainmentLanguageNotAllowed => {
                (Informational, CourseModuleSettings, All, CreditUnit)
            }
            Self::AssessmentItemUsedByOtherCourseUnit => {
                (Informational, StudyServices, All, AssessmentItem)
            }
            Self::MethodNeedsOtherAssessmentItems => {
                (Informational, StudyServices, All, CompletionMethod)
            }
        };
        CheckSpec {
            tier,
            fixed_by,
            affects,
            subject_kind,
        }
    }

    /// Whether a finding keeps Sisu from composing the course unit attainment once the assessment
    /// item attainment is in, leaving a registration partly registered. Decided for confirmed
    /// checks only.
    pub const fn holds_up_course_unit_attainment(self) -> bool {
        matches!(
            self,
            Self::OpenUniversityMethodNotAutomatic
                | Self::DegreeMethodNotAutomatic
                | Self::NoResponsibleTeacher
                | Self::CourseUnitNotActive
                | Self::ProductOnOtherVersion
                | Self::MethodCreditsMismatch
        )
    }

    /// Whether a finding accounts for Suotar refusing an attainment with `error_code` before it
    /// reached Sisu. Decided for confirmed checks only.
    pub const fn explains_error_code(self, error_code: CreditRegistrationErrorCode) -> bool {
        use CreditRegistrationErrorCode as Code;
        matches!(
            (self, error_code),
            (
                Self::ModuleGradeScaleMismatch,
                Code::NoGradeScaleMapping
                    | Code::InvalidGradeForGradeScale
                    | Code::GradeScaleMismatch
            )
        )
    }

    /// Whether a finding accounts for Sisu rejecting an attainment for `reason`. Decided for
    /// confirmed checks only.
    pub fn explains_rejection(self, reason: &SisuRejectionReason) -> bool {
        use SisuRejectionReason as Reason;
        matches!(
            (self, reason),
            (Self::NoResponsibleTeacher, Reason::ApproverRequired)
                | (
                    Self::CourseUnitNotActive,
                    Reason::CourseUnitNotActive | Reason::CourseUnitNotFound
                )
                | (
                    Self::AssessmentItemNotActive,
                    Reason::AssessmentItemNotActive | Reason::AssessmentItemNotFound
                )
                | (
                    Self::TrackedRealisationEnded,
                    Reason::CourseUnitRealisationNotFound
                )
        )
    }

    pub fn is_confirmed(self) -> bool {
        self.spec().tier == CheckTier::Confirmed
    }
}

/// A realisation our students use, as the checks see it.
#[derive(Debug, Clone)]
pub struct TrackedRealisationFacts {
    pub id: RealisationId,
    /// Seen within [`ACTIVE_TRACKED_REALISATION_WINDOW`].
    pub is_recently_seen: bool,
}

/// A module or mooc.fi code on the course code, with what its completions look like.
#[derive(Debug, Clone)]
pub struct CreditUnitFacts {
    pub id: Uuid,
    pub ects_credits: Option<f32>,
    /// Whether it has completions recently enough to say how it grades.
    pub has_recent_completions: bool,
    /// Whether any of those completions carries a numeric grade.
    pub has_numeric_grades: bool,
    /// The two-letter languages those completions were attained in.
    pub attainment_languages: Vec<String>,
}

/// Everything known about one course code: the stored documents and our own facts.
#[derive(Debug, Clone)]
pub struct CatalogSnapshot {
    pub course_code: String,
    pub today: NaiveDate,
    pub group_id: Option<CourseUnitGroupId>,
    /// Groups whose versions carry exactly this code.
    pub group_count: usize,
    /// The group's versions, then the versions found to contain our items from another group.
    pub course_units: Vec<CourseUnit>,
    /// Versions of other course units whose methods use an item the group's versions also use. A
    /// student enrolling through one gets the attainment recorded under that course unit.
    pub other_course_units: Vec<CourseUnit>,
    /// `None` when Sisu has no such item.
    pub assessment_items: HashMap<AssessmentItemId, Option<AssessmentItem>>,
    /// `None` when Sisu has no such realisation.
    pub realisations: HashMap<RealisationId, Option<Realisation>>,
    /// Each fetched item's realisations.
    pub realisations_by_item: HashMap<AssessmentItemId, Vec<RealisationId>>,
    pub products: Vec<Product>,
    pub tracked: Vec<TrackedRealisationFacts>,
    pub credit_units: Vec<CreditUnitFacts>,
}

/// One thing a check found, before it is stored.
#[derive(Debug, Clone, PartialEq)]
pub struct Finding {
    pub check: SisuCatalogCheck,
    /// See `sisu_catalog_findings.subject_id`.
    pub subject_id: String,
    pub evidence: Value,
}

impl CatalogSnapshot {
    fn realisation(&self, id: &RealisationId) -> Option<&Realisation> {
        self.realisations.get(id).and_then(Option::as_ref)
    }

    fn item(&self, id: &AssessmentItemId) -> Option<&AssessmentItem> {
        self.assessment_items.get(id).and_then(Option::as_ref)
    }

    /// The tracked realisations still in use: seen lately, or not yet ended.
    pub fn active_tracked(&self) -> Vec<&TrackedRealisationFacts> {
        self.tracked
            .iter()
            .filter(|tracked| {
                tracked.is_recently_seen
                    || self
                        .realisation(&tracked.id)
                        .is_some_and(|realisation| !realisation.has_ended_by(self.today))
            })
            .collect()
    }

    /// The assessment items of the active tracked realisations.
    pub fn our_items(&self) -> BTreeSet<AssessmentItemId> {
        self.active_tracked()
            .into_iter()
            .filter_map(|tracked| self.realisation(&tracked.id))
            .flat_map(|realisation| realisation.assessment_item_ids.iter().cloned())
            .collect()
    }

    /// The versions holding one of our items.
    pub fn our_versions(&self) -> Vec<&CourseUnit> {
        self.versions_holding(&self.our_items())
    }

    fn versions_holding(&self, items: &BTreeSet<AssessmentItemId>) -> Vec<&CourseUnit> {
        self.course_units
            .iter()
            .filter(|unit| items.iter().any(|item| unit.contains(item)))
            .collect()
    }

    /// The group's versions valid today.
    pub fn live_versions(&self) -> Vec<&CourseUnit> {
        self.group_versions()
            .filter(|unit| unit.is_valid_on(self.today))
            .collect()
    }

    fn group_versions(&self) -> impl Iterator<Item = &CourseUnit> {
        self.course_units
            .iter()
            .filter(|unit| unit.group_id.is_some() && unit.group_id == self.group_id)
    }

    /// The version a student finds today: the latest-starting one valid today, else the one that
    /// started last.
    pub fn current_version(&self) -> Option<&CourseUnit> {
        self.group_versions().max_by_key(|unit| {
            (
                unit.is_valid_on(self.today),
                unit.validity_period.start_date,
            )
        })
    }

    /// The versions the code-level checks look at: ours, or the current one when we have none.
    fn checked_versions<'a>(&'a self, ours: &Ours<'a>) -> Vec<&'a CourseUnit> {
        if ours.versions.is_empty() {
            self.current_version().into_iter().collect()
        } else {
            ours.versions.clone()
        }
    }

    fn live_realisations_of(&self, item: &AssessmentItemId) -> Vec<&Realisation> {
        self.realisations_by_item
            .get(item)
            .into_iter()
            .flatten()
            .filter_map(|id| self.realisation(id))
            .filter(|realisation| realisation.is_live_on(self.today))
            .collect()
    }
}

/// [`CatalogSnapshot::our_items`] and [`CatalogSnapshot::our_versions`], worked out once per run.
struct Ours<'a> {
    items: BTreeSet<AssessmentItemId>,
    versions: Vec<&'a CourseUnit>,
}

/// Every finding for one code.
pub fn run_checks(snapshot: &CatalogSnapshot) -> Vec<Finding> {
    let items = snapshot.our_items();
    let ours = Ours {
        versions: snapshot.versions_holding(&items),
        items,
    };
    let mut findings = Vec::new();
    check_versions(snapshot, &ours, &mut findings);
    check_methods(snapshot, &ours, &mut findings);
    check_items(snapshot, &ours, &mut findings);
    check_realisations(snapshot, &mut findings);
    check_products(snapshot, &ours, &mut findings);
    check_credit_units(snapshot, &ours, &mut findings);
    if snapshot.group_count > 1 {
        findings.push(Finding {
            check: SisuCatalogCheck::SeveralCourseUnitGroups,
            subject_id: snapshot.course_code.clone(),
            evidence: json!({ "groupCount": snapshot.group_count }),
        });
    }
    findings.sort_by(|a, b| (a.check, &a.subject_id).cmp(&(b.check, &b.subject_id)));
    findings.dedup_by(|a, b| a.check == b.check && a.subject_id == b.subject_id);
    findings
}

fn version_evidence(unit: &CourseUnit) -> Value {
    json!({ "courseUnitId": unit.id.as_str() })
}

fn check_versions(snapshot: &CatalogSnapshot, ours: &Ours<'_>, findings: &mut Vec<Finding>) {
    for unit in snapshot.checked_versions(ours) {
        let subject_id = unit.id.to_string();
        let has_responsible_teacher = unit.responsibility_infos.iter().any(|info| {
            info.role() == RESPONSIBLE_TEACHER_ROLE
                && info.person_id.is_some()
                && info.validity_period.period().contains(snapshot.today)
        });
        if !has_responsible_teacher {
            findings.push(Finding {
                check: SisuCatalogCheck::NoResponsibleTeacher,
                subject_id: subject_id.clone(),
                evidence: version_evidence(unit),
            });
        }
        if unit.document_state != DocumentState::Active {
            findings.push(Finding {
                check: SisuCatalogCheck::CourseUnitNotActive,
                subject_id: subject_id.clone(),
                evidence: json!({
                    "courseUnitId": unit.id.as_str(),
                    "documentState": format!("{:?}", unit.document_state),
                }),
            });
        }
        if !unit
            .approval_state
            .as_deref()
            .is_some_and(|state| state.ends_with(APPROVED_SUFFIX))
        {
            findings.push(Finding {
                check: SisuCatalogCheck::CourseUnitNotApproved,
                subject_id: subject_id.clone(),
                evidence: json!({
                    "courseUnitId": unit.id.as_str(),
                    "approvalState": unit.approval_state,
                }),
            });
        }
        if unit.study_fields.len() != 1 {
            findings.push(Finding {
                check: SisuCatalogCheck::StudyFieldCount,
                subject_id: subject_id.clone(),
                evidence: json!({
                    "courseUnitId": unit.id.as_str(),
                    "studyFieldCount": unit.study_fields.len(),
                }),
            });
        }
        let has_responsible_organisation = unit.organisations.iter().any(|organisation| {
            organisation
                .role_urn
                .ends_with(RESPONSIBLE_ORGANISATION_ROLE)
                && organisation.share.is_none_or(|share| share > 0.0)
        });
        if !has_responsible_organisation {
            findings.push(Finding {
                check: SisuCatalogCheck::NoResponsibleOrganisation,
                subject_id: subject_id.clone(),
                evidence: version_evidence(unit),
            });
        }
        if unit
            .cooperation_network_details
            .as_ref()
            .is_some_and(|details| !details.networks.is_empty())
        {
            findings.push(Finding {
                check: SisuCatalogCheck::CourseUnitInCooperationNetwork,
                subject_id,
                evidence: version_evidence(unit),
            });
        }
    }

    let live = snapshot.live_versions();
    if live.len() > 1 {
        let first = live[0];
        let differs = live.iter().skip(1).any(|unit| {
            unit.completion_methods.len() != first.completion_methods.len()
                || !optional_scales_match(
                    unit.grade_scale_id.as_deref(),
                    first.grade_scale_id.as_deref(),
                )
                || credit_bounds(unit) != credit_bounds(first)
        });
        if differs {
            findings.push(Finding {
                check: SisuCatalogCheck::LiveVersionsDiffer,
                subject_id: snapshot.course_code.clone(),
                evidence: json!({
                    "courseUnitIds": live.iter().map(|unit| unit.id.as_str()).collect::<Vec<_>>(),
                }),
            });
        }
    }
}

fn credit_bounds(unit: &CourseUnit) -> (Option<f64>, Option<f64>) {
    unit.credits
        .as_ref()
        .map_or((None, None), |credits| (credits.min, credits.max))
}

fn optional_scales_match(left: Option<&str>, right: Option<&str>) -> bool {
    match (left, right) {
        (Some(left), Some(right)) => same_grade_scale(left, right),
        (left, right) => left == right,
    }
}

fn check_methods(snapshot: &CatalogSnapshot, ours: &Ours<'_>, findings: &mut Vec<Finding>) {
    let our_items = &ours.items;
    for unit in &ours.versions {
        for method in &unit.completion_methods {
            if !our_items.iter().any(|item| method.contains(item)) {
                continue;
            }
            let method_evidence = json!({
                "courseUnitId": unit.id.as_str(),
                "methodLocalId": method.local_id,
                "automaticEvaluation": method.automatic_evaluation,
                "typeOfRequire": format!("{:?}", method.type_of_require),
            });
            let subject_id = format!(
                "{}#{}",
                unit.id,
                method.local_id.as_deref().unwrap_or_default()
            );
            let other_items: Vec<&AssessmentItemId> = method
                .assessment_item_ids
                .iter()
                .filter(|item| !our_items.contains(*item))
                .collect();
            if method.type_of_require == TypeOfRequire::AllSelectedRequired
                && !other_items.is_empty()
            {
                findings.push(Finding {
                    check: SisuCatalogCheck::MethodNeedsOtherAssessmentItems,
                    subject_id: subject_id.clone(),
                    evidence: json!({
                        "courseUnitId": unit.id.as_str(),
                        "methodLocalId": method.local_id,
                        "studyType": format!("{:?}", method.study_type),
                        "otherAssessmentItems": other_items.iter().map(|id| json!({
                            "assessmentItemId": id.as_str(),
                            "credits": snapshot.item(id).and_then(|item| item.credits.as_ref()).map(|credits| json!({ "min": credits.min, "max": credits.max })),
                        })).collect::<Vec<_>>(),
                    }),
                });
            }
            if method.study_type == StudyType::DegreeStudies && !method.is_automatic() {
                findings.push(Finding {
                    check: SisuCatalogCheck::DegreeMethodNotAutomatic,
                    subject_id: subject_id.clone(),
                    evidence: method_evidence.clone(),
                });
            }
            if method.study_type == StudyType::OpenUniversityStudies
                && method.is_automatic()
                && !snapshot.products.iter().any(|product| {
                    product.is_live_on(snapshot.today)
                        && product.course_unit_id.as_ref() == Some(&unit.id)
                        && product.completion_method_id == method.local_id
                })
            {
                findings.push(Finding {
                    check: SisuCatalogCheck::OpenUniversityMethodWithoutProduct,
                    subject_id: subject_id.clone(),
                    evidence: method_evidence.clone(),
                });
            }
            let item_credits: Option<f64> = method
                .assessment_item_ids
                .iter()
                .map(|id| {
                    snapshot
                        .item(id)
                        .and_then(|item| item.credits.as_ref())
                        .and_then(|credits| credits.min)
                })
                .sum();
            if let (Some(sum), Some(range)) = (item_credits, unit.credits.as_ref())
                && !credits_fit(Some(&range.range()), sum as f32)
            {
                findings.push(Finding {
                    check: SisuCatalogCheck::MethodCreditsMismatch,
                    subject_id,
                    evidence: json!({
                        "courseUnitId": unit.id.as_str(),
                        "methodLocalId": method.local_id,
                        "assessmentItemCredits": sum,
                        "courseUnitCredits": { "min": range.min, "max": range.max },
                    }),
                });
            }
        }
    }
}

fn check_items(snapshot: &CatalogSnapshot, ours: &Ours<'_>, findings: &mut Vec<Finding>) {
    let our_versions = &ours.versions;
    let live_versions = snapshot.live_versions();
    let current = snapshot.current_version();
    for item_id in &ours.items {
        let subject_id = item_id.to_string();
        let Some(item) = snapshot.item(item_id) else {
            if snapshot.assessment_items.contains_key(item_id) {
                findings.push(Finding {
                    check: SisuCatalogCheck::AssessmentItemNotActive,
                    subject_id,
                    evidence: json!({ "assessmentItemId": item_id.as_str(), "isInSisu": false }),
                });
            }
            continue;
        };
        if item.document_state != DocumentState::Active {
            findings.push(Finding {
                check: SisuCatalogCheck::AssessmentItemNotActive,
                subject_id: subject_id.clone(),
                evidence: json!({
                    "assessmentItemId": item_id.as_str(),
                    "documentState": format!("{:?}", item.document_state),
                }),
            });
        }
        if snapshot.live_realisations_of(item_id).is_empty() {
            findings.push(Finding {
                check: SisuCatalogCheck::NoLiveRealisation,
                subject_id: subject_id.clone(),
                evidence: json!({ "assessmentItemId": item_id.as_str() }),
            });
        }
        let holders: Vec<&&CourseUnit> = our_versions
            .iter()
            .filter(|unit| unit.contains(item_id))
            .collect();
        for unit in &holders {
            if item.primary_course_unit_group_id.is_some()
                && item.primary_course_unit_group_id != unit.group_id
            {
                findings.push(Finding {
                    check: SisuCatalogCheck::BorrowedAssessmentItem,
                    subject_id: subject_id.clone(),
                    evidence: json!({
                        "assessmentItemId": item_id.as_str(),
                        "courseUnitId": unit.id.as_str(),
                        "primaryCourseUnitGroupId": item.primary_course_unit_group_id.as_ref().map(|id| id.as_str()),
                    }),
                });
            }
            if let (Some(item_scale), Some(unit_scale)) = (
                item.grade_scale_id.as_deref(),
                unit.grade_scale_id.as_deref(),
            ) && !same_grade_scale(item_scale, unit_scale)
            {
                findings.push(Finding {
                    check: SisuCatalogCheck::GradeScaleDiffers,
                    subject_id: subject_id.clone(),
                    evidence: json!({
                        "assessmentItemId": item_id.as_str(),
                        "courseUnitId": unit.id.as_str(),
                        "assessmentItemGradeScaleId": item_scale,
                        "courseUnitGradeScaleId": unit_scale,
                    }),
                });
            }
        }
        let users: Vec<Value> = snapshot
            .other_course_units
            .iter()
            .filter(|unit| {
                unit.document_state == DocumentState::Active && unit.is_valid_on(snapshot.today)
            })
            .flat_map(|unit| {
                unit.completion_methods
                    .iter()
                    .filter(|method| method.contains(item_id))
                    .map(move |method| {
                        json!({
                            "courseUnitId": unit.id.as_str(),
                            "code": unit.code,
                            "methodLocalId": method.local_id,
                            "studyType": format!("{:?}", method.study_type),
                            "otherAssessmentItemIds": method
                                .assessment_item_ids
                                .iter()
                                .filter(|other| *other != item_id)
                                .map(AssessmentItemId::as_str)
                                .collect::<Vec<_>>(),
                            "courseUnitCredits": unit.credits.as_ref().map(|credits| json!({ "min": credits.min, "max": credits.max })),
                        })
                    })
            })
            .collect();
        if !users.is_empty() {
            findings.push(Finding {
                check: SisuCatalogCheck::AssessmentItemUsedByOtherCourseUnit,
                subject_id: subject_id.clone(),
                evidence: json!({
                    "assessmentItemId": item_id.as_str(),
                    "assessmentItemCredits": item.credits.as_ref().map(|credits| json!({ "min": credits.min, "max": credits.max })),
                    "courseUnits": users,
                }),
            });
        }
        let live_holders = live_versions
            .iter()
            .filter(|unit| unit.contains(item_id))
            .count();
        if live_holders > 1 {
            findings.push(Finding {
                check: SisuCatalogCheck::AssessmentItemInSeveralVersions,
                subject_id: subject_id.clone(),
                evidence: json!({ "assessmentItemId": item_id.as_str(), "liveVersionCount": live_holders }),
            });
        }
        if let Some(current) = current
            && !holders.is_empty()
            && !current.contains(item_id)
        {
            findings.push(Finding {
                check: SisuCatalogCheck::RealisationOnOldVersion,
                subject_id: subject_id.clone(),
                evidence: json!({
                    "assessmentItemId": item_id.as_str(),
                    "currentCourseUnitId": current.id.as_str(),
                    "courseUnitIds": holders.iter().map(|unit| unit.id.as_str()).collect::<Vec<_>>(),
                }),
            });
        }
        check_coverage_gaps(snapshot, item_id, findings);
    }
}

/// A later realisation starting after the previous one ended leaves new students with nothing to
/// enrol on in between.
fn check_coverage_gaps(
    snapshot: &CatalogSnapshot,
    item_id: &AssessmentItemId,
    findings: &mut Vec<Finding>,
) {
    let mut periods: Vec<(NaiveDate, Option<NaiveDate>)> = snapshot
        .realisations_by_item
        .get(item_id)
        .into_iter()
        .flatten()
        .filter_map(|id| snapshot.realisation(id))
        .filter(|realisation| {
            realisation.flow_state == FlowState::Published
                && realisation.document_state == DocumentState::Active
        })
        .filter_map(|realisation| {
            Some((
                realisation.activity_period.start_date?,
                realisation.activity_period.end_date,
            ))
        })
        .collect();
    periods.sort();
    let mut covered_until: Option<NaiveDate> = None;
    let mut started = false;
    for (start, end) in periods {
        if started
            && let Some(until) = covered_until
            && start > until
            && start > snapshot.today - TimeDelta::days(365)
        {
            findings.push(Finding {
                check: SisuCatalogCheck::RealisationCoverageGap,
                subject_id: item_id.to_string(),
                evidence: json!({
                    "assessmentItemId": item_id.as_str(),
                    "gapStart": until,
                    "gapEnd": start,
                }),
            });
            return;
        }
        started = true;
        covered_until = match (covered_until, end) {
            (_, None) => return,
            (None, Some(end)) => Some(end),
            (Some(until), Some(end)) => Some(until.max(end)),
        };
    }
}

fn check_realisations(snapshot: &CatalogSnapshot, findings: &mut Vec<Finding>) {
    let method_items: BTreeSet<&AssessmentItemId> = snapshot
        .group_versions()
        .flat_map(|unit| unit.completion_methods.iter())
        .flat_map(|method| method.assessment_item_ids.iter())
        .collect();
    for tracked in snapshot.active_tracked() {
        let subject_id = tracked.id.to_string();
        let Some(realisation) = snapshot.realisation(&tracked.id) else {
            if snapshot.realisations.contains_key(&tracked.id) {
                findings.push(Finding {
                    check: SisuCatalogCheck::TrackedRealisationEnded,
                    subject_id,
                    evidence: json!({ "realisationId": tracked.id.as_str(), "isInSisu": false }),
                });
            }
            continue;
        };
        let evidence = json!({ "realisationId": realisation.id.as_str() });
        if matches!(
            realisation.flow_state,
            FlowState::Cancelled | FlowState::Archived
        ) || realisation.document_state != DocumentState::Active
        {
            findings.push(Finding {
                check: SisuCatalogCheck::TrackedRealisationEnded,
                subject_id: subject_id.clone(),
                evidence: json!({
                    "realisationId": realisation.id.as_str(),
                    "flowState": format!("{:?}", realisation.flow_state),
                    "documentState": format!("{:?}", realisation.document_state),
                }),
            });
        }
        if realisation.continuous_enrolment != Some(true) {
            findings.push(Finding {
                check: SisuCatalogCheck::NoContinuousEnrolment,
                subject_id: subject_id.clone(),
                evidence: evidence.clone(),
            });
        }
        if let (Some(enrolment_end), Some(activity_end)) = (
            realisation
                .enrolment_period
                .as_ref()
                .and_then(|period| period.end_date_time),
            realisation.activity_period.end_date,
        ) && enrolment_end.date() + ENROLMENT_END_SLACK < activity_end
        {
            findings.push(Finding {
                check: SisuCatalogCheck::EnrolmentEndsEarly,
                subject_id: subject_id.clone(),
                evidence: json!({
                    "realisationId": realisation.id.as_str(),
                    "enrolmentEnd": enrolment_end,
                    "activityEnd": activity_end,
                }),
            });
        }
        let has_teacher = realisation.responsibility_infos.iter().any(|info| {
            matches!(info.role(), RESPONSIBLE_TEACHER_ROLE | TEACHER_ROLE)
                && info.person_id.is_some()
        });
        if !has_teacher {
            findings.push(Finding {
                check: SisuCatalogCheck::RealisationWithoutTeacher,
                subject_id: subject_id.clone(),
                evidence: evidence.clone(),
            });
        }
        if realisation.assessment_item_ids.len() > 1 {
            findings.push(Finding {
                check: SisuCatalogCheck::RealisationShared,
                subject_id: subject_id.clone(),
                evidence: json!({
                    "realisationId": realisation.id.as_str(),
                    "assessmentItemIds": realisation.assessment_item_ids.iter().map(|id| id.as_str()).collect::<Vec<_>>(),
                }),
            });
        }
        if realisation
            .cooperation_network_details
            .as_ref()
            .is_some_and(|details| !details.networks.is_empty())
        {
            findings.push(Finding {
                check: SisuCatalogCheck::RealisationInCooperationNetwork,
                subject_id: subject_id.clone(),
                evidence: evidence.clone(),
            });
        }
        if realisation
            .study_group_sets
            .iter()
            .any(|set| set.sub_group_range.min.is_some_and(|min| min > 0))
        {
            findings.push(Finding {
                check: SisuCatalogCheck::StudyGroupRequired,
                subject_id: subject_id.clone(),
                evidence: evidence.clone(),
            });
        }
        if !realisation
            .assessment_item_ids
            .iter()
            .any(|item| method_items.contains(item))
        {
            findings.push(Finding {
                check: SisuCatalogCheck::UnexpectedRealisation,
                subject_id,
                evidence,
            });
        }
    }
}

fn check_products(snapshot: &CatalogSnapshot, ours: &Ours<'_>, findings: &mut Vec<Finding>) {
    let our_items = &ours.items;
    if our_items.is_empty() {
        return;
    }
    let units: HashMap<_, &CourseUnit> = snapshot
        .course_units
        .iter()
        .map(|unit| (&unit.id, unit))
        .collect();
    for product in snapshot
        .products
        .iter()
        .filter(|product| product.is_live_on(snapshot.today))
    {
        let subject_id = product.id.to_string();
        let Some(unit) = product.course_unit_id.as_ref().and_then(|id| units.get(id)) else {
            continue;
        };
        let holds_our_item = our_items.iter().any(|item| unit.contains(item));
        if !holds_our_item {
            findings.push(Finding {
                check: SisuCatalogCheck::ProductOnOtherVersion,
                subject_id: subject_id.clone(),
                evidence: json!({
                    "productId": product.id.as_str(),
                    "courseUnitId": unit.id.as_str(),
                    "ourCourseUnitIds": ours.versions.iter().map(|unit| unit.id.as_str()).collect::<Vec<_>>(),
                }),
            });
            continue;
        }
        if let Some(method) = product
            .completion_method_id
            .as_deref()
            .and_then(|local_id| unit.method(local_id))
            && our_items.iter().any(|item| method.contains(item))
            && !method.is_automatic()
        {
            findings.push(Finding {
                check: SisuCatalogCheck::OpenUniversityMethodNotAutomatic,
                subject_id: subject_id.clone(),
                evidence: json!({
                    "productId": product.id.as_str(),
                    "courseUnitId": unit.id.as_str(),
                    "methodLocalId": method.local_id,
                    "automaticEvaluation": method.automatic_evaluation,
                }),
            });
        }
        for constraint in &product.enrolment_constraints {
            let Some(item) = constraint
                .assessment_item_id
                .as_ref()
                .filter(|item| our_items.contains(item))
            else {
                continue;
            };
            if constraint.allowed_course_unit_realisation_ids.is_empty() {
                continue;
            }
            let missing: Vec<&str> = snapshot
                .live_realisations_of(item)
                .into_iter()
                .filter(|realisation| {
                    !constraint
                        .allowed_course_unit_realisation_ids
                        .contains(&realisation.id)
                })
                .map(|realisation| realisation.id.as_str())
                .collect();
            if !missing.is_empty() {
                findings.push(Finding {
                    check: SisuCatalogCheck::ProductExcludesLiveRealisation,
                    subject_id: subject_id.clone(),
                    evidence: json!({
                        "productId": product.id.as_str(),
                        "assessmentItemId": item.as_str(),
                        "excludedRealisationIds": missing,
                    }),
                });
            }
        }
        if let Some(end) = product.validity_period.end_date
            && end < snapshot.today + PRODUCT_VALIDITY_WARNING
        {
            findings.push(Finding {
                check: SisuCatalogCheck::ProductValidityEndsSoon,
                subject_id,
                evidence: json!({ "productId": product.id.as_str(), "validityEnd": end }),
            });
        }
    }
}

fn check_credit_units(snapshot: &CatalogSnapshot, ours: &Ours<'_>, findings: &mut Vec<Finding>) {
    let items: Vec<&AssessmentItem> = ours
        .items
        .iter()
        .filter_map(|id| snapshot.item(id))
        .collect();
    let fallback_scale = snapshot
        .current_version()
        .and_then(|unit| unit.grade_scale_id.as_deref());
    for unit in &snapshot.credit_units {
        let subject_id = unit.id.to_string();
        for item in &items {
            let scale = item.grade_scale_id.as_deref().or(fallback_scale);
            let needs_numeric =
                scale.map(grade_scale_family) == Some(Some(GradeScaleFamily::Numeric));
            let is_unknown_scale = scale.is_some_and(|scale| grade_scale_family(scale).is_none());
            if unit.has_recent_completions
                && ((needs_numeric && !unit.has_numeric_grades) || is_unknown_scale)
            {
                findings.push(Finding {
                    check: SisuCatalogCheck::ModuleGradeScaleMismatch,
                    subject_id: subject_id.clone(),
                    evidence: json!({
                        "creditUnitId": unit.id,
                        "assessmentItemId": item.id.as_str(),
                        "gradeScaleId": scale,
                    }),
                });
            }
            if let (Some(ects), Some(credits)) = (unit.ects_credits, item.credits.as_ref())
                && !credits_fit(Some(&credits.range()), ects)
            {
                findings.push(Finding {
                    check: SisuCatalogCheck::ModuleCreditsOutsideAssessmentItem,
                    subject_id: subject_id.clone(),
                    evidence: json!({
                        "creditUnitId": unit.id,
                        "assessmentItemId": item.id.as_str(),
                        "ectsCredits": ects,
                        "assessmentItemCredits": { "min": credits.min, "max": credits.max },
                    }),
                });
            }
            let allowed: Vec<&str> = item
                .possible_attainment_languages
                .iter()
                .filter_map(|urn| urn.strip_prefix(LANGUAGE_URN_PREFIX))
                .collect();
            let not_allowed: Vec<&str> = unit
                .attainment_languages
                .iter()
                .map(String::as_str)
                .filter(|language| !allowed.contains(language))
                .collect();
            if !not_allowed.is_empty() {
                findings.push(Finding {
                    check: SisuCatalogCheck::AttainmentLanguageNotAllowed,
                    subject_id: subject_id.clone(),
                    evidence: json!({
                        "creditUnitId": unit.id,
                        "assessmentItemId": item.id.as_str(),
                        "languages": not_allowed,
                    }),
                });
            }
        }
    }
}

/// How Sisu chooses a method for a degree student on one version, shown as a fact rather than a
/// finding: it held on every version we sampled.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct DegreeMethodSelection {
    pub degree_method_count: usize,
    /// Some degree method can be told apart from every other method a degree student could use by
    /// its items, so Sisu can compose the attainment without the student's plan picking it. Open
    /// university methods never compete: Sisu picks between the two kinds by the study right.
    pub has_unambiguous_degree_method: bool,
}

/// See [`DegreeMethodSelection`].
pub fn degree_method_selection(unit: &CourseUnit) -> DegreeMethodSelection {
    let degree_student_methods: Vec<_> = unit
        .completion_methods
        .iter()
        .filter(|method| method.study_type != StudyType::OpenUniversityStudies)
        .collect();
    let has_unambiguous_degree_method = degree_student_methods
        .iter()
        .filter(|method| method.study_type == StudyType::DegreeStudies && method.is_automatic())
        .any(|method| {
            method.assessment_item_ids.iter().all(|item| {
                degree_student_methods
                    .iter()
                    .filter(|other| other.contains(item))
                    .count()
                    == 1
            })
        });
    DegreeMethodSelection {
        degree_method_count: unit
            .completion_methods
            .iter()
            .filter(|method| method.study_type == StudyType::DegreeStudies)
            .count(),
        has_unambiguous_degree_method,
    }
}

#[cfg(test)]
mod tests {
    use chrono::{TimeZone, Utc};

    use super::*;
    use crate::library::sisu_catalog::documents::RealisationId;
    use crate::library::sisu_catalog::fixtures::{FIXTURES, SHARED_ITEM_CODE};
    use crate::library::sisu_catalog::snapshot::{StoredCatalog, build_snapshot};

    fn snapshot(course_code: &str, credit_units: Vec<CreditUnitFacts>) -> CatalogSnapshot {
        let code = FIXTURES.code(course_code).expect("fixture code");
        let now = Utc.with_ymd_and_hms(2026, 12, 14, 12, 0, 0).unwrap();
        let documents = code.stored_documents(now);
        build_snapshot(StoredCatalog {
            course_code,
            today: now.date_naive(),
            group_id: Some(&code.group_id),
            group_count: 1,
            documents: &documents,
            tracked: code
                .tracked_realisation_ids
                .iter()
                .map(|id| TrackedRealisationFacts {
                    id: RealisationId(id.clone()),
                    is_recently_seen: true,
                })
                .collect(),
            credit_units,
        })
        .expect("fixtures parse")
    }

    fn pass_fail_module() -> CreditUnitFacts {
        CreditUnitFacts {
            id: Uuid::nil(),
            ects_credits: Some(5.0),
            has_recent_completions: true,
            has_numeric_grades: false,
            attainment_languages: vec!["en".to_string()],
        }
    }

    fn confirmed(course_code: &str) -> Vec<SisuCatalogCheck> {
        run_checks(&snapshot(course_code, vec![pass_fail_module()]))
            .into_iter()
            .map(|finding| finding.check)
            .filter(|check| check.is_confirmed())
            .collect()
    }

    #[test]
    fn the_healthy_code_has_no_confirmed_finding() {
        assert_eq!(confirmed("MOCK100"), Vec::new());
    }

    #[test]
    fn each_broken_code_trips_its_check() {
        use SisuCatalogCheck::*;
        for (code, check) in [
            ("MOCK101", OpenUniversityMethodNotAutomatic),
            ("MOCK102", DegreeMethodNotAutomatic),
            ("MOCK103", NoResponsibleTeacher),
            ("MOCK104", CourseUnitNotActive),
            ("MOCK105", AssessmentItemNotActive),
            ("MOCK106", NoLiveRealisation),
            ("MOCK107", TrackedRealisationEnded),
            ("MOCK108", ProductOnOtherVersion),
            ("MOCK109", ModuleGradeScaleMismatch),
            ("MOCK110", MethodCreditsMismatch),
        ] {
            assert!(
                confirmed(code).contains(&check),
                "{code} should trip {check:?}"
            );
        }
    }

    #[test]
    fn a_code_without_tracked_realisations_gets_code_level_checks_only() {
        let mut no_teacher = snapshot("MOCK103", Vec::new());
        no_teacher.tracked.clear();
        let mut not_automatic = snapshot("MOCK102", Vec::new());
        not_automatic.tracked.clear();
        assert!(
            run_checks(&no_teacher)
                .iter()
                .any(|finding| finding.check == SisuCatalogCheck::NoResponsibleTeacher)
        );
        assert!(run_checks(&not_automatic).is_empty());
    }

    #[test]
    fn sisu_picks_the_degree_method_only_when_its_items_are_its_own() {
        let healthy = snapshot("MOCK100", Vec::new());
        let unit = healthy.current_version().expect("current version");
        let selection = degree_method_selection(unit);
        assert_eq!(selection.degree_method_count, 1);
        assert!(selection.has_unambiguous_degree_method);

        let mut two_degree_methods = unit.clone();
        for method in &mut two_degree_methods.completion_methods {
            method.study_type = StudyType::DegreeStudies;
        }
        let selection = degree_method_selection(&two_degree_methods);
        assert_eq!(selection.degree_method_count, 2);
        assert!(!selection.has_unambiguous_degree_method);
    }

    #[test]
    fn an_item_shared_with_another_course_unit_trips_both_shared_item_checks() {
        let checks: Vec<SisuCatalogCheck> = run_checks(&snapshot(SHARED_ITEM_CODE, Vec::new()))
            .into_iter()
            .map(|finding| finding.check)
            .collect();
        assert!(checks.contains(&SisuCatalogCheck::AssessmentItemUsedByOtherCourseUnit));
        assert!(!checks.contains(&SisuCatalogCheck::MethodNeedsOtherAssessmentItems));
        assert!(!checks.contains(&SisuCatalogCheck::BorrowedAssessmentItem));
        assert_eq!(confirmed(SHARED_ITEM_CODE), Vec::new());
    }

    #[test]
    fn the_course_unit_using_the_item_sees_its_method_needing_other_items() {
        let mut other_side = snapshot(SHARED_ITEM_CODE, Vec::new());
        std::mem::swap(
            &mut other_side.course_units,
            &mut other_side.other_course_units,
        );
        other_side.group_id = other_side.course_units[0].group_id.clone();
        let checks: Vec<SisuCatalogCheck> = run_checks(&other_side)
            .into_iter()
            .map(|finding| finding.check)
            .collect();
        assert!(checks.contains(&SisuCatalogCheck::MethodNeedsOtherAssessmentItems));
        assert!(checks.contains(&SisuCatalogCheck::AssessmentItemUsedByOtherCourseUnit));
    }
}

/// Why a partly registered row may be stuck, as far as the stored catalog tells.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(tag = "cause", rename_all = "snake_case")]
pub enum SisuRowCause {
    /// Open confirmed findings on the row's code that hold up the course unit attainment of
    /// students of the row's kind.
    KnownProblem {
        check_ids: Vec<SisuCatalogCheck>,
    },
    /// A degree row on a code whose current version has no degree method Sisu picks by itself:
    /// the course unit waits for the student's study plan.
    AwaitingStudyPlan,
    Unknown,
}

/// See [`SisuRowCause`]. `open_checks` are the code's open findings' checks; `degree_needs_plan`
/// is whether the code's current version lacks an unambiguous degree method.
pub fn row_cause(
    enrolment_kind: Option<&str>,
    open_checks: &[SisuCatalogCheck],
    degree_needs_plan: bool,
) -> SisuRowCause {
    let check_ids: Vec<SisuCatalogCheck> = SisuCatalogCheck::ALL
        .into_iter()
        .filter(|check| {
            open_checks.contains(check)
                && check.is_confirmed()
                && check.holds_up_course_unit_attainment()
                && check.spec().affects.includes_kind(enrolment_kind)
        })
        .collect();
    if !check_ids.is_empty() {
        SisuRowCause::KnownProblem { check_ids }
    } else if degree_needs_plan && enrolment_kind.is_some_and(is_degree_kind) {
        SisuRowCause::AwaitingStudyPlan
    } else {
        SisuRowCause::Unknown
    }
}

/// The checks among `open` that account for a registration stopping with `error_code`, as
/// [`SisuCatalogCheck::explains_error_code`] and [`SisuCatalogCheck::explains_rejection`] decide.
/// For a Sisu rejection it is empty unless they account for every reason Sisu gave, so a row that
/// also needs something else is never put down to the course setup.
pub fn checks_explaining_error(
    open: &[SisuCatalogCheck],
    error_code: Option<CreditRegistrationErrorCode>,
    rejection_reasons: &[SisuRejectionReason],
) -> Vec<SisuCatalogCheck> {
    let Some(error_code) = error_code else {
        return Vec::new();
    };
    if error_code != CreditRegistrationErrorCode::SisuValidationFailed {
        return open
            .iter()
            .copied()
            .filter(|check| check.explains_error_code(error_code))
            .collect();
    }
    let explains_every_reason = !rejection_reasons.is_empty()
        && rejection_reasons
            .iter()
            .all(|reason| open.iter().any(|check| check.explains_rejection(reason)));
    if !explains_every_reason {
        return Vec::new();
    }
    open.iter()
        .copied()
        .filter(|check| {
            rejection_reasons
                .iter()
                .any(|reason| check.explains_rejection(reason))
        })
        .collect()
}

/// What decides how a course code's Sisu setup problems bear on one of its registrations.
pub struct RegistrationFacts<'a> {
    /// `degree` or `openUniversity`; `None` when not known.
    pub enrolment_kind: Option<&'a str>,
    pub state: CreditRegistrationState,
    pub error_code: Option<CreditRegistrationErrorCode>,
    pub rejection_reasons: &'a [SisuRejectionReason],
}

/// How one open confirmed problem bears on a registration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProblemBearing {
    /// It affects students of the registration's enrolment kind, or the kind is not known.
    pub affects_student: bool,
    /// It accounts for where the registration is stuck: the missing course unit attainment of a
    /// partly registered row, or the error of any other; see [`checks_explaining_error`].
    pub holds_up_registration: bool,
}

/// Each of a code's open confirmed `problems`, in order, with how it bears on `registration`.
pub fn bearing_on_registration<T>(
    problems: impl IntoIterator<Item = T>,
    check_of: impl Fn(&T) -> SisuCatalogCheck,
    registration: &RegistrationFacts<'_>,
) -> Vec<(T, ProblemBearing)> {
    let problems: Vec<T> = problems.into_iter().collect();
    let affecting: Vec<SisuCatalogCheck> = problems
        .iter()
        .map(&check_of)
        .filter(|check| {
            check
                .spec()
                .affects
                .includes_kind(registration.enrolment_kind)
        })
        .collect();
    let explaining_error = checks_explaining_error(
        &affecting,
        registration.error_code,
        registration.rejection_reasons,
    );
    let is_partly_registered = registration.state == CreditRegistrationState::PartiallyRegistered;
    problems
        .into_iter()
        .map(|problem| {
            let check = check_of(&problem);
            let affects_student = affecting.contains(&check);
            let holds_up_registration = affects_student
                && if is_partly_registered {
                    check.holds_up_course_unit_attainment()
                } else {
                    explaining_error.contains(&check)
                };
            (
                problem,
                ProblemBearing {
                    affects_student,
                    holds_up_registration,
                },
            )
        })
        .collect()
}
