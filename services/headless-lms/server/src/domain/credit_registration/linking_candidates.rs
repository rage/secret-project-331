//! How much a person on a course's enrolment list resembles a student's account: the order an admin
//! sees the people a student waiting for a student number may be, and the confidence a match is
//! acted on at.

use headless_lms_models::credit_registrations::WaitingPresser;
use headless_lms_models::library::credit_registration::account_linking::listed_addresses_with_kind;
pub use headless_lms_models::library::credit_registration::likely_ignoring::SisuAddressKind;
use headless_lms_models::library::credit_registration::study_registry::RosterPerson;
use headless_lms_utils::secret_string::expose_option;
use unicode_normalization::UnicodeNormalization;
use utoipa::ToSchema;

use crate::prelude::*;

/// Something a listed person shares with the student's account, strongest first.
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord, Clone, Copy, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum LinkingCandidateSimilarity {
    /// The account's address is one the study registry holds for them.
    Email,
    /// Only the part before the `@` is the same.
    EmailUsername,
    /// One of the parts of their last name, a double or hyphenated one split.
    LastName,
    /// One of their first names.
    FirstName,
}

impl LinkingCandidateSimilarity {
    fn weight(self) -> u32 {
        match self {
            Self::Email => 8,
            Self::EmailUsername => 4,
            Self::LastName => 2,
            Self::FirstName => 1,
        }
    }
}

/// How sure it is that a listed person is the account's student, strongest first, so "at least as
/// strong" compares as `<=`. A last name or a first name alone never makes one.
#[derive(
    Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord, Hash, Clone, Copy, ToSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum MatchConfidence {
    /// The account's address is the person's Sisu primary or secondary address.
    SameAddress,
    /// The last name, at least one first name, and the part of the address before the `@`.
    SameNameAndEmailUsername,
    /// The last name and at least one first name.
    SameFullName,
}

impl MatchConfidence {
    /// Every level, strongest first.
    pub const ALL: [Self; 3] = [
        Self::SameAddress,
        Self::SameNameAndEmailUsername,
        Self::SameFullName,
    ];

    /// The strongest level `found` supports, if any.
    pub fn of(found: &[LinkingCandidateSimilarity]) -> Option<Self> {
        use LinkingCandidateSimilarity as Similarity;
        let has = |similarity| found.contains(&similarity);
        let same_full_name = has(Similarity::LastName) && has(Similarity::FirstName);
        if has(Similarity::Email) {
            Some(Self::SameAddress)
        } else if same_full_name && has(Similarity::EmailUsername) {
            Some(Self::SameNameAndEmailUsername)
        } else if same_full_name {
            Some(Self::SameFullName)
        } else {
            None
        }
    }

    /// Whether this level is `level` or stronger.
    pub fn meets(self, level: Self) -> bool {
        self <= level
    }
}

/// How the account's address matches one of the person's Sisu addresses.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
enum AddressMatch {
    Full,
    /// Only the part before the `@`.
    Username,
}

/// The Sisu address the account's address matches, a full match before a username one, primary
/// first.
fn match_sisu_address(
    account: &AccountIdentity<'_>,
    person: &RosterPerson,
) -> Option<(SisuAddressKind, AddressMatch)> {
    let email = normalized_address(account.email?);
    let listed: Vec<(SisuAddressKind, String)> = listed_addresses_with_kind(
        expose_option(&person.primary_email),
        expose_option(&person.secondary_email),
    )
    .map(|(kind, address)| (kind, address.to_lowercase()))
    .collect();
    if let Some((kind, _)) = listed.iter().find(|(_, address)| *address == email) {
        return Some((*kind, AddressMatch::Full));
    }
    let (username, _) = email.split_once('@').filter(|(name, _)| !name.is_empty())?;
    listed
        .iter()
        .find(|(_, address)| address.split_once('@').map(|(name, _)| name) == Some(username))
        .map(|(kind, _)| (*kind, AddressMatch::Username))
}

