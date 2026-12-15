//! The emails an admin's enrollment verdict sends the student, and the old-account instruction
//! emails, queued in the transaction that records the action.

use chrono::{Datelike, NaiveDate};
use serde_json::json;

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
        "#,
        credit_registration_id,
        checked_at,
    )
    .fetch_one(conn)
    .await?;
    let status_page = match (row.course_module_id, row.moocfi_course_id) {
        (Some(course_module_id), _) => RegistrationStatusPage::CourseModule { course_module_id },
        (None, Some(moocfi_course_id)) => RegistrationStatusPage::Moocfi { moocfi_course_id },
        (None, None) => {
            return Err(model_err!(
                PreconditionFailed,
                "The registration has no page to link to.".to_string()
            ));
        }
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

/// The date as the email's language writes it.
pub fn format_date(date: NaiveDate, language: &str) -> String {
    match language {
        "fi" => format!("{}.{}.{}", date.day(), date.month(), date.year()),
        "sv" => {
            const MONTHS: [&str; 12] = [
                "januari",
                "februari",
                "mars",
                "april",
                "maj",
                "juni",
                "juli",
                "augusti",
                "september",
                "oktober",
                "november",
                "december",
            ];
            format!(
                "{} {} {}",
                date.day(),
                MONTHS[date.month0() as usize],
                date.year()
            )
        }
        _ => date.format("%B %-d, %Y").to_string(),
    }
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
    format!(
        "{}/user-settings/student-number",
        base_url.trim_end_matches('/')
    )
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
