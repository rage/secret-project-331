//! Why Sisu rejected an attainment, read from the message Suotar sends with `sisuValidationFailed`.
//!
//! Suotar joins Sisu's violations with `"; "` after `"Sisu rejected the attainment: "`. A violation
//! in Suotar's catalog (`utils/sisuErrorMessages.json` in suoritustarkistin) arrives as its English
//! sentence, any other as Sisu's raw `{fi.helsinki…}` template, so each reason matches either form.
//! A reworded catalog sentence falls through to [`SisuRejectionReason::Unrecognized`].

use utoipa::ToSchema;

use crate::credit_registrations::CreditRegistrationErrorCode;
use crate::library::credit_registration::scrub::scrub_text;
use crate::prelude::*;

/// How Suotar opens a `sisuValidationFailed` message that names violations.
pub const MESSAGE_PREFIX: &str = "Sisu rejected the attainment:";
/// What Suotar joins the violations with.
pub const VIOLATION_SEPARATOR: &str = "; ";

/// One thing Sisu objected to in an attainment we sent. The meanings are Sisu's validator
/// descriptions in its Ori API documentation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SisuRejectionReason {
    /// The study right requires the attainment to name an enrolment right, and it names none.
    EnrolmentRightRequired,
    /// The named enrolment right is not valid on the attainment date, or belongs to someone else.
    EnrolmentRightInvalid,
    EnrolmentRightNotFound,
    /// No active study right on the attainment date.
    StudyRightRequired,
    /// No active study right on the attainment date, or a non-attending term registration then.
    StudyRightOrTermRegistrationInvalid,
    /// The named study right does not exist or is not the student's.
    StudyRightReferenceInvalid,
    AttainmentDateInFuture,
    ApproverRequired,
    /// A person the attainment names, usually the approver, is not in Sisu.
    PersonNotFound,
    OrganisationNotFound,
    GradeScaleNotFound,
    AssessmentItemNotFound,
    AssessmentItemNotActive,
    CourseUnitNotFound,
    CourseUnitNotActive,
    CourseUnitRealisationNotFound,
    /// Sisu's own words, scrubbed of personal data but not translated, for a violation we have no
    /// wording for.
    Unrecognized {
        text: String,
    },
}

/// A reason, the validator names whose templates (`{package.Name}`) carry it, and the sentence
/// Suotar's catalog replaces such a template with, if any.
struct KnownViolation {
    reason: SisuRejectionReason,
    validators: &'static [&'static str],
    catalog_sentences: &'static [&'static str],
}

