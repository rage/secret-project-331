//! Registrations staff judged likely to be ignoring the linking emails: the move into
//! `likely_ignoring_linking_emails` with a fresh link past the caps, and the one reminder when that
//! link expires unused.
//!
//! Only the Sisu address gets the link; every other address gets a notice without one. Every email
//! shows the Sisu address masked, never in full.

use std::collections::HashMap;

use headless_lms_utils::course_url::absolute_url;
use headless_lms_utils::secret_string::expose_option;
use secrecy::ExposeSecret;
use utoipa::ToSchema;

use super::account_linking::{
    DiscoveredPerson, claim_linking_mail_id, listed_addresses_with_kind, retire_capped_mails,
};
use super::hand_check_emails::{LikelyIgnoringNotices, MissingNoticeTemplate, NoticeRecipient};
use super::old_account::{EmailRevelation, is_same_address, mask_email};
use super::student_notifications::RegistrationStatusPage;
use super::study_registry::RosterPerson;
use crate::credit_registration_account_linking_emails::{
    LikelyIgnoringLinkingMailKind, LikelyIgnoringMail, LinkingMailSource,
};
use crate::credit_registration_admin_actions::{
    self, CreditRegistrationAdminAction, CreditRegistrationAdminActionTarget,
    NewCreditRegistrationAdminAction,
};
use crate::credit_registration_events::CreditRegistrationEventKind;
use crate::credit_registrations::{
    self, AdminAttention, CreditRegistrationState, Transition, Transitioned,
};
use crate::email_templates::EmailTemplateType;
use crate::prelude::*;

const OVERRIDE_REASON: &str = "Staff judged the student likely to be ignoring linking emails.";
const REMINDER_OVERRIDE_REASON: &str =
    "The reminder to a student staff judged likely to be ignoring linking emails.";

impl LikelyIgnoringLinkingMailKind {
    /// The link's template and the notice's.
    fn template_types(self) -> (EmailTemplateType, EmailTemplateType) {
        use EmailTemplateType as Template;
        match self {
            Self::AfterEarlierEmails => (
                Template::CreditRegistrationLikelyIgnoringLinkAfterEarlierEmails,
                Template::CreditRegistrationLikelyIgnoringNoticeAfterEarlierEmails,
            ),
            Self::FirstContact => (
                Template::CreditRegistrationLikelyIgnoringLinkFirstContact,
                Template::CreditRegistrationLikelyIgnoringNoticeFirstContact,
            ),
            Self::Reminder => (
                Template::CreditRegistrationLikelyIgnoringLinkReminder,
                Template::CreditRegistrationLikelyIgnoringNoticeReminder,
            ),
        }
    }

    /// The template of the mail with the link, to the Sisu address.
    pub fn link_template_type(self) -> EmailTemplateType {
        self.template_types().0
    }

    /// The template of the notice without a link, to every other address.
    pub fn notice_template_type(self) -> EmailTemplateType {
        self.template_types().1
    }

    /// The kind a move into the state sends, by how many linking mails the person already had for
    /// the course.
    pub fn for_earlier_mail_count(earlier_mail_count: i64) -> Self {
        if earlier_mail_count > 0 {
            Self::AfterEarlierEmails
        } else {
            Self::FirstContact
        }
    }
}

/// Which of a person's Sisu addresses something refers to.
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone, Copy, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum SisuAddressKind {
    Primary,
    Secondary,
}

/// Who the emails of one move into the state, or of its reminder, go to. No address gets two.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LikelyIgnoringRecipients {
    /// Gets the link: the Sisu primary address, else the secondary. In full.
    pub sisu_address: String,
    pub sisu_address_kind: SisuAddressKind,
    /// How every email shows `sisu_address`.
    pub masked_sisu_address: String,
    /// The account's own address, when it gets a notice: it is not `sisu_address`.
    pub account_address: Option<String>,
    /// The person's other Sisu address, when it is neither `sisu_address` nor the account's.
    pub other_sisu_address: Option<String>,
}

