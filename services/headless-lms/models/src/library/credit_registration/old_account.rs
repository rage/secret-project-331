//! The rules for a student number linked to an older account of the student: how sure it is that
//! the two accounts are one person, and which instruction emails go where, revealing what.
//!
//! The old account, the waiting account and a third Sisu address each get one email.

use utoipa::ToSchema;

use crate::credit_registration_old_account_cases::SamePersonConfidence;
use crate::email_templates::EmailTemplateType;
use crate::prelude::*;

/// Why the two accounts count as one person, or why only an admin's judgment can say so.
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone, Copy, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum SamePersonReason {
    PrimarySisuAddressIsThisAccounts,
    SecondarySisuAddressIsThisAccounts,
    /// Shows only that the other account is the Sisu person's, not that this one is.
    PrimarySisuAddressIsOtherAccounts,
    /// Shows only that the other account is the Sisu person's, not that this one is.
    SecondarySisuAddressIsOtherAccounts,
    /// The admin typed the student number, which is never proof.
    TypedStudentNumber,
    /// No address in Sisu is the address of either account.
    NoAddressMatches,
}

impl SamePersonReason {
    pub fn confidence(self) -> SamePersonConfidence {
        match self {
            Self::PrimarySisuAddressIsThisAccounts | Self::SecondarySisuAddressIsThisAccounts => {
                SamePersonConfidence::Confirmed
            }
            Self::PrimarySisuAddressIsOtherAccounts
            | Self::SecondarySisuAddressIsOtherAccounts
            | Self::TypedStudentNumber
            | Self::NoAddressMatches => SamePersonConfidence::StaffJudgment,
        }
    }
}

/// The Sisu person's addresses and the two accounts' addresses, as the rules compare them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SamePersonFacts<'a> {
    pub sisu_primary_email: Option<&'a str>,
    pub sisu_secondary_email: Option<&'a str>,
    /// The waiting account's address.
    pub this_account_email: &'a str,
    /// The address of the account the number is linked to.
    pub other_account_email: &'a str,
    /// The admin typed the number rather than finding the person on the enrollment list or through
    /// the other account's link.
    pub is_typed_student_number: bool,
}

/// Whether two addresses name the same mailbox, as far as we can tell.
pub fn is_same_address(a: &str, b: &str) -> bool {
    let a = a.trim();
    !a.is_empty() && a.eq_ignore_ascii_case(b.trim())
}

/// How sure it is that the waiting account and the other account belong to the Sisu person.
pub fn same_person_reason(facts: &SamePersonFacts<'_>) -> SamePersonReason {
    if facts.is_typed_student_number {
        return SamePersonReason::TypedStudentNumber;
    }
    let matches =
        |sisu: Option<&str>, account: &str| sisu.is_some_and(|sisu| is_same_address(sisu, account));
    if matches(facts.sisu_primary_email, facts.this_account_email) {
        SamePersonReason::PrimarySisuAddressIsThisAccounts
    } else if matches(facts.sisu_secondary_email, facts.this_account_email) {
        SamePersonReason::SecondarySisuAddressIsThisAccounts
    } else if matches(facts.sisu_primary_email, facts.other_account_email) {
        SamePersonReason::PrimarySisuAddressIsOtherAccounts
    } else if matches(facts.sisu_secondary_email, facts.other_account_email) {
        SamePersonReason::SecondarySisuAddressIsOtherAccounts
    } else {
        SamePersonReason::NoAddressMatches
    }
}

/// `m*****n@example.com` for `maija.meikalainen@example.com`: the first and last letter of the local
/// part and the domain. The run of asterisks is always five, so it does not give away the length.
pub fn mask_email(address: &str) -> String {
    let address = address.trim();
    let (local, domain) = address.split_once('@').unwrap_or((address, ""));
    let mut letters = local.chars();
    let first = letters.next().map(String::from).unwrap_or_default();
    let last = letters.next_back().map(String::from).unwrap_or_default();
    if domain.is_empty() {
        format!("{first}*****{last}")
    } else {
        format!("{first}*****{last}@{domain}")
    }
}

/// Something an email tells its reader, for the recipients table.
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum EmailRevelation {
    CourseName,
    OldAddressInFull,
    OldAddressMasked {
        masked: String,
    },
    NewAddressInFull,
    NewAddressMasked {
        masked: String,
    },
    StudentNumber,
    /// The admin's message, if one was written.
    TeamMessage,
    /// The course the student enrolled on, as the admin wrote it.
    WrongCourse,
    /// A fresh link that links the student number to an account.
    FreshLink,
    /// The Sisu address a fresh linking link went to, masked.
    SisuAddressMasked {
        masked: String,
    },
}

