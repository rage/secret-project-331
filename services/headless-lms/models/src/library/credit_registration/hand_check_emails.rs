//! The emails an admin's enrollment verdict sends the student, the old-account instruction emails
//! and the likely-ignoring notices, queued in the transaction that records the action.

use chrono::NaiveDate;
use headless_lms_utils::course_url::absolute_url;
use serde_json::json;

use super::likely_ignoring::LikelyIgnoringPage;
use super::old_account::PlannedInstructionEmail;
use super::student_notifications::RegistrationStatusPage;
use crate::credit_registration_verdicts::{
    CreditRegistrationVerdict, CreditRegistrationVerdictKind,
};
use crate::email_deliveries::{
    insert_email_delivery_to_address, insert_email_delivery_with_placeholders,
};
use crate::email_templates::{
    EmailTemplateType, get_generic_email_template_by_type_and_language, template_language,
};
use crate::prelude::*;

/// What a registration's emails name, read in one go.
struct RegistrationEmailFacts {
    user_id: Uuid,
    status_page: RegistrationStatusPage,
    course_name: String,
    course_code: Option<String>,
    /// The template language: the course's, as the other registration emails use.
    language: String,
    /// The verdict's day in Helsinki, which is the date the student is told.
    checked_on: Option<NaiveDate>,
}

async fn registration_email_facts(
    conn: &mut PgConnection,
    credit_registration_id: Uuid,
    checked_at: Option<DateTime<Utc>>,
) -> ModelResult<RegistrationEmailFacts> {
    let row = sqlx::query!(
        r#"
SELECT cr.user_id,
  cr.course_module_id,
  t.moocfi_course_id AS "moocfi_course_id?",
  COALESCE(c.name, code.name, t.name) AS "course_name!",
  COALESCE(c.language_code, t.language_code) AS "language_code!",
  NULLIF(TRIM(subj.uh_course_code), '') AS course_code,
  ($2::timestamptz AT TIME ZONE 'Europe/Helsinki')::date AS checked_on
FROM credit_registrations cr
  JOIN credit_registration_subjects subj ON subj.subject_id = cr.subject_id
  LEFT JOIN courses c ON c.id = cr.course_id
  LEFT JOIN external_credit_targets t ON t.id = cr.external_credit_target_id
  LEFT JOIN external_credit_target_codes code ON code.id = cr.external_credit_target_code_id
WHERE cr.id = $1
  AND cr.deleted_at IS NULL
        "#,
        credit_registration_id,
        checked_at,
    )
    .fetch_one(conn)
    .await?;
    let Some(status_page) =
        RegistrationStatusPage::from_ids(row.course_module_id, row.moocfi_course_id)
    else {
        return Err(model_err!(
            PreconditionFailed,
            "The registration has no page to link to.".to_string()
        ));
    };
    Ok(RegistrationEmailFacts {
        user_id: row.user_id,
        status_page,
        course_name: row.course_name,
        course_code: row.course_code,
        language: template_language(&row.language_code),
        checked_on: row.checked_on,
    })
}

/// The date as the email's language writes it; Finland Swedish writes dates like Finnish.
fn format_date(date: NaiveDate, language: &str) -> String {
    let format = if matches!(language, "fi" | "sv") {
        "%-d.%-m.%Y"
    } else {
        "%B %-d, %Y"
    };
    date.format(format).to_string()
}

async fn template_id(
    conn: &mut PgConnection,
    template_type: EmailTemplateType,
    language: &str,
) -> ModelResult<Uuid> {
    Ok(
        get_generic_email_template_by_type_and_language(conn, template_type, language)
            .await?
            .id,
    )
}

/// Queues the email telling the student about `verdict`, and returns the delivery.
///
/// Errors on a `handled_another_way` verdict, which sends nothing, and when no template exists in
/// the course's language or English.
pub async fn queue_verdict_email(
    conn: &mut PgConnection,
    verdict: &CreditRegistrationVerdict,
    base_url: &str,
) -> ModelResult<Uuid> {
    let template_type = match verdict.kind {
        CreditRegistrationVerdictKind::NotEnrolled => {
            EmailTemplateType::CreditRegistrationNotEnrolled
        }
        CreditRegistrationVerdictKind::WrongCourse => {
            EmailTemplateType::CreditRegistrationWrongCourse
        }
        CreditRegistrationVerdictKind::HandledAnotherWay => {
            return Err(model_err!(
                PreconditionFailed,
                "Canceling as handled another way sends no email.".to_string()
            ));
        }
    };
    let facts = registration_email_facts(
        conn,
        verdict.credit_registration_id,
        Some(verdict.created_at),
    )
    .await?;
    let template = template_id(conn, template_type, &facts.language).await?;
    let placeholders = json!({
        "COURSE_NAME": facts.course_name,
        "COURSE_CODE": facts.course_code.unwrap_or_default(),
        "DATE": facts
            .checked_on
            .map(|date| format_date(date, &facts.language))
            .unwrap_or_default(),
        "WRONG_COURSE": verdict.wrong_course.as_deref().unwrap_or_default(),
        "TEAM_MESSAGE": verdict.message.as_deref().unwrap_or_default(),
        "STATUS_LINK": facts.status_page.url(base_url),
    });
    insert_email_delivery_with_placeholders(conn, facts.user_id, template, &placeholders).await
}

