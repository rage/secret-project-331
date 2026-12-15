//! What the platform reads from Sisu's public catalog for people: course descriptions and who to
//! contact about a course. The documents come through a [`SisuDocuments`], which reads through a
//! store; see `headless_lms_models::sisu_catalog_read_through`.

pub mod kori;

use crate::{error::util_error::SisuErrorVariant, prelude::*};

use chrono::NaiveDate;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::LazyLock;
use std::{cmp::Ordering, collections::HashMap, collections::HashSet};
use utoipa::ToSchema;

/// Where the catalog documents come from. Every method answers with Kori's JSON as Kori sent it.
#[async_trait::async_trait]
pub trait SisuDocuments: Send {
    /// Every version of the course units whose code is exactly `course_code`. Empty when Sisu has
    /// no such code.
    async fn course_unit_versions(&mut self, course_code: &str) -> UtilResult<Vec<Value>>;
    async fn realisations_by_assessment_item(
        &mut self,
        assessment_item_id: &str,
    ) -> UtilResult<Vec<Value>>;
    /// `None` when Sisu has no such person.
    async fn person(&mut self, person_id: &str) -> UtilResult<Option<Value>>;
    /// `None` when Sisu has no such organisation.
    async fn organisation(&mut self, organisation_id: &str) -> UtilResult<Option<Value>>;
}

/// One responsible-person entry on a Sisu course unit or course unit realisation. Sisu only
/// links the person by id; [course_contacts] resolves it.
#[derive(Serialize, Deserialize, ToSchema, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ResponsibilityInfo {
    pub role_urn: String,
    pub person_id: Option<String>,
    pub text: Option<Additional>,
    #[serde(default)]
    pub validity_period: Option<SisuCourseInfoValidityPeriod>,
}

/// A staff member from Sisu's public person API. Holds work contact details only.
#[derive(Serialize, Deserialize, ToSchema, Debug)]
#[serde(rename_all = "camelCase")]
pub struct SisuPerson {
    pub id: String,
    pub first_name: Option<String>,
    pub last_name: Option<String>,
    pub email_address: Option<String>,
    #[serde(default)]
    pub titles: Vec<Additional>,
}

/// Who to contact about a course, as Sisu lists them today.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct SisuCourseContacts {
    pub course_code: String,
    pub contacts: Vec<SisuCourseContact>,
    /// The responsible organisations of the course unit, e.g. a degree programme: the next
    /// place to ask when no person is listed.
    pub responsible_organisations: Vec<String>,
}

/// A person, or a free-text contact note, responsible for a course in Sisu.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct SisuCourseContact {
    pub name: Option<String>,
    /// Last segment of the Sisu role urn, e.g. `responsible-teacher`, `teacher`,
    /// `administrative-person` or `contact-info`.
    pub role: String,
    pub titles: Vec<String>,
    pub email: Option<String>,
    pub note: Option<String>,
    pub source: SisuContactSource,
}

/// Where in Sisu a contact is listed: on the course unit itself, or on one of its current
/// course unit realisations (an implementation of the course with its own teachers).
#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SisuContactSource {
    CourseUnit,
    Realisation {
        realisation_name: Option<String>,
        start_date: Option<String>,
        end_date: Option<String>,
    },
}

#[derive(Serialize, Deserialize, ToSchema, Debug, Clone)]
pub struct Additional {
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub fi: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub en: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub sv: Option<String>,
}

/// A Sisu localized text in English, else Finnish, else Swedish; blank translations are skipped.
pub fn preferring_english<'a>(
    en: &'a Option<String>,
    fi: &'a Option<String>,
    sv: &'a Option<String>,
) -> Option<&'a str> {
    [en, fi, sv]
        .into_iter()
        .flatten()
        .map(String::as_str)
        .find(|text| !text.trim().is_empty())
}

/// The last segment of a Sisu role urn, e.g. `responsible-teacher`.
pub fn role_of_urn(role_urn: &str) -> &str {
    role_urn.rsplit(':').next().unwrap_or(role_urn)
}

static STRIP_HTML_REGEX: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"<[^>]*>").expect("invalid regex"));

