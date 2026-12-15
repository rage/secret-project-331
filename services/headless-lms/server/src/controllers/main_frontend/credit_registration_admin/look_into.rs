//! The "Look into this" dialog: finding the student's Sisu person and any other account holding
//! their number, then one outcome, previewed with every email it would send.
//!
//! Nothing here is saved between steps, and two admins on one row are not kept apart.

use std::collections::{HashMap, HashSet};

use headless_lms_base::config::ApplicationConfiguration;
use headless_lms_credit_registration::account_linking::{
    ListedEnrolee, ManualActionContext, PersonLookupError, RegistryPerson, look_up_person,
};
use headless_lms_models::credit_registration_admin_actions::{
    self, CreditRegistrationAdminAction, CreditRegistrationAdminActionTarget, GLOBAL_ADMIN_ROLE,
    NewCreditRegistrationAdminAction,
};
use headless_lms_models::credit_registration_old_account_cases::{
    self, NewOldAccountCase, SamePersonConfidence,
};
use headless_lms_models::credit_registrations::ResubmissionRefusal;
use headless_lms_models::library::credit_registration::account_linking::mail_address;
use headless_lms_models::library::credit_registration::hand_check_emails;
use headless_lms_models::library::credit_registration::old_account::{
    EmailRevelation, InstructionEmailKind, SamePersonFacts, SamePersonReason,
    plan_instruction_emails, same_person_reason,
};
use headless_lms_models::library::credit_registration::study_registry::RosterPerson;
use headless_lms_models::user_details::{self, UserDetail};
use headless_lms_models::verified_student_numbers::{self, StudentNumberVerificationMethod};
use headless_lms_utils::secret_string::expose_option;
use headless_lms_utils::strings::non_empty_trimmed;
use secrecy::{ExposeSecret, SecretString};
use utoipa::ToSchema;

use super::account_linking::{
    AdminResendAccountLinkingEmailPayload, AdminResendAccountLinkingEmailResult, LookIntoRow,
    admin_resend_account_linking_email, code_roster, look_into_row,
};
use super::ledger::{
    AdminCreditRegistrationAction, AdminTransitionCreditRegistrationResult, transition_one,
};
use super::{
    authorize_credit_registration_admin, insert_admin_action_event, required_reason,
    required_student_number,
};
use crate::prelude::*;

/// Marks the dialog's study registry calls in the call log as something a person set off.
const SAME_PERSON_CALLER: &str = "admin-same-person-check";
const OLD_ACCOUNT_CALLER: &str = "admin-old-account-instructions";
const LINKING_PREVIEW_CALLER: &str = "admin-linking-email-preview";

/// Bounds the fuzzy half of the account search; the exact matches always come first.
const MAX_ACCOUNT_SEARCH_RESULTS: usize = 30;

/// An account as the dialog lists and compares it.
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct AdminLookIntoAccount {
    pub user_id: Uuid,
    pub first_name: Option<String>,
    pub last_name: Option<String>,
    /// In full.
    pub email: String,
    pub created_at: DateTime<Utc>,
    /// The registration's own student.
    pub is_this_account: bool,
}

impl AdminLookIntoAccount {
    fn of(details: UserDetail, this_user_id: Uuid) -> Self {
        Self {
            is_this_account: details.user_id == this_user_id,
            user_id: details.user_id,
            first_name: details.first_name,
            last_name: details.last_name,
            email: details.email,
            created_at: details.created_at,
        }
    }
}

/// One account the search found, with the student number linked to it.
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct AdminAccountSearchResult {
    pub account: AdminLookIntoAccount,
    pub student_number: Option<String>,
    pub student_number_linked_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Deserialize)]
pub struct AccountSearchQuery {
    query: String,
}