impl LikelyIgnoringRecipients {
    /// `None` when Sisu holds no address for the person, so there is nowhere to send the link.
    pub fn plan(
        sisu_primary_email: Option<&str>,
        sisu_secondary_email: Option<&str>,
        account_email: Option<&str>,
    ) -> Option<Self> {
        let mut listed = listed_addresses_with_kind(sisu_primary_email, sisu_secondary_email);
        let (sisu_address_kind, sisu_address) = listed.next()?;
        let other = listed.next().map(|(_, address)| address);
        let is_account =
            |address: &str| account_email.is_some_and(|own| is_same_address(own, address));
        let account_address = account_email
            .filter(|own| !own.trim().is_empty() && !is_same_address(own, sisu_address))
            .map(str::to_owned);
        let other_sisu_address = other
            .filter(|other| !is_same_address(other, sisu_address) && !is_account(other))
            .map(str::to_owned);
        Some(Self {
            masked_sisu_address: mask_email(sisu_address),
            sisu_address: sisu_address.to_owned(),
            sisu_address_kind,
            account_address,
            other_sisu_address,
        })
    }

    /// The notices without a link that go out besides the link, the account's first.
    pub fn notice_recipients(&self) -> Vec<NoticeRecipient<'_>> {
        self.account_address
            .as_deref()
            .map(NoticeRecipient::Account)
            .into_iter()
            .chain(
                self.other_sisu_address
                    .as_deref()
                    .map(NoticeRecipient::Address),
            )
            .collect()
    }

    pub fn notice_count(&self) -> i64 {
        i64::try_from(self.notice_recipients().len()).unwrap_or(i64::MAX)
    }

    pub fn reveals(&self, has_link: bool) -> Vec<EmailRevelation> {
        let mut reveals = vec![EmailRevelation::CourseName];
        if has_link {
            reveals.push(EmailRevelation::FreshLink);
        }
        reveals.push(EmailRevelation::SisuAddressMasked {
            masked: self.masked_sisu_address.clone(),
        });
        reveals
    }
}

/// How many linking mails each (Sisu person id, course or mooc.fi target id) pair has been sent,
/// retired ones included. A pair with none is missing from the map.
pub async fn count_earlier_linking_mails(
    conn: &mut PgConnection,
    pairs: &[(String, Uuid)],
) -> ModelResult<HashMap<(String, Uuid), i64>> {
    let (sisu_person_ids, source_ids): (Vec<String>, Vec<Uuid>) = pairs.iter().cloned().unzip();
    let rows = sqlx::query!(
        r#"
SELECT pair.sisu_person_id AS "sisu_person_id!",
  pair.source_id AS "source_id!",
  COUNT(*) AS "count!"
FROM credit_registration_account_linking_emails e
  JOIN (
    SELECT DISTINCT *
    FROM UNNEST($1::text [], $2::uuid []) AS pair(sisu_person_id, source_id)
  ) pair ON pair.sisu_person_id = e.sisu_person_id
  AND pair.source_id = COALESCE(e.course_id, e.external_credit_target_id)
WHERE e.email_delivery_id IS NOT NULL
GROUP BY pair.sisu_person_id,
  pair.source_id
        "#,
        &sisu_person_ids,
        &source_ids,
    )
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| ((row.sisu_person_id, row.source_id), row.count))
        .collect())
}

/// A staff member's judgment that one waiting registration's student is the Sisu `person` and is
/// likely ignoring the linking emails.
pub struct LikelyIgnoringJudgment<'a, E> {
    pub credit_registration_id: Uuid,
    /// On the registration's course code roster, with a student number linked to no account.
    pub person: &'a RosterPerson,
    pub source: LinkingMailSource,
    pub actor_user_id: Uuid,
    pub actor_role: &'a str,
    /// How the judgment was reached; its fields join the audit row's `details`.
    pub evidence: E,
}

/// What [`mark_likely_ignoring`] did. Only `Marked` changed anything.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LikelyIgnoringMarkOutcome {
    /// What a dry run would send.
    WouldMark {
        kind: LikelyIgnoringLinkingMailKind,
        recipients: LikelyIgnoringRecipients,
    },
    Marked {
        kind: LikelyIgnoringLinkingMailKind,
        recipients: LikelyIgnoringRecipients,
    },
    /// Another registration of the student's in the state follows a live link to the same person,
    /// so this one joins the state following it and nothing is sent. Changed nothing on a dry run.
    SharesLiveLink {
        linking_email_id: Uuid,
    },
    Refused(LikelyIgnoringRefusal),
}