impl Additional {
    pub fn choose_language(&self, language_code: &String) -> Option<String> {
        let mut vec = self.as_vec();
        vec.sort_by(|o1, o2| {
            if &o1.0 == language_code {
                return Ordering::Less;
            }
            if &o2.0 == language_code {
                return Ordering::Greater;
            }
            if o1.0 == "en" {
                return Ordering::Less;
            }
            if o2.0 == "en" {
                return Ordering::Greater;
            }
            Ordering::Equal
        });

        let max_length = vec
            .iter()
            .map(|n| {
                let value = &n.1;
                if let Some(value) = value {
                    let cleaned = STRIP_HTML_REGEX.replace_all(value, "");
                    cleaned.len()
                } else {
                    0
                }
            })
            .max()
            .unwrap_or(0);

        let best = vec.iter().find(|o| {
            let text = &o.1;
            if let Some(text) = text {
                let cleaned = STRIP_HTML_REGEX.replace_all(text, "");
                let len = cleaned.len();
                if len < max_length / 2 {
                    return false;
                }
                true
            } else {
                false
            }
        });
        best.and_then(|o| o.1.clone())
    }
    /// English, else Finnish, else Swedish.
    pub fn preferring_english(&self) -> Option<String> {
        preferring_english(&self.en, &self.fi, &self.sv).map(str::to_string)
    }

    fn as_vec(&self) -> Vec<(String, Option<String>)> {
        vec![
            ("en".to_string(), self.en.clone()),
            ("fi".to_string(), self.fi.clone()),
            ("sv".to_string(), self.sv.clone()),
        ]
    }
}

/// A Sisu date period: dates as `YYYY-MM-DD`, the end exclusive, either bound possibly missing.
#[derive(Serialize, Deserialize, ToSchema, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct SisuCourseInfoValidityPeriod {
    pub start_date: Option<String>,
    pub end_date: Option<String>,
}

#[derive(Debug, ToSchema, Serialize, Deserialize, Clone)]
pub struct SisuDescriptions {
    outcomes: Option<String>,
    content: Option<String>,
    prerequisites: Option<String>,
    additional: Option<String>,
    learning_material: Option<String>,
}

/// The parts of a Sisu course unit version that say who is responsible for it. Narrow, so an odd
/// field on an old version cannot break the lookup.
#[derive(Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
struct CourseUnitResponsibilities {
    code: String,
    validity_period: Option<SisuCourseInfoValidityPeriod>,
    #[serde(default)]
    responsibility_infos: Vec<ResponsibilityInfo>,
    #[serde(default)]
    organisations: Vec<CourseUnitOrganisation>,
    #[serde(default)]
    completion_methods: Vec<CompletionMethodAssessmentItems>,
}

#[derive(Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
struct CourseUnitOrganisation {
    organisation_id: Option<String>,
    role_urn: String,
}

#[derive(Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
struct CompletionMethodAssessmentItems {
    #[serde(default)]
    assessment_item_ids: Vec<String>,
}

#[derive(Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
struct RealisationResponsibilities {
    id: String,
    name: Option<Additional>,
    activity_period: Option<SisuCourseInfoValidityPeriod>,
    flow_state: Option<String>,
    #[serde(default)]
    responsibility_infos: Vec<ResponsibilityInfo>,
}

#[derive(Deserialize, Debug)]
struct SisuOrganisation {
    name: Option<Additional>,
}

const RESPONSIBLE_ORGANISATION_ROLE_URN: &str =
    "urn:code:organisation-role:responsible-organisation";

/// Whether `today` falls in a Sisu period. Sisu end dates are exclusive and either bound may
/// be missing.
fn period_contains(period: Option<&SisuCourseInfoValidityPeriod>, today: NaiveDate) -> bool {
    let Some(period) = period else {
        return true;
    };
    let starts_by_today = parse_sisu_date(period.start_date.as_deref()).is_none_or(|d| d <= today);
    let ends_after_today = parse_sisu_date(period.end_date.as_deref()).is_none_or(|d| today < d);
    starts_by_today && ends_after_today
}

fn parse_sisu_date(date: Option<&str>) -> Option<NaiveDate> {
    date.and_then(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").ok())
}

fn start_date(period: Option<&SisuCourseInfoValidityPeriod>) -> Option<NaiveDate> {
    parse_sisu_date(period.and_then(|p| p.start_date.as_deref()))
}

/// The text fields of a course unit version the course description summary uses.
#[derive(Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
struct CourseUnitTexts {
    code: String,
    validity_period: Option<SisuCourseInfoValidityPeriod>,
    outcomes: Option<Additional>,
    prerequisites: Option<Additional>,
    content: Option<Additional>,
    additional: Option<Additional>,
    learning_material: Option<Additional>,
}

fn unreadable(what: &str, error: serde_json::Error) -> UtilError {
    util_err!(
        SisuClientError(SisuErrorVariant::GenericSisuError),
        format!("Sisu's {what} could not be read"),
        error
    )
}

/// Index of the version valid today with the latest start, else of the one that started last.
/// Versions without an end date overlap, so the latest start among the valid ones wins.
fn current_version_index<'a>(
    periods: impl Iterator<Item = Option<&'a SisuCourseInfoValidityPeriod>>,
    today: NaiveDate,
) -> Option<usize> {
    periods
        .enumerate()
        .max_by_key(|(_, period)| (period_contains(*period, today), start_date(*period)))
        .map(|(index, _)| index)
}