/**
GET `/api/v0/main-frontend/credit-registration-admin/registrations/{credit_registration_id}/account-search`
- Accounts matching a student number, an email address or a name, each with the number linked to
it.

Exact matches (number, address, user id) first, then names and addresses that resemble the query.
*/
#[instrument(skip_all, fields(credit_registration_id = ?credit_registration_id))]
#[utoipa::path(
    get,
    path = "/registrations/{credit_registration_id}/account-search",
    operation_id = "adminSearchAccountsForLookInto",
    tag = "credit-registration-admin",
    params(
        ("credit_registration_id" = Uuid, Path, description = "Credit registration id"),
        ("query" = String, Query, description = "A student number, an email address or a name")
    ),
    responses(
        (status = 200, description = "Exact matches first", body = Vec<AdminAccountSearchResult>),
        (status = 404, description = "No such registration")
    )
)]
pub async fn admin_search_accounts_for_look_into(
    user: AuthUser,
    pool: web::Data<PgPool>,
    credit_registration_id: web::Path<Uuid>,
    query: web::Query<AccountSearchQuery>,
) -> ControllerResult<web::Json<Vec<AdminAccountSearchResult>>> {
    let mut conn = pool.acquire().await?;
    let token = authorize_credit_registration_admin(&mut conn, user.id).await?;
    let registration =
        models::credit_registrations::get_by_id(&mut conn, *credit_registration_id).await?;

    let mut accounts =
        user_details::search_for_user_details_exact(&mut conn, &query.query, true).await?;
    let mut seen: HashSet<Uuid> = accounts.iter().map(|details| details.user_id).collect();
    for details in user_details::search_for_user_details_fuzzy(&mut conn, &query.query)
        .await?
        .users
    {
        if accounts.len() >= MAX_ACCOUNT_SEARCH_RESULTS {
            break;
        }
        if seen.insert(details.user_id) {
            accounts.push(details);
        }
    }
    let user_ids: Vec<Uuid> = accounts.iter().map(|details| details.user_id).collect();
    let mut links: HashMap<Uuid, verified_student_numbers::VerifiedStudentNumber> =
        verified_student_numbers::get_by_user_ids(&mut conn, &user_ids)
            .await?
            .into_iter()
            .map(|link| (link.user_id, link))
            .collect();
    let results = accounts
        .into_iter()
        .map(|details| {
            let link = links.remove(&details.user_id);
            AdminAccountSearchResult {
                student_number: link
                    .as_ref()
                    .map(|link| link.student_number.expose_secret().to_owned()),
                student_number_linked_at: link.as_ref().map(|link| link.verified_at),
                account: AdminLookIntoAccount::of(details, registration.user_id),
            }
        })
        .collect();

    token.authorized_ok(web::Json(results))
}