/// The Sisu address the account's address matches, in full or before the `@`.
pub fn matched_sisu_address(
    account: &AccountIdentity<'_>,
    person: &RosterPerson,
) -> Option<SisuAddressKind> {
    match_sisu_address(account, person).map(|(kind, _)| kind)
}

/// The student's account as the similarities compare it.
pub struct AccountIdentity<'a> {
    pub first_name: Option<&'a str>,
    pub last_name: Option<&'a str>,
    pub email: Option<&'a str>,
}

impl<'a> AccountIdentity<'a> {
    pub fn new(
        first_name: &'a Option<String>,
        last_name: &'a Option<String>,
        email: &'a Option<String>,
    ) -> Self {
        Self {
            first_name: first_name.as_deref(),
            last_name: last_name.as_deref(),
            email: email.as_deref(),
        }
    }
}

impl<'a> From<&'a WaitingPresser> for AccountIdentity<'a> {
    fn from(presser: &'a WaitingPresser) -> Self {
        Self::new(&presser.first_name, &presser.last_name, &presser.email)
    }
}

/// What `person` shares with `account`, strongest first.
pub fn similarities(
    account: &AccountIdentity<'_>,
    person: &RosterPerson,
) -> Vec<LinkingCandidateSimilarity> {
    let mut found = Vec::new();
    match match_sisu_address(account, person) {
        Some((_, AddressMatch::Full)) => found.push(LinkingCandidateSimilarity::Email),
        Some((_, AddressMatch::Username)) => {
            found.push(LinkingCandidateSimilarity::EmailUsername);
        }
        None => {}
    }
    let shares_a_name = |account_name: Option<&str>, listed: Option<&str>| {
        let listed = name_parts(listed.unwrap_or_default());
        name_parts(account_name.unwrap_or_default())
            .iter()
            .any(|part| listed.contains(part))
    };
    if shares_a_name(account.last_name, expose_option(&person.last_name)) {
        found.push(LinkingCandidateSimilarity::LastName);
    }
    if shares_a_name(account.first_name, expose_option(&person.first_names)) {
        found.push(LinkingCandidateSimilarity::FirstName);
    }
    found
}

/// How strongly `found` suggests the same person; only for ordering.
pub fn similarity_score(found: &[LinkingCandidateSimilarity]) -> u32 {
    found.iter().map(|similarity| similarity.weight()).sum()
}

fn normalized_address(value: &str) -> String {
    value.trim().to_lowercase()
}

/// Name particles that many unrelated people share, so sharing one alone says nothing.
const NAME_PARTICLES: [&str; 16] = [
    "af", "al", "av", "da", "de", "del", "della", "der", "di", "dos", "du", "el", "la", "le",
    "van", "von",
];

/// A name's parts as either system may write them: NFC-normalized, lowercased, split at spaces and
/// hyphens, without [`NAME_PARTICLES`]. Diacritics stay, since Mäki and Maki are different names.
fn name_parts(name: &str) -> Vec<String> {
    name.nfc()
        .collect::<String>()
        .to_lowercase()
        .split(|c: char| c.is_whitespace() || matches!(c, '-' | '\u{2010}' | '\u{2011}'))
        .filter(|part| !part.is_empty() && !NAME_PARTICLES.contains(part))
        .map(str::to_owned)
        .collect()
}

/// How a likely-ignoring judgment was reached, as its audit row records it.
#[derive(Debug, Serialize)]
#[serde(tag = "via", rename_all = "snake_case")]
pub enum LikelyIgnoringEvidence<'a> {
    LookInto {
        confidence: MatchConfidence,
        similarities: &'a [LinkingCandidateSimilarity],
    },
    Batch {
        confidence: MatchConfidence,
        min_confidence: MatchConfidence,
        similarities: &'a [LinkingCandidateSimilarity],
        batch_id: Uuid,
    },
}