/// The current version of a code, read as `T`. Errors with `InvalidCourseCode` when Sisu has no
/// version of it.
async fn current_version<T: serde::de::DeserializeOwned>(
    documents: &mut dyn SisuDocuments,
    uh_course_code: &str,
    today: NaiveDate,
    period_of: impl Fn(&T) -> Option<&SisuCourseInfoValidityPeriod>,
) -> UtilResult<T> {
    let mut versions = documents
        .course_unit_versions(uh_course_code)
        .await?
        .into_iter()
        .map(serde_json::from_value::<T>)
        .collect::<Result<Vec<T>, _>>()
        .map_err(|error| unreadable("course unit", error))?;
    match current_version_index(versions.iter().map(&period_of), today) {
        Some(index) => Ok(versions.swap_remove(index)),
        None => Err(util_err!(
            SisuClientError(SisuErrorVariant::InvalidCourseCode),
            format!("No course unit found with code {uh_course_code}")
        )),
    }
}

/// The description texts of each code's current version, in `course_language` where Sisu has
/// it. Errors with `InvalidCourseCode` naming every code Sisu does not know.
pub async fn course_descriptions(
    documents: &mut dyn SisuDocuments,
    uh_course_codes: &[String],
    course_language: &String,
) -> UtilResult<HashMap<String, SisuDescriptions>> {
    let today = chrono::Utc::now().date_naive();
    let mut descriptions = HashMap::new();
    let mut invalid_codes = Vec::new();
    for code in uh_course_codes {
        let version = match current_version::<CourseUnitTexts>(documents, code, today, |v| {
            v.validity_period.as_ref()
        })
        .await
        {
            Ok(version) => version,
            Err(error)
                if matches!(
                    error.error_type(),
                    UtilErrorType::SisuClientError(SisuErrorVariant::InvalidCourseCode)
                ) =>
            {
                invalid_codes.push(code.clone());
                continue;
            }
            Err(error) => return Err(error),
        };
        let pick = |text: Option<Additional>| text.and_then(|t| t.choose_language(course_language));
        descriptions.insert(
            version.code,
            SisuDescriptions {
                outcomes: pick(version.outcomes),
                content: pick(version.content),
                prerequisites: pick(version.prerequisites),
                learning_material: pick(version.learning_material),
                additional: pick(version.additional),
            },
        );
    }
    if !invalid_codes.is_empty() {
        return Err(util_err!(
            SisuClientError(SisuErrorVariant::InvalidCourseCode),
            format!("No data found with codes: {invalid_codes:?}")
        ));
    }
    Ok(descriptions)
}

/// Who Sisu lists as responsible for a UH course code today: the people on the course unit
/// version valid today, then the teachers of its ongoing realisations (or the next one when none
/// is ongoing), each person once, plus the responsible organisations. Errors when the code is
/// unknown to Sisu or Sisu fails; an empty contact list is a valid answer.
pub async fn course_contacts(
    documents: &mut dyn SisuDocuments,
    uh_course_code: &str,
) -> UtilResult<SisuCourseContacts> {
    let today = chrono::Utc::now().date_naive();
    let course_unit: CourseUnitResponsibilities = current_version(
        documents,
        uh_course_code,
        today,
        |v: &CourseUnitResponsibilities| v.validity_period.as_ref(),
    )
    .await?;

    let mut contacts = Vec::new();
    let mut seen_person_ids = HashSet::new();
    push_contacts(
        documents,
        &mut contacts,
        &mut seen_person_ids,
        &course_unit.responsibility_infos,
        SisuContactSource::CourseUnit,
        today,
    )
    .await?;

    let mut assessment_item_ids: Vec<String> = course_unit
        .completion_methods
        .iter()
        .flat_map(|method| method.assessment_item_ids.iter().cloned())
        .collect();
    assessment_item_ids.sort();
    assessment_item_ids.dedup();
    for realisation in current_realisations(documents, &assessment_item_ids, today).await? {
        let source = SisuContactSource::Realisation {
            realisation_name: realisation
                .name
                .as_ref()
                .and_then(Additional::preferring_english),
            start_date: realisation
                .activity_period
                .as_ref()
                .and_then(|p| p.start_date.clone()),
            end_date: realisation
                .activity_period
                .as_ref()
                .and_then(|p| p.end_date.clone()),
        };
        push_contacts(
            documents,
            &mut contacts,
            &mut seen_person_ids,
            &realisation.responsibility_infos,
            source,
            today,
        )
        .await?;
    }

    let mut responsible_organisations = Vec::new();
    for organisation in course_unit
        .organisations
        .iter()
        .filter(|o| o.role_urn == RESPONSIBLE_ORGANISATION_ROLE_URN)
    {
        let Some(organisation_id) = &organisation.organisation_id else {
            continue;
        };
        let name = documents
            .organisation(organisation_id)
            .await?
            .map(serde_json::from_value::<SisuOrganisation>)
            .transpose()
            .map_err(|error| unreadable("organisation", error))?
            .and_then(|o| o.name)
            .and_then(|name| name.preferring_english());
        responsible_organisations.extend(name);
    }

    Ok(SisuCourseContacts {
        course_code: course_unit.code,
        contacts,
        responsible_organisations,
    })
}