/// A student number to check, and how the admin came by it.
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct AdminStudentNumberChoice {
    pub student_number: String,
    /// Typed by the admin rather than picked from the enrollment list or an account's link: never
    /// proof that the accounts are one person.
    pub is_typed: bool,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct AdminSamePersonCheckPayload {
    pub student_number: AdminStudentNumberChoice,
}

/// The Sisu person a student number belongs to.
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct AdminSisuPerson {
    pub sisu_person_id: String,
    pub first_names: Option<String>,
    pub last_name: Option<String>,
    /// Only for someone on the code's enrollment list: a lookup by number gives no addresses.
    pub primary_email: Option<String>,
    pub secondary_email: Option<String>,
    pub is_on_enrollment_list: bool,
}

impl AdminSisuPerson {
    fn from_roster(person: &RosterPerson) -> Self {
        Self {
            sisu_person_id: person.person_id.expose_secret().to_owned(),
            first_names: expose_option(&person.first_names).map(str::to_owned),
            last_name: expose_option(&person.last_name).map(str::to_owned),
            primary_email: expose_option(&person.primary_email).map(str::to_owned),
            secondary_email: expose_option(&person.secondary_email).map(str::to_owned),
            is_on_enrollment_list: true,
        }
    }

    fn from_lookup(person: &RegistryPerson) -> Self {
        Self {
            sisu_person_id: person.sisu_person_id.expose_secret().to_owned(),
            first_names: expose_option(&person.first_names).map(str::to_owned),
            last_name: expose_option(&person.last_name).map(str::to_owned),
            primary_email: None,
            secondary_email: None,
            is_on_enrollment_list: false,
        }
    }
}

/// The account a student number is linked to.
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct AdminStudentNumberHolder {
    pub account: AdminLookIntoAccount,
    pub linked_at: DateTime<Utc>,
    pub verified_via: StudentNumberVerificationMethod,
}

/// Whether the registration's account and the account holding the number are one person, with
/// everything the comparison rests on, in full.
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct AdminSamePersonCheck {
    pub student_number: String,
    /// The study registry gave no usable answer, so `sisu_person` says nothing.
    pub study_registry_unavailable: bool,
    /// `None` when Sisu knows no one by the number.
    pub sisu_person: Option<AdminSisuPerson>,
    pub this_account: AdminLookIntoAccount,
    /// `None` when no account holds the number.
    pub holder: Option<AdminStudentNumberHolder>,
    /// Set when another account holds the number.
    pub reason: Option<SamePersonReason>,
    pub confidence: Option<SamePersonConfidence>,
    /// The other account has its own completion of the course: the instruction emails are
    /// refused, and the case is for a human.
    pub other_account_has_completion: bool,
}

/**
POST `/api/v0/main-frontend/credit-registration-admin/registrations/{credit_registration_id}/same-person-check`
- Who a student number belongs to in Sisu and here, and how sure it is that the account holding it
is the registration's student.

Lists the code's enrollment list live, and looks the number up in Sisu when the list does not have
it. Stores nothing beyond the call log rows every study registry call writes.
*/
#[instrument(skip_all, fields(credit_registration_id = ?credit_registration_id))]
#[utoipa::path(
    post,
    path = "/registrations/{credit_registration_id}/same-person-check",
    operation_id = "adminCheckSamePersonForLookInto",
    tag = "credit-registration-admin",
    params(("credit_registration_id" = Uuid, Path, description = "Credit registration id")),
    request_body = AdminSamePersonCheckPayload,
    responses(
        (status = 200, description = "The comparison", body = AdminSamePersonCheck),
        (status = 400, description = "No course code, a replaced attempt, or no student number given"),
        (status = 404, description = "No such registration")
    )
)]
pub async fn admin_check_same_person_for_look_into(
    user: AuthUser,
    pool: web::Data<PgPool>,
    credit_registration_id: web::Path<Uuid>,
    payload: web::Json<AdminSamePersonCheckPayload>,
    suotar_client: web::Data<headless_lms_utils::services::suotar::SuotarClient>,
) -> ControllerResult<web::Json<AdminSamePersonCheck>> {
    let mut conn = pool.acquire().await?;
    let token = authorize_credit_registration_admin(&mut conn, user.id).await?;
    let row = look_into_row(&mut conn, *credit_registration_id).await?;
    drop(conn);

    let ctx = ManualActionContext::new(&pool, &suotar_client, SAME_PERSON_CALLER);
    info!(actor = %user.id, credit_registration_id = %row.id, "Admin checking a student number for a duplicate account");
    let check = check_same_person(&pool, &ctx, &row, &payload.student_number).await?;
    token.authorized_ok(web::Json(check.public))
}

/// [`AdminSamePersonCheck`] with the Sisu address the instruction emails would use.
struct SamePersonFindings {
    public: AdminSamePersonCheck,
    sisu_address: Option<String>,
}