/// Why [`mark_likely_ignoring`] changed nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LikelyIgnoringRefusal {
    /// The row is no longer waiting in `pending`: the pipeline or another admin moved it.
    NotPending,
    /// A not-enrolled or wrong-course verdict stands on the row.
    StandingVerdict,
    /// The student's account has a student number by now.
    HasStudentNumber,
    /// The person's student number is linked to an account by now.
    StudentNumberLinked,
    NoSisuAddress,
    /// A linking mail claimed within the last minute holds the slot, and no override retires it.
    JustSent,
}

#[derive(Serialize)]
struct MarkDetails<'a, E> {
    student_number: &'a str,
    sisu_person_id: &'a str,
    mail_kind: Option<LikelyIgnoringLinkingMailKind>,
    emailed_link_to: Option<&'a str>,
    emailed_notice_to: Vec<String>,
    retired_mail_count: i64,
    shared_linking_email_id: Option<Uuid>,
    #[serde(flatten)]
    evidence: &'a E,
}

/// Moves a `pending` registration into `likely_ignoring_linking_emails` with a fresh link to the
/// Sisu address past the caps and notices to the other addresses, in one transaction.
///
/// Writes nothing on a refusal or with `dry_run`; a dry run cannot foresee
/// [`LikelyIgnoringRefusal::JustSent`]. When another of the student's registrations in the state
/// follows a live link to the same person, the row follows it too and nothing is sent.
pub async fn mark_likely_ignoring<E: Serialize>(
    conn: &mut PgConnection,
    judgment: &LikelyIgnoringJudgment<'_, E>,
    base_url: &str,
    dry_run: bool,
) -> ModelResult<LikelyIgnoringMarkOutcome> {
    use LikelyIgnoringMarkOutcome::Refused;
    let mut tx = conn.begin().await?;
    let id = judgment.credit_registration_id;
    let row = credit_registrations::get_by_ids_for_update(&mut tx, &[id])
        .await?
        .pop()
        .ok_or_else(|| model_err!(RecordNotFound, format!("Credit registration {id}.")))?;
    if row.state != CreditRegistrationState::Pending || row.superseded_by_id.is_some() {
        return Ok(Refused(LikelyIgnoringRefusal::NotPending));
    }
    if !crate::credit_registration_verdicts::get_standing_by_registration_ids(&mut tx, &[id])
        .await?
        .is_empty()
    {
        return Ok(Refused(LikelyIgnoringRefusal::StandingVerdict));
    }
    let person = judgment.person;
    let student_number = person.student_number.expose_secret();
    if let Some(refusal) = student_number_refusal(&mut tx, row.user_id, student_number).await? {
        return Ok(Refused(refusal));
    }
    let account_email = crate::user_details::get_user_details_by_user_id(&mut tx, row.user_id)
        .await?
        .email;
    let Some(recipients) = LikelyIgnoringRecipients::plan(
        expose_option(&person.primary_email),
        expose_option(&person.secondary_email),
        Some(&account_email),
    ) else {
        return Ok(Refused(LikelyIgnoringRefusal::NoSisuAddress));
    };
    let sisu_person_id = person.person_id.expose_secret();
    // One email per address: a second link would also retire the first once it is a minute old.
    if let Some(linking_email_id) =
        crate::credit_registration_account_linking_emails::get_live_likely_ignoring_mail_id(
            &mut tx,
            row.user_id,
            sisu_person_id,
        )
        .await?
    {
        if !dry_run {
            if !enter_state(
                &mut tx,
                judgment,
                linking_email_id,
                "Staff judged the student likely to be ignoring linking emails. The fresh link \
                 another of their registrations got for the same Sisu person serves this one too.",
            )
            .await?
            {
                return Ok(Refused(LikelyIgnoringRefusal::NotPending));
            }
            let details = MarkDetails {
                student_number,
                sisu_person_id,
                mail_kind: None,
                emailed_link_to: None,
                emailed_notice_to: Vec::new(),
                retired_mail_count: 0,
                shared_linking_email_id: Some(linking_email_id),
                evidence: &judgment.evidence,
            };
            record_mark(&mut tx, judgment, &details).await?;
            tx.commit().await?;
        }
        return Ok(LikelyIgnoringMarkOutcome::SharesLiveLink { linking_email_id });
    }
    let pair = (sisu_person_id.to_owned(), judgment.source.id());
    let earlier_mail_count = count_earlier_linking_mails(&mut tx, std::slice::from_ref(&pair))
        .await?
        .get(&pair)
        .copied()
        .unwrap_or(0);
    let kind = LikelyIgnoringLinkingMailKind::for_earlier_mail_count(earlier_mail_count);
    if dry_run {
        return Ok(LikelyIgnoringMarkOutcome::WouldMark { kind, recipients });
    }

    let discovered = DiscoveredPerson {
        likely_ignoring_mail: Some(LikelyIgnoringMail {
            credit_registration_id: id,
            kind,
            requested_by_user_id: judgment.actor_user_id,
            other_sisu_address: recipients.other_sisu_address.clone().map(DbSecret::new),
        }),
        ..DiscoveredPerson::listed(person, judgment.source)
    };
    let Some(claimed) = claim_past_caps(
        &mut tx,
        &discovered,
        judgment.actor_user_id,
        judgment.actor_role,
        OVERRIDE_REASON,
    )
    .await?
    else {
        return Ok(Refused(LikelyIgnoringRefusal::JustSent));
    };

    if !enter_state(
        &mut tx,
        judgment,
        claimed.linking_email_id,
        "Staff judged the student likely to be ignoring linking emails and sent a fresh link to \
         their Sisu address.",
    )
    .await?
    {
        return Ok(Refused(LikelyIgnoringRefusal::NotPending));
    }
    let emailed_notice_to = match queue_notices(&mut tx, id, &recipients, kind, base_url).await? {
        Ok(sent_to) => sent_to,
        Err(missing) => {
            return Err(model_err!(
                RecordNotFound,
                format!(
                    "No {:?} email template in {} or English.",
                    missing.template_type, missing.language
                )
            ));
        }
    };

    let details = MarkDetails {
        student_number,
        sisu_person_id,
        mail_kind: Some(kind),
        emailed_link_to: Some(&recipients.sisu_address),
        emailed_notice_to,
        retired_mail_count: claimed.retired_count,
        shared_linking_email_id: None,
        evidence: &judgment.evidence,
    };
    record_mark(&mut tx, judgment, &details).await?;
    tx.commit().await?;
    Ok(LikelyIgnoringMarkOutcome::Marked { kind, recipients })
}