const KNOWN_VIOLATIONS: &[KnownViolation] = {
    use SisuRejectionReason::*;
    &[
        KnownViolation {
            reason: EnrolmentRightRequired,
            validators: &["ValidAttainmentEnrolmentRightRequired"],
            catalog_sentences: &[],
        },
        KnownViolation {
            reason: EnrolmentRightInvalid,
            validators: &["ValidAttainmentEnrolmentRight"],
            catalog_sentences: &[],
        },
        KnownViolation {
            reason: EnrolmentRightNotFound,
            validators: &["EnrolmentRightId"],
            catalog_sentences: &[],
        },
        KnownViolation {
            reason: StudyRightRequired,
            validators: &["ValidAttainmentStudyRight"],
            catalog_sentences: &[
                "To register the attainment, student must have an active study right.",
            ],
        },
        KnownViolation {
            reason: StudyRightOrTermRegistrationInvalid,
            validators: &["ValidAttainmentStudyRightAndTermRegistrations"],
            catalog_sentences: &[
                "Student must have an active study right on attainment date or on credit transfer date. Student cannot have a non-attending term registration. Information will be checked against the snapshot of the attainment date or of the credit transfer date.",
            ],
        },
        KnownViolation {
            reason: StudyRightReferenceInvalid,
            validators: &["ValidAttainmentStudyRightId", "StudyRightId"],
            catalog_sentences: &[
                "Study right related to the attainment is not valid.",
                "Information on study right must refer to an actual study right.",
            ],
        },
        KnownViolation {
            reason: AttainmentDateInFuture,
            validators: &["ValidAttainmentDate"],
            catalog_sentences: &[],
        },
        KnownViolation {
            reason: ApproverRequired,
            validators: &["NotEmptyAcceptorPersons"],
            catalog_sentences: &["Approver is required."],
        },
        KnownViolation {
            reason: PersonNotFound,
            validators: &["PublicPersonId"],
            catalog_sentences: &["No person found"],
        },
        KnownViolation {
            reason: OrganisationNotFound,
            validators: &["OrganisationId"],
            catalog_sentences: &["No organisation found"],
        },
        KnownViolation {
            reason: GradeScaleNotFound,
            validators: &["GradeScaleId"],
            catalog_sentences: &["No grading scale found"],
        },
        KnownViolation {
            reason: AssessmentItemNotFound,
            validators: &["AssessmentItemId"],
            catalog_sentences: &["No assessment item found"],
        },
        KnownViolation {
            reason: AssessmentItemNotActive,
            validators: &["ActiveAssessmentItemId"],
            catalog_sentences: &[],
        },
        KnownViolation {
            reason: CourseUnitNotFound,
            validators: &["CourseUnitId"],
            catalog_sentences: &["No course found"],
        },
        KnownViolation {
            reason: CourseUnitNotActive,
            validators: &["ActiveCourseUnitId"],
            catalog_sentences: &[],
        },
        KnownViolation {
            reason: CourseUnitRealisationNotFound,
            validators: &["CourseUnitRealisationId"],
            catalog_sentences: &["No implementation found"],
        },
    ]
};

/// The validator names in a violation's templates: `{fi.helsinki.otm.ori.validation.Name}` gives
/// `Name`. Sisu is inconsistent about the first letter's case, so callers compare ignoring case.
fn validator_names(violation: &str) -> impl Iterator<Item = &str> {
    violation
        .split('{')
        .skip(1)
        .filter_map(|rest| rest.split_once('}'))
        .map(|(template, _)| template.rsplit('.').next().unwrap_or(template))
}

fn reason_of(violation: &str) -> SisuRejectionReason {
    let names: Vec<&str> = validator_names(violation).collect();
    KNOWN_VIOLATIONS
        .iter()
        .find(|known| {
            known.catalog_sentences.contains(&violation)
                || known.validators.iter().any(|validator| {
                    names
                        .iter()
                        .any(|name| validator.eq_ignore_ascii_case(name))
                })
        })
        .map(|known| known.reason.clone())
        .unwrap_or_else(|| SisuRejectionReason::Unrecognized {
            text: scrub_text(violation),
        })
}

/// The reasons in a `sisuValidationFailed` message, in Sisu's order and without repeats. Empty when
/// the message names none, as Suotar's bare "Sisu rejected the attainment." does.
pub fn sisu_rejection_reasons(message: &str) -> Vec<SisuRejectionReason> {
    let Some(violations) = message.trim().strip_prefix(MESSAGE_PREFIX) else {
        return Vec::new();
    };
    let mut reasons = Vec::new();
    for violation in violations.split(VIOLATION_SEPARATOR).map(str::trim) {
        if violation.is_empty() {
            continue;
        }
        let reason = reason_of(violation);
        if !reasons.contains(&reason) {
            reasons.push(reason);
        }
    }
    reasons
}

/// [`sisu_rejection_reasons`] for a row or event carrying `error_code`: empty unless the code is
/// `sisu_validation_failed`, since no other code's message is Sisu's.
pub fn rejection_reasons_of(
    error_code: Option<CreditRegistrationErrorCode>,
    message: Option<&str>,
) -> Vec<SisuRejectionReason> {
    message
        .filter(|_| error_code == Some(CreditRegistrationErrorCode::SisuValidationFailed))
        .map(sisu_rejection_reasons)
        .unwrap_or_default()
}