async fn check_same_person(
    pool: &PgPool,
    ctx: &ManualActionContext<'_>,
    row: &LookIntoRow,
    choice: &AdminStudentNumberChoice,
) -> Result<SamePersonFindings, ControllerError> {
    let student_number = required_student_number(&choice.student_number)?.to_owned();
    let roster = code_roster(ctx, row).await?;
    let listed: Option<ListedEnrolee> = roster.as_ref().and_then(|roster| {
        roster
            .iter()
            .find(|enrolee| enrolee.person.student_number.expose_secret() == student_number)
            .cloned()
    });
    let mut study_registry_unavailable = roster.is_none();
    let (sisu_person, sisu_address) = match &listed {
        Some(enrolee) => (
            Some(AdminSisuPerson::from_roster(&enrolee.person)),
            mail_address(&enrolee.person).map(|address| address.expose_secret().to_owned()),
        ),
        None => match look_up_person(ctx, &SecretString::from(student_number.clone())).await {
            Ok(Some(person)) => (Some(AdminSisuPerson::from_lookup(&person)), None),
            Ok(None) => (None, None),
            Err(
                PersonLookupError::StudyRegistryUnavailable
                | PersonLookupError::ItemMissingFromResponse
                | PersonLookupError::UnexpectedAnswer { .. },
            ) => {
                study_registry_unavailable = true;
                (None, None)
            }
        },
    };

    let mut conn = pool.acquire().await?;
    let link = match verified_student_numbers::get_by_student_number(&mut conn, &student_number)
        .await?
    {
        Some(link) => Some(link),
        None => match &sisu_person {
            Some(person) => {
                verified_student_numbers::get_by_sisu_person_id(&mut conn, &person.sisu_person_id)
                    .await?
            }
            None => None,
        },
    };
    let this_details = user_details::get_user_details_by_user_id(&mut conn, row.user_id).await?;
    let holder = match link {
        Some(link) => {
            let details =
                user_details::get_user_details_by_user_id(&mut conn, link.user_id).await?;
            Some(AdminStudentNumberHolder {
                account: AdminLookIntoAccount::of(details, row.user_id),
                linked_at: link.verified_at,
                verified_via: link.verified_via,
            })
        }
        None => None,
    };
    let other = holder
        .as_ref()
        .filter(|holder| !holder.account.is_this_account);
    let reason = other.map(|other| {
        same_person_reason(&SamePersonFacts {
            sisu_primary_email: sisu_person
                .as_ref()
                .and_then(|person| person.primary_email.as_deref()),
            sisu_secondary_email: sisu_person
                .as_ref()
                .and_then(|person| person.secondary_email.as_deref()),
            this_account_email: &this_details.email,
            other_account_email: &other.account.email,
            is_typed_student_number: choice.is_typed,
        })
    });
    let other_account_has_completion = match other {
        Some(other) => {
            credit_registration_old_account_cases::has_completion_of_course(
                &mut conn,
                other.account.user_id,
                row.credit_unit_id,
                &row.course_code,
            )
            .await?
        }
        None => false,
    };

    Ok(SamePersonFindings {
        public: AdminSamePersonCheck {
            student_number,
            study_registry_unavailable,
            sisu_person,
            this_account: AdminLookIntoAccount::of(this_details, row.user_id),
            holder,
            confidence: reason.map(SamePersonReason::confidence),
            reason,
            other_account_has_completion,
        },
        sisu_address,
    })
}