/// Why no fresh link may go to the student as the person with `student_number`: the account has a
/// student number, or that one is linked to an account.
async fn student_number_refusal(
    conn: &mut PgConnection,
    user_id: Uuid,
    student_number: &str,
) -> ModelResult<Option<LikelyIgnoringRefusal>> {
    if crate::verified_student_numbers::get_by_user_id(conn, user_id)
        .await?
        .is_some()
    {
        return Ok(Some(LikelyIgnoringRefusal::HasStudentNumber));
    }
    if crate::verified_student_numbers::get_by_student_number(conn, student_number)
        .await?
        .is_some()
    {
        return Ok(Some(LikelyIgnoringRefusal::StudentNumberLinked));
    }
    Ok(None)
}

/// Moves the judged `pending` row into the state following `linking_email_id`; `false` when another
/// phase moved it first.
async fn enter_state<E>(
    conn: &mut PgConnection,
    judgment: &LikelyIgnoringJudgment<'_, E>,
    linking_email_id: Uuid,
    event_message: &str,
) -> ModelResult<bool> {
    let id = judgment.credit_registration_id;
    let moved = credit_registrations::transition_unless_moved_on(
        &mut *conn,
        id,
        &Transition {
            needs_admin_attention: Some(AdminAttention::Clear),
            event_kind: CreditRegistrationEventKind::AdminAction,
            event_message: Some(event_message.to_string()),
            actor_user_id: Some(judgment.actor_user_id),
            expected_from_state: Some(CreditRegistrationState::Pending),
            ..Transition::by_hand(CreditRegistrationState::LikelyIgnoringLinkingEmails)
        },
    )
    .await?;
    if matches!(moved, Transitioned::MovedOn { .. }) {
        return Ok(false);
    }
    credit_registrations::set_likely_ignoring_linking_email(conn, &[id], linking_email_id).await?;
    Ok(true)
}

