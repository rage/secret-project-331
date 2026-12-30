//! The parts of Kori documents the checks read. Every field is optional or defaulted, and every
//! closed set the checks match on has an `Other` fallback, so a field Sisu adds or renames reads as
//! unknown instead of failing the whole document.

use chrono::{NaiveDate, NaiveDateTime};
use headless_lms_utils::services::sisu;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

use crate::library::credit_registration::study_registry::{CreditRange, DatePeriod};

/// Ids of different Sisu documents all look like `hy-…` or `otm-…`; these keep them apart.
macro_rules! sisu_id {
    ($name:ident) => {
        #[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Deserialize)]
        #[serde(transparent)]
        pub struct $name(pub String);

        impl $name {
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(&self.0)
            }
        }
    };
}

sisu_id!(CourseUnitId);
sisu_id!(CourseUnitGroupId);
sisu_id!(AssessmentItemId);
sisu_id!(RealisationId);
sisu_id!(ProductId);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DocumentState {
    Active,
    Draft,
    Deleted,
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum FlowState {
    Published,
    NotReady,
    Cancelled,
    Archived,
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum StudyType {
    DegreeStudies,
    OpenUniversityStudies,
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum TypeOfRequire {
    AllSelectedRequired,
    #[default]
    #[serde(other)]
    Other,
}

/// Sisu's `LocalDateRange`; `{}` and missing bounds are open.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KoriDatePeriod {
    pub start_date: Option<NaiveDate>,
    pub end_date: Option<NaiveDate>,
}

impl KoriDatePeriod {
    pub fn period(&self) -> DatePeriod {
        DatePeriod {
            start_date: self.start_date,
            end_date: self.end_date,
        }
    }
}

/// For a defaulted field: `default` alone covers a missing field but not an explicit `null`.
fn null_as_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Default + Deserialize<'de>,
{
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}

/// A local date-time with or without seconds; Kori's format is undocumented.
fn local_date_time<'de, D>(deserializer: D) -> Result<Option<NaiveDateTime>, D::Error>
where
    D: Deserializer<'de>,
{
    let Some(text) = Option::<String>::deserialize(deserializer)? else {
        return Ok(None);
    };
    NaiveDateTime::parse_from_str(&text, "%Y-%m-%dT%H:%M:%S%.f")
        .or_else(|_| NaiveDateTime::parse_from_str(&text, "%Y-%m-%dT%H:%M"))
        .map(Some)
        .map_err(serde::de::Error::custom)
}

/// Sisu's `LocalDateTimeRange`, Finnish local time.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KoriDateTimePeriod {
    #[serde(default, deserialize_with = "local_date_time")]
    pub start_date_time: Option<NaiveDateTime>,
    #[serde(default, deserialize_with = "local_date_time")]
    pub end_date_time: Option<NaiveDateTime>,
}

impl KoriDateTimePeriod {
    /// By date: a range ending on a day still contains that day.
    pub fn contains_date(&self, date: NaiveDate) -> bool {
        self.start_date_time
            .is_none_or(|start| start.date() <= date)
            && self.end_date_time.is_none_or(|end| date <= end.date())
    }
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct KoriCredits {
    pub min: Option<f64>,
    pub max: Option<f64>,
}

impl KoriCredits {
    pub fn range(&self) -> CreditRange {
        CreditRange {
            min: self.min,
            max: self.max,
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct LocalizedText {
    pub fi: Option<String>,
    pub sv: Option<String>,
    pub en: Option<String>,
}

impl LocalizedText {
    /// English, else Finnish, else Swedish.
    pub fn preferring_english(&self) -> Option<&str> {
        sisu::preferring_english(&self.en, &self.fi, &self.sv)
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Responsibility {
    #[serde(default, deserialize_with = "null_as_default")]
    pub role_urn: String,
    pub person_id: Option<String>,
    #[serde(default, deserialize_with = "null_as_default")]
    pub validity_period: KoriDatePeriod,
}

impl Responsibility {
    /// The last segment of the role urn, e.g. `responsible-teacher`.
    pub fn role(&self) -> &str {
        sisu::role_of_urn(&self.role_urn)
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OrganisationShare {
    pub organisation_id: Option<String>,
    #[serde(default, deserialize_with = "null_as_default")]
    pub role_urn: String,
    pub share: Option<f64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompletionMethod {
    pub local_id: Option<String>,
    #[serde(default, deserialize_with = "null_as_default")]
    pub study_type: StudyType,
    pub automatic_evaluation: Option<bool>,
    #[serde(default, deserialize_with = "null_as_default")]
    pub type_of_require: TypeOfRequire,
    #[serde(default, deserialize_with = "null_as_default")]
    pub assessment_item_ids: Vec<AssessmentItemId>,
}

impl CompletionMethod {
    /// Sisu composes the course unit attainment by itself only from a method like this.
    pub fn is_automatic(&self) -> bool {
        self.automatic_evaluation == Some(true)
            && self.type_of_require == TypeOfRequire::AllSelectedRequired
    }

    pub fn contains(&self, assessment_item_id: &AssessmentItemId) -> bool {
        self.assessment_item_ids.contains(assessment_item_id)
    }
}

/// Non-empty `networks` makes it a cooperation network (cross-study) course.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct CooperationNetworkDetails {
    #[serde(default, deserialize_with = "null_as_default")]
    pub networks: Vec<Value>,
}

/// One version of a course unit.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CourseUnit {
    pub id: CourseUnitId,
    pub group_id: Option<CourseUnitGroupId>,
    pub code: Option<String>,
    pub name: Option<LocalizedText>,
    #[serde(default, deserialize_with = "null_as_default")]
    pub document_state: DocumentState,
    pub approval_state: Option<String>,
    #[serde(default, deserialize_with = "null_as_default")]
    pub curriculum_period_ids: Vec<String>,
    #[serde(default, deserialize_with = "null_as_default")]
    pub validity_period: KoriDatePeriod,
    pub credits: Option<KoriCredits>,
    pub grade_scale_id: Option<String>,
    #[serde(default, deserialize_with = "null_as_default")]
    pub study_fields: Vec<String>,
    #[serde(default, deserialize_with = "null_as_default")]
    pub responsibility_infos: Vec<Responsibility>,
    #[serde(default, deserialize_with = "null_as_default")]
    pub organisations: Vec<OrganisationShare>,
    #[serde(default, deserialize_with = "null_as_default")]
    pub completion_methods: Vec<CompletionMethod>,
    pub cooperation_network_details: Option<CooperationNetworkDetails>,
}

impl CourseUnit {
    pub fn is_valid_on(&self, date: NaiveDate) -> bool {
        self.validity_period.period().contains(date)
    }

    /// `None` matches no group.
    pub fn is_in_group(&self, group_id: Option<&CourseUnitGroupId>) -> bool {
        group_id.is_some() && self.group_id.as_ref() == group_id
    }

    pub fn contains(&self, assessment_item_id: &AssessmentItemId) -> bool {
        self.completion_methods
            .iter()
            .any(|method| method.contains(assessment_item_id))
    }

    pub fn method(&self, local_id: &str) -> Option<&CompletionMethod> {
        self.completion_methods
            .iter()
            .find(|method| method.local_id.as_deref() == Some(local_id))
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AssessmentItem {
    pub id: AssessmentItemId,
    pub name: Option<LocalizedText>,
    #[serde(default, deserialize_with = "null_as_default")]
    pub document_state: DocumentState,
    pub credits: Option<KoriCredits>,
    pub grade_scale_id: Option<String>,
    pub primary_course_unit_group_id: Option<CourseUnitGroupId>,
    #[serde(default, deserialize_with = "null_as_default")]
    pub possible_attainment_languages: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubGroupRange {
    pub min: Option<i64>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudyGroupSet {
    #[serde(default, deserialize_with = "null_as_default")]
    pub sub_group_range: SubGroupRange,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Realisation {
    pub id: RealisationId,
    pub name: Option<LocalizedText>,
    #[serde(default, deserialize_with = "null_as_default")]
    pub document_state: DocumentState,
    #[serde(default, deserialize_with = "null_as_default")]
    pub flow_state: FlowState,
    #[serde(default, deserialize_with = "null_as_default")]
    pub activity_period: KoriDatePeriod,
    pub enrolment_period: Option<KoriDateTimePeriod>,
    pub continuous_enrolment: Option<bool>,
    #[serde(default, deserialize_with = "null_as_default")]
    pub assessment_item_ids: Vec<AssessmentItemId>,
    #[serde(default, deserialize_with = "null_as_default")]
    pub responsibility_infos: Vec<Responsibility>,
    #[serde(default, deserialize_with = "null_as_default")]
    pub study_group_sets: Vec<StudyGroupSet>,
    pub cooperation_network_details: Option<CooperationNetworkDetails>,
}

impl Realisation {
    /// Published, active and running on `date`.
    pub fn is_live_on(&self, date: NaiveDate) -> bool {
        self.flow_state == FlowState::Published
            && self.document_state == DocumentState::Active
            && self.activity_period.period().contains(date)
    }

    /// Whether the activity period ended before `date`.
    pub fn has_ended_by(&self, date: NaiveDate) -> bool {
        self.activity_period.end_date.is_some_and(|end| end <= date)
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnrolmentConstraint {
    pub assessment_item_id: Option<AssessmentItemId>,
    #[serde(default, deserialize_with = "null_as_default")]
    pub allowed_course_unit_realisation_ids: Vec<RealisationId>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Product {
    pub id: ProductId,
    pub name: Option<LocalizedText>,
    #[serde(default, deserialize_with = "null_as_default")]
    pub document_state: DocumentState,
    #[serde(default, deserialize_with = "null_as_default")]
    pub flow_state: FlowState,
    pub course_unit_id: Option<CourseUnitId>,
    pub completion_method_id: Option<String>,
    pub sales_period: Option<KoriDateTimePeriod>,
    #[serde(default, deserialize_with = "null_as_default")]
    pub validity_period: KoriDatePeriod,
    #[serde(default, deserialize_with = "null_as_default")]
    pub enrolment_constraints: Vec<EnrolmentConstraint>,
}

impl Product {
    /// Published, active, and on sale or valid on `date`.
    pub fn is_live_on(&self, date: NaiveDate) -> bool {
        self.flow_state == FlowState::Published
            && self.document_state == DocumentState::Active
            && (self
                .sales_period
                .as_ref()
                .is_some_and(|sales| sales.contains_date(date))
                || self.validity_period.period().contains(date))
    }
}

/// A document that did not parse names its kind and id, for the "could not check" message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnreadableDocument {
    pub kind: &'static str,
    pub id: String,
    pub error: String,
}

impl std::fmt::Display for UnreadableDocument {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Sisu {} {} could not be read: {}",
            self.kind, self.id, self.error
        )
    }
}

/// Parses a stored document.
pub fn parse<T: serde::de::DeserializeOwned>(
    kind: &'static str,
    id: &str,
    document: &Value,
) -> Result<T, UnreadableDocument> {
    serde_json::from_value(document.clone()).map_err(|error| UnreadableDocument {
        kind,
        id: id.to_string(),
        error: error.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// Kori is undocumented and changes without notice: fields Sisu adds, drops or gives new
    /// values must not make a document unreadable.
    #[test]
    fn new_fields_and_values_from_sisu_are_tolerated() {
        let unit: CourseUnit = parse(
            "course unit",
            "x",
            &json!({
                "id": "x",
                "documentState": "SOMETHING_NEW",
                "someNewField": { "nested": [1, 2] },
                "completionMethods": [{
                    "studyType": "NEW_STUDY_TYPE",
                    "typeOfRequire": "NEW_RULE",
                    "brandNew": true,
                }],
            }),
        )
        .expect("parses");
        assert_eq!(unit.document_state, DocumentState::Other);
        assert_eq!(unit.completion_methods[0].study_type, StudyType::Other);
        assert!(!unit.completion_methods[0].is_automatic());

        let realisation: Realisation = parse(
            "realisation",
            "r",
            &json!({ "id": "r", "flowState": "NEW_FLOW" }),
        )
        .expect("parses");
        assert_eq!(realisation.flow_state, FlowState::Other);
    }
}