/// How the dialog ends.
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AdminLookIntoOutcome {
    /// Through the ordinary resend path, with its caps.
    SendLinkingEmail {
        student_number: String,
    },
    /// Emails the steps for freeing the number from the account holding it, and marks the student
    /// as waiting on that.
    OldAccountInstructions {
        student_number: AdminStudentNumberChoice,
        /// Required under staff judgment: the admin's word that the accounts are one person.
        is_judged_same_person: bool,
    },
    NotEnrolled {
        message: Option<String>,
        email_student: bool,
    },
    WrongCourse {
        wrong_course: String,
        message: Option<String>,
        email_student: bool,
    },
    /// Cancels the registration; sends no email.
    HandledAnotherWay {
        reason: String,
    },
    Note {
        note: String,
    },
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct AdminLookIntoPayload {
    pub outcome: AdminLookIntoOutcome,
    /// Plans the outcome and changes nothing: the summary step.
    #[serde(default)]
    pub dry_run: bool,
}

/// Which email an outcome sends.
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone, Copy, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum AdminLookIntoEmailKind {
    LinkingEmail,
    NotEnrolled,
    WrongCourse,
    OldAccountSisuAddress,
    OldAccountConfirmed,
    OldAccountUnconfirmed,
}

impl From<InstructionEmailKind> for AdminLookIntoEmailKind {
    fn from(kind: InstructionEmailKind) -> Self {
        match kind {
            InstructionEmailKind::SisuAddress => Self::OldAccountSisuAddress,
            InstructionEmailKind::Confirmed => Self::OldAccountConfirmed,
            InstructionEmailKind::Unconfirmed => Self::OldAccountUnconfirmed,
        }
    }
}

/// One row of the recipients table.
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct AdminLookIntoEmail {
    pub kind: AdminLookIntoEmailKind,
    /// In full.
    pub to: String,
    pub reveals: Vec<EmailRevelation>,
}

/// Why an outcome cannot be taken.
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AdminLookIntoRefusal {
    /// A verdict or a cancel the row cannot take.
    Transition {
        refusal: ResubmissionRefusal,
    },
    StudyRegistryUnavailable,
    /// The number is not on the code's enrollment list, so there is no Sisu address to mail.
    NotOnEnrollmentList,
    NoSisuAddress,
    /// The number is linked to an account already, so a linking email cannot be used.
    StudentNumberAlreadyLinked,
    /// No account holds the number.
    StudentNumberNotLinked,
    StudentNumberOnThisAccount,
    /// The registration's account has a student number of its own.
    ThisAccountHasStudentNumber,
    OtherAccountHasCompletion,
    /// Staff judgment without the admin's word.
    JudgmentRequired,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct AdminLookIntoResult {
    pub is_dry_run: bool,
    /// Set when the outcome cannot be taken; nothing was changed.
    pub refusal: Option<AdminLookIntoRefusal>,
    /// What the outcome sends, or on a real run what it queued.
    pub emails: Vec<AdminLookIntoEmail>,
    /// On the old-account outcome, the level the emails were written for.
    pub confidence: Option<SamePersonConfidence>,
    /// A real run of a verdict or cancel: what it did to the row.
    pub transition: Option<AdminTransitionCreditRegistrationResult>,
    /// A real run of `send_linking_email`: the resend's own answer.
    pub linking_email: Option<AdminResendAccountLinkingEmailResult>,
}

impl AdminLookIntoResult {
    fn planned(is_dry_run: bool, emails: Vec<AdminLookIntoEmail>) -> Self {
        Self {
            is_dry_run,
            refusal: None,
            emails,
            confidence: None,
            transition: None,
            linking_email: None,
        }
    }

    fn refused(is_dry_run: bool, refusal: AdminLookIntoRefusal) -> Self {
        Self {
            refusal: Some(refusal),
            ..Self::planned(is_dry_run, Vec::new())
        }
    }
}

/**
POST `/api/v0/main-frontend/credit-registration-admin/registrations/{credit_registration_id}/look-into`
- Takes the outcome the "Look into this" dialog settled on, or with `dry_run` only says what it
would do and send.

Each outcome is audited as its own action; the lookups before it are not. A refused outcome changes
nothing.
*/
#[instrument(skip_all, fields(credit_registration_id = ?credit_registration_id))]
#[utoipa::path(
    post,
    path = "/registrations/{credit_registration_id}/look-into",
    operation_id = "adminLookIntoCreditRegistration",
    tag = "credit-registration-admin",
    params(("credit_registration_id" = Uuid, Path, description = "Credit registration id")),
    request_body = AdminLookIntoPayload,
    responses(
        (status = 200, description = "What the outcome did or would do", body = AdminLookIntoResult),
        (status = 400, description = "No course code, a replaced attempt, or a required text left empty"),
        (status = 404, description = "No such registration")
    )
)]
pub async fn admin_look_into_credit_registration(
    user: AuthUser,
    pool: web::Data<PgPool>,
    credit_registration_id: web::Path<Uuid>,
    payload: web::Json<AdminLookIntoPayload>,
    app_conf: web::Data<ApplicationConfiguration>,
    suotar_client: web::Data<headless_lms_utils::services::suotar::SuotarClient>,
) -> ControllerResult<web::Json<AdminLookIntoResult>> {
    let mut conn = pool.acquire().await?;
    let token = authorize_credit_registration_admin(&mut conn, user.id).await?;
    let id = *credit_registration_id;
    let dry_run = payload.dry_run;
    let row = look_into_row(&mut conn, id).await?;

    let (action, reason, emails) = match &payload.outcome {
        AdminLookIntoOutcome::NotEnrolled {
            message,
            email_student,
        } => (
            AdminCreditRegistrationAction::MarkNotEnrolled {
                message: message.clone(),
                email_student: *email_student,
            },
            "",
            verdict_email(
                &row,
                *email_student,
                AdminLookIntoEmailKind::NotEnrolled,
                verdict_reveals(message.as_deref(), false),
            ),
        ),
        AdminLookIntoOutcome::WrongCourse {
            wrong_course,
            message,
            email_student,
        } => (
            AdminCreditRegistrationAction::MarkWrongCourse {
                wrong_course: wrong_course.clone(),
                message: message.clone(),
                email_student: *email_student,
            },
            "",
            verdict_email(
                &row,
                *email_student,
                AdminLookIntoEmailKind::WrongCourse,
                verdict_reveals(message.as_deref(), true),
            ),
        ),
        AdminLookIntoOutcome::HandledAnotherWay { reason } => (
            AdminCreditRegistrationAction::CancelHandledAnotherWay,
            reason.as_str(),
            Vec::new(),
        ),
        AdminLookIntoOutcome::Note { note } => {
            let note = required_reason(note)?;
            if !dry_run {
                let mut tx = conn.begin().await?;
                insert_admin_action_event(&mut tx, id, user.id, note).await?;
                credit_registration_admin_actions::record(
                    &mut tx,
                    &NewCreditRegistrationAdminAction {
                        target_id: Some(id),
                        reason: Some(note.to_string()),
                        affected_row_count: Some(1),
                        ..NewCreditRegistrationAdminAction::new(
                            CreditRegistrationAdminAction::AddNote,
                            CreditRegistrationAdminActionTarget::CreditRegistration,
                            user.id,
                            GLOBAL_ADMIN_ROLE,
                        )
                    },
                )
                .await?;
                tx.commit().await?;
            }
            return token
                .authorized_ok(web::Json(AdminLookIntoResult::planned(dry_run, Vec::new())));
        }
        AdminLookIntoOutcome::SendLinkingEmail { student_number } => {
            drop(conn);
            let result = send_linking_email(
                &user,
                &pool,
                &row,
                student_number,
                &app_conf,
                &suotar_client,
                dry_run,
            )
            .await?;
            return token.authorized_ok(web::Json(result));
        }
        AdminLookIntoOutcome::OldAccountInstructions {
            student_number,
            is_judged_same_person,
        } => {
            drop(conn);
            let result = send_old_account_instructions(
                &user,
                &pool,
                &row,
                student_number,
                *is_judged_same_person,
                &app_conf,
                &suotar_client,
                dry_run,
            )
            .await?;
            return token.authorized_ok(web::Json(result));
        }
    };

    let transition = transition_one(
        &mut conn,
        user.id,
        row.id,
        &action,
        reason,
        &app_conf.base_url,
        dry_run,
    )
    .await?;
    let result = match transition.refusal {
        Some(refusal) => {
            AdminLookIntoResult::refused(dry_run, AdminLookIntoRefusal::Transition { refusal })
        }
        None => AdminLookIntoResult {
            transition: (!dry_run).then_some(transition),
            ..AdminLookIntoResult::planned(dry_run, emails)
        },
    };
    token.authorized_ok(web::Json(result))
}