/// Which of the four instruction emails one is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstructionEmailKind {
    /// To a Sisu address that belongs to neither account.
    SisuAddress,
    /// To the old account's address.
    HolderAddress,
    /// To the waiting account, with the old address in full.
    Confirmed,
    /// To the waiting account, with the old address masked.
    Unconfirmed,
}

impl InstructionEmailKind {
    /// The template the email is written from.
    pub fn template_type(self) -> EmailTemplateType {
        match self {
            Self::SisuAddress => EmailTemplateType::CreditRegistrationOldAccountSisuAddress,
            Self::HolderAddress => EmailTemplateType::CreditRegistrationOldAccountHolderAddress,
            Self::Confirmed => EmailTemplateType::CreditRegistrationOldAccountConfirmed,
            Self::Unconfirmed => EmailTemplateType::CreditRegistrationOldAccountUnconfirmed,
        }
    }
}

/// One instruction email for an old-account case, with what it reveals.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedInstructionEmail {
    pub kind: InstructionEmailKind,
    /// In full.
    pub to: String,
    /// `true` when it goes to the waiting account, whose language and name we know.
    pub is_to_this_account: bool,
    pub reveals: Vec<EmailRevelation>,
    /// The old account's address as this email shows it, in full or masked.
    pub old_address: String,
    /// The waiting account's address as this email shows it; the email to the waiting account does
    /// not show it.
    pub new_address: Option<String>,
}

/// `address` as an email shows it, in full or masked, and the revelation saying which.
fn shown_address(
    address: &str,
    is_in_full: bool,
    in_full: EmailRevelation,
    masked: impl FnOnce(String) -> EmailRevelation,
) -> (String, EmailRevelation) {
    if is_in_full {
        (address.to_owned(), in_full)
    } else {
        let masked_address = mask_email(address);
        (masked_address.clone(), masked(masked_address))
    }
}

/// The instruction emails for a case: the old account's, then one to a Sisu address belonging to
/// neither account, then the waiting account's.
///
/// `sisu_address` is the address the linking email would use (primary, else secondary). The old
/// account always gets the holder address email, which also fits when the Sisu address is its own.
/// The emails to the old account and to a third Sisu address name the course and show the old
/// address in full; they show the waiting account's address in full only at the confirmed level.
/// The email to the waiting account names the course and shows the old address in full at the
/// confirmed level or when the Sisu address is its own, and otherwise masks the old address and
/// names no course.
pub fn plan_instruction_emails(
    sisu_address: Option<&str>,
    this_account_email: &str,
    other_account_email: &str,
    confidence: SamePersonConfidence,
) -> Vec<PlannedInstructionEmail> {
    let confirmed = confidence == SamePersonConfidence::Confirmed;
    let sisu_is_this_account =
        sisu_address.is_some_and(|sisu| is_same_address(sisu, this_account_email));
    let sisu_is_other_account =
        sisu_address.is_some_and(|sisu| is_same_address(sisu, other_account_email));
    let (new_address_shown, new_address_revelation) = shown_address(
        this_account_email,
        confirmed,
        EmailRevelation::NewAddressInFull,
        |masked| EmailRevelation::NewAddressMasked { masked },
    );
    let to_other_than_this_account = |kind, to: &str| PlannedInstructionEmail {
        kind,
        to: to.trim().to_owned(),
        is_to_this_account: false,
        reveals: vec![
            EmailRevelation::CourseName,
            EmailRevelation::OldAddressInFull,
            new_address_revelation.clone(),
        ],
        old_address: other_account_email.to_owned(),
        new_address: Some(new_address_shown.clone()),
    };

    let mut emails = vec![to_other_than_this_account(
        InstructionEmailKind::HolderAddress,
        other_account_email,
    )];
    if let Some(sisu) = sisu_address
        && !sisu_is_this_account
        && !sisu_is_other_account
    {
        emails.push(to_other_than_this_account(
            InstructionEmailKind::SisuAddress,
            sisu,
        ));
    }
    let old_in_full = confirmed || sisu_is_this_account;
    let (old_address_shown, old_address_revelation) = shown_address(
        other_account_email,
        old_in_full,
        EmailRevelation::OldAddressInFull,
        |masked| EmailRevelation::OldAddressMasked { masked },
    );
    let mut reveals = Vec::new();
    if old_in_full {
        reveals.push(EmailRevelation::CourseName);
    }
    reveals.push(old_address_revelation);
    emails.push(PlannedInstructionEmail {
        kind: if old_in_full {
            InstructionEmailKind::Confirmed
        } else {
            InstructionEmailKind::Unconfirmed
        },
        to: this_account_email.trim().to_owned(),
        is_to_this_account: true,
        reveals,
        old_address: old_address_shown,
        new_address: None,
    });
    emails
}