/// The page where a student removes a student number from their account.
pub fn student_number_settings_url(base_url: &str) -> String {
    absolute_url(base_url, "/user-settings/student-number")
}

/// Queues one planned old-account instruction email, and returns the delivery.
pub async fn queue_instruction_email(
    conn: &mut PgConnection,
    planned: &PlannedInstructionEmail,
    credit_registration_id: Uuid,
    base_url: &str,
) -> ModelResult<Uuid> {
    let facts = registration_email_facts(conn, credit_registration_id, None).await?;
    let template = template_id(conn, planned.kind.template_type(), &facts.language).await?;
    let placeholders = json!({
        "COURSE_NAME": facts.course_name,
        "OLD_ADDRESS": planned.old_address,
        "NEW_ADDRESS": planned.new_address.as_deref().unwrap_or_default(),
        "SETTINGS_LINK": student_number_settings_url(base_url),
    });
    if planned.is_to_this_account {
        insert_email_delivery_with_placeholders(conn, facts.user_id, template, &placeholders).await
    } else {
        insert_email_delivery_to_address(conn, &planned.to, template, &placeholders).await
    }
}

/// How many of the student's registrations are in `likely_ignoring_linking_emails`.
async fn count_likely_ignoring(conn: &mut PgConnection, user_id: Uuid) -> ModelResult<i64> {
    let count = sqlx::query_scalar!(
        r#"
SELECT COUNT(*) AS "count!"
FROM credit_registrations
WHERE user_id = $1
  AND state = 'likely_ignoring_linking_emails'
  AND superseded_by_id IS NULL
  AND deleted_at IS NULL
        "#,
        user_id,
    )
    .fetch_one(conn)
    .await?;
    Ok(count)
}

/// Who a likely-ignoring notice goes to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoticeRecipient<'a> {
    /// The registration's own account, mailed through the account; the address is for the record.
    Account(&'a str),
    /// An address with no account behind it here: the person's other Sisu address.
    Address(&'a str),
}

impl<'a> NoticeRecipient<'a> {
    /// The address the notice is for.
    pub fn address(self) -> &'a str {
        match self {
            Self::Account(address) | Self::Address(address) => address,
        }
    }
}

/// One registration's likely-ignoring notices of one template, with what they share read once.
pub struct LikelyIgnoringNotices {
    user_id: Uuid,
    template_id: Uuid,
    placeholders: serde_json::Value,
}

/// A notice template that exists neither in the registration's language nor in English.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissingNoticeTemplate {
    pub template_type: EmailTemplateType,
    pub language: String,
}

impl LikelyIgnoringNotices {
    /// Reads what the registration's notices of `template_type` share.
    pub async fn prepare(
        conn: &mut PgConnection,
        credit_registration_id: Uuid,
        template_type: EmailTemplateType,
        masked_sisu_address: &str,
        base_url: &str,
    ) -> ModelResult<Result<Self, MissingNoticeTemplate>> {
        let facts = registration_email_facts(conn, credit_registration_id, None).await?;
        let template_id = match template_id(conn, template_type, &facts.language).await {
            Ok(id) => id,
            Err(error) if matches!(error.error_type(), ModelErrorType::RecordNotFound) => {
                return Ok(Err(MissingNoticeTemplate {
                    template_type,
                    language: facts.language,
                }));
            }
            Err(error) => return Err(error),
        };
        let page = LikelyIgnoringPage::choose(
            Some(facts.status_page),
            count_likely_ignoring(conn, facts.user_id).await?,
        );
        let placeholders = json!({
            "COURSE_NAME": facts.course_name,
            "MASKED_SISU_ADDRESS": masked_sisu_address,
            "STATUS_LINK": page.url(base_url),
        });
        Ok(Ok(Self {
            user_id: facts.user_id,
            template_id,
            placeholders,
        }))
    }

    /// Queues the notice, which carries no link, and returns the delivery.
    pub async fn queue(
        &self,
        conn: &mut PgConnection,
        recipient: NoticeRecipient<'_>,
    ) -> ModelResult<Uuid> {
        match recipient {
            NoticeRecipient::Account(_) => {
                insert_email_delivery_with_placeholders(
                    conn,
                    self.user_id,
                    self.template_id,
                    &self.placeholders,
                )
                .await
            }
            NoticeRecipient::Address(address) => {
                insert_email_delivery_to_address(
                    conn,
                    address,
                    self.template_id,
                    &self.placeholders,
                )
                .await
            }
        }
    }
}