/// Published realisations of the assessment items that are ongoing today, or the one starting
/// next when none is.
async fn current_realisations(
    documents: &mut dyn SisuDocuments,
    assessment_item_ids: &[String],
    today: NaiveDate,
) -> UtilResult<Vec<RealisationResponsibilities>> {
    let mut realisations: Vec<RealisationResponsibilities> = Vec::new();
    for assessment_item_id in assessment_item_ids {
        for document in documents
            .realisations_by_assessment_item(assessment_item_id)
            .await?
        {
            let realisation: RealisationResponsibilities = serde_json::from_value(document)
                .map_err(|error| unreadable("course unit realisation", error))?;
            let has_ended = parse_sisu_date(
                realisation
                    .activity_period
                    .as_ref()
                    .and_then(|p| p.end_date.as_deref()),
            )
            .is_some_and(|end| end <= today);
            if realisation.flow_state.as_deref() == Some("PUBLISHED")
                && !has_ended
                && !realisations.iter().any(|r| r.id == realisation.id)
            {
                realisations.push(realisation);
            }
        }
    }

    if realisations
        .iter()
        .any(|r| period_contains(r.activity_period.as_ref(), today))
    {
        realisations.retain(|r| period_contains(r.activity_period.as_ref(), today));
    } else {
        realisations.sort_by_key(|r| start_date(r.activity_period.as_ref()));
        realisations.truncate(1);
    }
    Ok(realisations)
}

async fn push_contacts(
    documents: &mut dyn SisuDocuments,
    contacts: &mut Vec<SisuCourseContact>,
    seen_person_ids: &mut HashSet<String>,
    responsibility_infos: &[ResponsibilityInfo],
    source: SisuContactSource,
    today: NaiveDate,
) -> UtilResult<()> {
    for info in responsibility_infos {
        if !period_contains(info.validity_period.as_ref(), today) {
            continue;
        }
        let role = role_of_urn(&info.role_urn).to_string();
        let note = info
            .text
            .as_ref()
            .and_then(Additional::preferring_english)
            .map(|text| STRIP_HTML_REGEX.replace_all(&text, "").trim().to_string())
            // Sisu requires some text on these, so "-" is a common placeholder.
            .filter(|text| text.chars().any(char::is_alphanumeric));
        let person = match &info.person_id {
            Some(person_id) => {
                if seen_person_ids.contains(person_id) {
                    continue;
                }
                documents
                    .person(person_id)
                    .await?
                    .map(serde_json::from_value::<SisuPerson>)
                    .transpose()
                    .map_err(|error| unreadable("person", error))?
            }
            None => None,
        };
        if person.is_none() && note.is_none() {
            continue;
        }
        if let Some(person_id) = &info.person_id {
            seen_person_ids.insert(person_id.clone());
        }
        contacts.push(SisuCourseContact {
            name: person.as_ref().and_then(|p| {
                let full_name = [p.first_name.as_deref(), p.last_name.as_deref()]
                    .into_iter()
                    .flatten()
                    .collect::<Vec<_>>()
                    .join(" ");
                (!full_name.is_empty()).then_some(full_name)
            }),
            role,
            titles: person
                .as_ref()
                .map(|p| {
                    p.titles
                        .iter()
                        .filter_map(Additional::preferring_english)
                        .collect()
                })
                .unwrap_or_default(),
            email: person.and_then(|p| p.email_address),
            note,
            source: source.clone(),
        });
    }
    Ok(())
}