/// Audits the judgment.
async fn record_mark<E: Serialize>(
    conn: &mut PgConnection,
    judgment: &LikelyIgnoringJudgment<'_, E>,
    details: &MarkDetails<'_, E>,
) -> ModelResult<()> {
    credit_registration_admin_actions::record(
        conn,
        &NewCreditRegistrationAdminAction {
            target_id: Some(judgment.credit_registration_id),
            before_state: Some(CreditRegistrationState::Pending),
            after_state: Some(CreditRegistrationState::LikelyIgnoringLinkingEmails),
            details: Some(serde_json::to_value(details)?),
            affected_row_count: Some(1),
            ..NewCreditRegistrationAdminAction::new(
                CreditRegistrationAdminAction::MarkLikelyIgnoringLinkingEmails,
                CreditRegistrationAdminActionTarget::CreditRegistration,
                judgment.actor_user_id,
                judgment.actor_role,
            )
        },
    )
    .await?;
    Ok(())
}

/// A mail [`claim_past_caps`] claimed.
struct ClaimedPastCaps {
    linking_email_id: Uuid,
    /// Capped mails retired to make room for it.
    retired_count: i64,
}

/// Claims the mail through the ordinary path, and where the caps or an unused link refuse it,
/// retires the mails in the way as an audited override and claims again. `None` when even that
/// left no slot.
async fn claim_past_caps(
    conn: &mut PgConnection,
    person: &DiscoveredPerson,
    actor_user_id: Uuid,
    actor_role: &str,
    override_reason: &str,
) -> ModelResult<Option<ClaimedPastCaps>> {
    if let Some(linking_email_id) = claim_linking_mail_id(conn, person).await? {
        return Ok(Some(ClaimedPastCaps {
            linking_email_id,
            retired_count: 0,
        }));
    }
    let retired =
        retire_capped_mails(conn, actor_user_id, actor_role, person, override_reason).await?;
    Ok(claim_linking_mail_id(conn, person)
        .await?
        .map(|linking_email_id| ClaimedPastCaps {
            linking_email_id,
            retired_count: retired.retired_count,
        }))
}

/// Queues the notices of `kind` without a link to `recipients`, and returns where they went.
async fn queue_notices(
    conn: &mut PgConnection,
    credit_registration_id: Uuid,
    recipients: &LikelyIgnoringRecipients,
    kind: LikelyIgnoringLinkingMailKind,
    base_url: &str,
) -> ModelResult<Result<Vec<String>, MissingNoticeTemplate>> {
    let notice_recipients = recipients.notice_recipients();
    if notice_recipients.is_empty() {
        return Ok(Ok(Vec::new()));
    }
    let notices = match LikelyIgnoringNotices::prepare(
        conn,
        credit_registration_id,
        kind.notice_template_type(),
        &recipients.masked_sisu_address,
        base_url,
    )
    .await?
    {
        Ok(notices) => notices,
        Err(missing) => return Ok(Err(missing)),
    };
    let mut sent_to = Vec::new();
    for recipient in notice_recipients {
        notices.queue(conn, recipient).await?;
        sent_to.push(recipient.address().to_string());
    }
    Ok(Ok(sent_to))
}

/// A likely-ignoring link that expired unused while registrations still follow it, owed its one
/// reminder.
struct DueReminder {
    linking_email_id: Uuid,
    /// The registration the expired mail was sent for.
    credit_registration_id: Uuid,
    student_number: DbSecret,
    sisu_person_id: DbSecret,
    first_names: Option<DbSecret>,
    last_name: Option<DbSecret>,
    emailed_to: DbSecret,
    course_id: Option<Uuid>,
    external_credit_target_id: Option<Uuid>,
    requested_by_user_id: Uuid,
    other_sisu_address: Option<DbSecret>,
}

/// What [`send_due_reminders`] did.
#[derive(Debug, Default)]
pub struct SentReminders {
    pub sent_count: i64,
    /// Reminders left for the next run because a notice has no template in the language.
    pub missing_templates: Vec<MissingNoticeTemplate>,
}