fn verdict_reveals(message: Option<&str>, is_wrong_course: bool) -> Vec<EmailRevelation> {
    let mut reveals = vec![EmailRevelation::CourseName];
    if is_wrong_course {
        reveals.push(EmailRevelation::WrongCourse);
    }
    if message.and_then(non_empty_trimmed).is_some() {
        reveals.push(EmailRevelation::TeamMessage);
    }
    reveals
}

fn verdict_email(
    row: &LookIntoRow,
    email_student: bool,
    kind: AdminLookIntoEmailKind,
    reveals: Vec<EmailRevelation>,
) -> Vec<AdminLookIntoEmail> {
    match (&row.email, email_student) {
        (Some(to), true) => vec![AdminLookIntoEmail {
            kind,
            to: to.clone(),
            reveals,
        }],
        _ => Vec::new(),
    }
}

async fn send_linking_email(
    user: &AuthUser,
    pool: &web::Data<PgPool>,
    row: &LookIntoRow,
    student_number: &str,
    app_conf: &web::Data<ApplicationConfiguration>,
    suotar_client: &web::Data<headless_lms_utils::services::suotar::SuotarClient>,
    dry_run: bool,
) -> Result<AdminLookIntoResult, ControllerError> {
    let ctx = ManualActionContext::new(pool, suotar_client, LINKING_PREVIEW_CALLER);
    let Some(roster) = code_roster(&ctx, row).await? else {
        return Ok(AdminLookIntoResult::refused(
            dry_run,
            AdminLookIntoRefusal::StudyRegistryUnavailable,
        ));
    };
    let student_number = student_number.trim();
    let Some(enrolee) = roster
        .iter()
        .find(|enrolee| enrolee.person.student_number.expose_secret() == student_number)
    else {
        return Ok(AdminLookIntoResult::refused(
            dry_run,
            AdminLookIntoRefusal::NotOnEnrollmentList,
        ));
    };
    if enrolee.linked_user_id.is_some() {
        return Ok(AdminLookIntoResult::refused(
            dry_run,
            AdminLookIntoRefusal::StudentNumberAlreadyLinked,
        ));
    }
    let Some(to) = mail_address(&enrolee.person) else {
        return Ok(AdminLookIntoResult::refused(
            dry_run,
            AdminLookIntoRefusal::NoSisuAddress,
        ));
    };
    let emails = vec![AdminLookIntoEmail {
        kind: AdminLookIntoEmailKind::LinkingEmail,
        to: to.expose_secret().to_owned(),
        reveals: vec![EmailRevelation::CourseName],
    }];
    if dry_run {
        return Ok(AdminLookIntoResult::planned(true, emails));
    }
    let resent = admin_resend_account_linking_email(
        *user,
        pool.clone(),
        web::Json(AdminResendAccountLinkingEmailPayload {
            student_number: SecretString::from(student_number.to_owned()),
            course_or_target_id: row.course_or_target_id,
            override_rate_caps: false,
            reason: None,
            credit_registration_id: Some(row.id),
        }),
        app_conf.clone(),
        suotar_client.clone(),
    )
    .await?
    .data
    .into_inner();
    Ok(AdminLookIntoResult {
        linking_email: Some(resent),
        ..AdminLookIntoResult::planned(false, emails)
    })
}