/// Sends the one reminder owed for each scoped likely-ignoring link that expired unused while a
/// registration in `likely_ignoring_linking_emails` follows it: a fresh link to the same Sisu
/// address past the caps, and notices to the other addresses. All followers follow the reminder, so
/// each address gets one email.
///
/// A reminder the claim refuses, that misses a template or that fails (logged) is retried next run.
/// None goes out once the account has a student number or the number is linked to an account.
pub async fn send_due_reminders(
    conn: &mut PgConnection,
    course_id: Option<Uuid>,
    external_credit_target_id: Option<Uuid>,
    base_url: &str,
    limit: i64,
) -> ModelResult<SentReminders> {
    // Retired mail rows count: an override soft-deletes the very mail whose link is checked here.
    let due = sqlx::query_as!(
        DueReminder,
        r#"
SELECT e.id AS "linking_email_id!",
  e.credit_registration_id AS "credit_registration_id!",
  e.student_number AS "student_number!",
  e.sisu_person_id AS "sisu_person_id!",
  t.first_names AS "first_names?: DbSecret",
  t.last_name AS "last_name?: DbSecret",
  e.emailed_to AS "emailed_to!",
  e.course_id,
  e.external_credit_target_id,
  e.requested_by_user_id AS "requested_by_user_id!",
  e.other_sisu_address AS "other_sisu_address?: DbSecret"
FROM credit_registration_account_linking_emails e
  JOIN student_number_verification_tokens t ON t.id = e.student_number_verification_token_id
WHERE e.likely_ignoring_kind <> 'reminder'
  AND t.used_at IS NULL
  AND t.expires_at <= now()
  AND ($1::uuid IS NULL OR e.course_id = $1)
  AND ($2::uuid IS NULL OR e.external_credit_target_id = $2)
  AND EXISTS (
    SELECT 1
    FROM credit_registrations cr
    WHERE cr.likely_ignoring_linking_email_id = e.id
      AND cr.state = 'likely_ignoring_linking_emails'
      AND cr.deleted_at IS NULL
      AND cr.superseded_by_id IS NULL
  )
ORDER BY e.sent_at
LIMIT $3
        "#,
        course_id,
        external_credit_target_id,
        limit,
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut outcome = SentReminders::default();
    for reminder in due {
        match send_reminder(conn, &reminder, base_url).await {
            Ok(ReminderOutcome::Sent) => outcome.sent_count += 1,
            Ok(ReminderOutcome::NotSent) => {}
            Ok(ReminderOutcome::MissingTemplate(missing)) => {
                outcome.missing_templates.push(missing);
            }
            Err(error) => {
                warn!(linking_email_id = %reminder.linking_email_id, ?error, "Likely-ignoring reminder failed");
            }
        }
    }
    Ok(outcome)
}

enum ReminderOutcome {
    Sent,
    NotSent,
    MissingTemplate(MissingNoticeTemplate),
}

/// A registration following a likely-ignoring mail.
struct Follower {
    id: Uuid,
    user_id: Uuid,
}

async fn send_reminder(
    conn: &mut PgConnection,
    reminder: &DueReminder,
    base_url: &str,
) -> ModelResult<ReminderOutcome> {
    let mut tx = conn.begin().await?;
    let Some(source) =
        LinkingMailSource::from_ids(reminder.course_id, reminder.external_credit_target_id)
    else {
        return Ok(ReminderOutcome::NotSent);
    };
    let followers = sqlx::query_as!(
        Follower,
        r#"
SELECT id,
  user_id
FROM credit_registrations
WHERE likely_ignoring_linking_email_id = $1
  AND state = 'likely_ignoring_linking_emails'
  AND deleted_at IS NULL
  AND superseded_by_id IS NULL
ORDER BY id
FOR UPDATE
        "#,
        reminder.linking_email_id,
    )
    .fetch_all(&mut *tx)
    .await?;
    // The mail's own registration keeps it when it still follows it; else one sharing it does.
    let Some(owner) = followers
        .iter()
        .find(|follower| follower.id == reminder.credit_registration_id)
        .or(followers.first())
    else {
        return Ok(ReminderOutcome::NotSent);
    };
    // The preconditions move the rows on once the account or another one has the number.
    if student_number_refusal(
        &mut tx,
        owner.user_id,
        reminder.student_number.expose_secret(),
    )
    .await?
    .is_some()
    {
        return Ok(ReminderOutcome::NotSent);
    }
    let account_email = crate::user_details::get_user_details_by_user_id(&mut tx, owner.user_id)
        .await?
        .email;
    let Some(recipients) = LikelyIgnoringRecipients::plan(
        Some(reminder.emailed_to.expose_secret()),
        expose_option(&reminder.other_sisu_address),
        Some(&account_email),
    ) else {
        return Ok(ReminderOutcome::NotSent);
    };
    let kind = LikelyIgnoringLinkingMailKind::Reminder;
    let person = DiscoveredPerson {
        sisu_person_id: reminder.sisu_person_id.clone(),
        student_number: reminder.student_number.clone(),
        first_names: reminder.first_names.clone(),
        last_name: reminder.last_name.clone(),
        source,
        address: Some(reminder.emailed_to.clone()),
        likely_ignoring_mail: Some(LikelyIgnoringMail {
            credit_registration_id: owner.id,
            kind,
            requested_by_user_id: reminder.requested_by_user_id,
            other_sisu_address: reminder.other_sisu_address.clone(),
        }),
    };
    let Some(claimed) = claim_past_caps(
        &mut tx,
        &person,
        reminder.requested_by_user_id,
        credit_registration_admin_actions::GLOBAL_ADMIN_ROLE,
        REMINDER_OVERRIDE_REASON,
    )
    .await?
    else {
        return Ok(ReminderOutcome::NotSent);
    };
    // Returning before the commit rolls the claim back too.
    if let Err(missing) = queue_notices(&mut tx, owner.id, &recipients, kind, base_url).await? {
        return Ok(ReminderOutcome::MissingTemplate(missing));
    }
    let follower_ids: Vec<Uuid> = followers.iter().map(|follower| follower.id).collect();
    credit_registrations::set_likely_ignoring_linking_email(
        &mut tx,
        &follower_ids,
        claimed.linking_email_id,
    )
    .await?;
    tx.commit().await?;
    Ok(ReminderOutcome::Sent)
}

/// Where a student likely ignoring linking emails is sent: the registration's status page while it
/// is their only one in that state, else the studies page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LikelyIgnoringPage {
    Status(RegistrationStatusPage),
    Studies,
}

impl LikelyIgnoringPage {
    /// `status_page` is the registration's; `likely_ignoring_count` counts the student's
    /// registrations in the state.
    pub fn choose(status_page: Option<RegistrationStatusPage>, likely_ignoring_count: i64) -> Self {
        match status_page {
            Some(page) if likely_ignoring_count <= 1 => Self::Status(page),
            _ => Self::Studies,
        }
    }

    /// The site-relative path.
    pub fn path(self) -> String {
        match self {
            Self::Status(page) => page.path(),
            Self::Studies => "/profile/studies".to_string(),
        }
    }

    /// The absolute address under `base_url`.
    pub fn url(self, base_url: &str) -> String {
        absolute_url(base_url, &self.path())
    }
}

/// The site-wide banner a student sees while a registration of theirs is in
/// `likely_ignoring_linking_emails`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct LikelyIgnoringBanner {
    /// Site-relative: the registration's status page, or the studies page when there are several.
    pub link_path: String,
    /// Whether `link_path` is a registration's status page rather than the studies page.
    pub links_to_status_page: bool,
}

/// The signed-in student's banner; `None` for nearly everyone.
pub async fn get_likely_ignoring_banner(
    conn: &mut PgConnection,
    user_id: Uuid,
) -> ModelResult<Option<LikelyIgnoringBanner>> {
    let rows = sqlx::query!(
        r#"
SELECT cr.course_module_id,
  t.moocfi_course_id AS "moocfi_course_id?"
FROM credit_registrations cr
  LEFT JOIN external_credit_targets t ON t.id = cr.external_credit_target_id
WHERE cr.user_id = $1
  AND cr.state = 'likely_ignoring_linking_emails'
  AND cr.superseded_by_id IS NULL
  AND cr.deleted_at IS NULL
ORDER BY cr.created_at,
  cr.id
        "#,
        user_id,
    )
    .fetch_all(conn)
    .await?;
    let Some(first) = rows.first() else {
        return Ok(None);
    };
    let page = LikelyIgnoringPage::choose(
        RegistrationStatusPage::from_ids(first.course_module_id, first.moocfi_course_id),
        i64::try_from(rows.len()).unwrap_or(i64::MAX),
    );
    Ok(Some(LikelyIgnoringBanner {
        link_path: page.path(),
        links_to_status_page: matches!(page, LikelyIgnoringPage::Status(_)),
    }))
}