#[allow(clippy::too_many_arguments)]
async fn send_old_account_instructions(
    user: &AuthUser,
    pool: &web::Data<PgPool>,
    row: &LookIntoRow,
    choice: &AdminStudentNumberChoice,
    is_judged_same_person: bool,
    app_conf: &ApplicationConfiguration,
    suotar_client: &web::Data<headless_lms_utils::services::suotar::SuotarClient>,
    dry_run: bool,
) -> Result<AdminLookIntoResult, ControllerError> {
    if row.has_student_number {
        return Ok(AdminLookIntoResult::refused(
            dry_run,
            AdminLookIntoRefusal::ThisAccountHasStudentNumber,
        ));
    }
    let ctx = ManualActionContext::new(pool, suotar_client, OLD_ACCOUNT_CALLER);
    let findings = check_same_person(pool, &ctx, row, choice).await?;
    let check = &findings.public;
    let refusal = match (&check.holder, check.confidence) {
        (None, _) => Some(AdminLookIntoRefusal::StudentNumberNotLinked),
        (Some(holder), _) if holder.account.is_this_account => {
            Some(AdminLookIntoRefusal::StudentNumberOnThisAccount)
        }
        _ if check.other_account_has_completion => {
            Some(AdminLookIntoRefusal::OtherAccountHasCompletion)
        }
        (_, Some(SamePersonConfidence::StaffJudgment)) if !is_judged_same_person => {
            Some(AdminLookIntoRefusal::JudgmentRequired)
        }
        _ => None,
    };
    if let Some(refusal) = refusal {
        return Ok(AdminLookIntoResult::refused(dry_run, refusal));
    }
    let Some(holder) = &check.holder else {
        return Ok(AdminLookIntoResult::refused(
            dry_run,
            AdminLookIntoRefusal::StudentNumberNotLinked,
        ));
    };
    let Some(confidence) = check.confidence else {
        return Ok(AdminLookIntoResult::refused(
            dry_run,
            AdminLookIntoRefusal::StudentNumberOnThisAccount,
        ));
    };
    let planned = plan_instruction_emails(
        findings.sisu_address.as_deref(),
        &check.this_account.email,
        &holder.account.email,
        confidence,
    );
    let emails: Vec<AdminLookIntoEmail> = planned
        .iter()
        .map(|email| AdminLookIntoEmail {
            kind: email.kind.into(),
            to: email.to.clone(),
            reveals: email.reveals.clone(),
        })
        .collect();
    let result = AdminLookIntoResult {
        confidence: Some(confidence),
        ..AdminLookIntoResult::planned(dry_run, emails)
    };
    if dry_run {
        return Ok(result);
    }

    let mut conn = pool.acquire().await?;
    let mut tx = conn.begin().await?;
    let case_id = credit_registration_old_account_cases::insert(
        &mut tx,
        &NewOldAccountCase {
            credit_registration_id: row.id,
            user_id: row.user_id,
            old_user_id: holder.account.user_id,
            course_code: &row.course_code,
            confidence,
            sent_by_user_id: user.id,
        },
    )
    .await?;
    for email in &planned {
        hand_check_emails::queue_instruction_email(&mut tx, email, row.id, &app_conf.base_url)
            .await?;
    }
    credit_registration_admin_actions::record(
        &mut tx,
        &NewCreditRegistrationAdminAction {
            target_id: Some(row.id),
            details: Some(serde_json::json!({
                "old_account_case_id": case_id,
                "old_user_id": holder.account.user_id,
                "student_number": check.student_number,
                "is_typed_student_number": choice.is_typed,
                "confidence": confidence,
                "reason": check.reason,
                "emailed_to": planned.iter().map(|email| &email.to).collect::<Vec<_>>(),
            })),
            affected_row_count: Some(1),
            ..NewCreditRegistrationAdminAction::new(
                CreditRegistrationAdminAction::SendOldAccountInstructions,
                CreditRegistrationAdminActionTarget::CreditRegistration,
                user.id,
                GLOBAL_ADMIN_ROLE,
            )
        },
    )
    .await?;
    tx.commit().await?;
    Ok(result)
}

pub fn _add_routes(cfg: &mut ServiceConfig) {
    cfg.route(
        "/registrations/{credit_registration_id}/account-search",
        web::get().to(admin_search_accounts_for_look_into),
    )
    .route(
        "/registrations/{credit_registration_id}/same-person-check",
        web::post().to(admin_check_same_person_for_look_into),
    )
    .route(
        "/registrations/{credit_registration_id}/look-into",
        web::post().to(admin_look_into_credit_registration),
    );
}
