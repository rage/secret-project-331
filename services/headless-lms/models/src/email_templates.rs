use std::collections::HashMap;

use crate::library::credit_registration::account_linking::link_student_number_url;
use crate::library::credit_registration::hand_check_emails::student_number_settings_url;
use crate::library::credit_registration::student_notifications::RegistrationStatusPage;
use crate::prelude::*;
use utoipa::ToSchema;

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Hash, Clone, Copy, sqlx::Type, ToSchema)]
#[sqlx(type_name = "email_template_type", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum EmailTemplateType {
    ResetPasswordEmail,
    DeleteUserEmail,
    ConfirmEmailCode,
    Generic,
    CreditRegistrationAccountLinking,
    VerifyEmailAddress,
    CreditRegistrationActionNeeded,
    CreditRegistrationRegistered,
    TeacherNewsletter,
    VerifyNetwork,
    CourseDesignerWeeklyDigest,
    /// Daily, to global admins: every platform whose scores do not arrive.
    LtiFailureDigest,
    /// An admin checked Sisu by hand and found no enrollment behind the student's press.
    CreditRegistrationNotEnrolled,
    /// An admin checked Sisu by hand and found the student enrolled on another course.
    CreditRegistrationWrongCourse,
    /// To the Sisu address of a student whose number is linked to an older account.
    CreditRegistrationOldAccountSisuAddress,
    /// To the older account's own address when it is not the Sisu address: the new linking email
    /// goes to the Sisu address instead.
    CreditRegistrationOldAccountHolderAddress,
    /// To the waiting account when the two accounts are confirmed to be one person.
    CreditRegistrationOldAccountConfirmed,
    /// To the waiting account when only an admin judged the two accounts to be one person: names no
    /// course and masks the old address.
    CreditRegistrationOldAccountUnconfirmed,
    /// To the Sisu address of a student likely ignoring linking emails: a fresh link, after earlier
    /// linking emails went unanswered.
    CreditRegistrationLikelyIgnoringLinkAfterEarlierEmails,
    /// As [`Self::CreditRegistrationLikelyIgnoringLinkAfterEarlierEmails`], for a student never
    /// emailed before.
    CreditRegistrationLikelyIgnoringLinkFirstContact,
    /// The one reminder, with another fresh link, once the first expired unused.
    CreditRegistrationLikelyIgnoringLinkReminder,
    /// To the student's other addresses: what the link email to the masked Sisu address is about.
    CreditRegistrationLikelyIgnoringNoticeAfterEarlierEmails,
    CreditRegistrationLikelyIgnoringNoticeFirstContact,
    CreditRegistrationLikelyIgnoringNoticeReminder,
}

impl EmailTemplateType {
    /// Whether substitutions come from `email_deliveries.placeholders` instead of the recipient's
    /// account, which may not exist.
    pub fn uses_placeholder_bag(self) -> bool {
        matches!(
            self,
            Self::CreditRegistrationAccountLinking
                | Self::CreditRegistrationActionNeeded
                | Self::CreditRegistrationRegistered
                | Self::CourseDesignerWeeklyDigest
                | Self::LtiFailureDigest
                | Self::CreditRegistrationNotEnrolled
                | Self::CreditRegistrationWrongCourse
                | Self::CreditRegistrationOldAccountSisuAddress
                | Self::CreditRegistrationOldAccountHolderAddress
                | Self::CreditRegistrationOldAccountConfirmed
                | Self::CreditRegistrationOldAccountUnconfirmed
                | Self::CreditRegistrationLikelyIgnoringLinkAfterEarlierEmails
                | Self::CreditRegistrationLikelyIgnoringLinkFirstContact
                | Self::CreditRegistrationLikelyIgnoringLinkReminder
                | Self::CreditRegistrationLikelyIgnoringNoticeAfterEarlierEmails
                | Self::CreditRegistrationLikelyIgnoringNoticeFirstContact
                | Self::CreditRegistrationLikelyIgnoringNoticeReminder
        )
    }

    /// Made-up values for every placeholder the sender fills in mails of this type, for previews
    /// and test sends. Keys must match what the sender and the credit registration jobs put in.
    pub fn sample_placeholders(self, base_url: &str) -> HashMap<String, String> {
        let base_url = base_url.trim_end_matches('/');
        let sample_id = Uuid::nil();
        let sample_status_page = RegistrationStatusPage::CourseModule {
            course_module_id: sample_id,
        };
        let values: Vec<(&str, String)> = match self {
            Self::Generic => vec![],
            Self::TeacherNewsletter => vec![],
            Self::ResetPasswordEmail => vec![(
                "RESET_LINK",
                format!("{base_url}/reset-user-password/{sample_id}"),
            )],
            Self::DeleteUserEmail
            | Self::ConfirmEmailCode
            | Self::VerifyEmailAddress
            | Self::VerifyNetwork => {
                vec![("CODE", "123456".to_string())]
            }
            Self::CreditRegistrationAccountLinking => vec![
                (
                    "LINK",
                    link_student_number_url(base_url, &sample_id.to_string()),
                ),
                ("NAME", "Alex".to_string()),
                ("STUDENT_NUMBER", "012345678".to_string()),
                ("COURSE_NAME", "Introduction to Programming".to_string()),
            ],
            Self::CreditRegistrationActionNeeded | Self::CreditRegistrationRegistered => vec![
                ("NAME", "Alex".to_string()),
                ("COURSE_NAME", "Introduction to Programming".to_string()),
                ("MODULE_NAME", "Part 2".to_string()),
                ("CREDITS", "5".to_string()),
                ("ENROLMENT_LINK", "https://example.com/enrol".to_string()),
                ("STATUS_LINK", sample_status_page.url(base_url)),
            ],
            Self::CreditRegistrationNotEnrolled | Self::CreditRegistrationWrongCourse => vec![
                ("COURSE_NAME", "Introduction to Programming".to_string()),
                ("COURSE_CODE", "TKT10002".to_string()),
                ("DATE", "December 15, 2026".to_string()),
                ("WRONG_COURSE", "TKT10003 Advanced Course in Programming".to_string()),
                (
                    "TEAM_MESSAGE",
                    "Choose the open university implementation.".to_string(),
                ),
                ("STATUS_LINK", sample_status_page.url(base_url)),
            ],
            Self::CreditRegistrationOldAccountSisuAddress
            | Self::CreditRegistrationOldAccountHolderAddress
            | Self::CreditRegistrationOldAccountConfirmed
            | Self::CreditRegistrationOldAccountUnconfirmed => vec![
                ("COURSE_NAME", "Introduction to Programming".to_string()),
                ("OLD_ADDRESS", "m*****n@example.com".to_string()),
                ("NEW_ADDRESS", "m*****n@example.com".to_string()),
                ("SETTINGS_LINK", student_number_settings_url(base_url)),
            ],
            Self::CreditRegistrationLikelyIgnoringLinkAfterEarlierEmails
            | Self::CreditRegistrationLikelyIgnoringLinkFirstContact
            | Self::CreditRegistrationLikelyIgnoringLinkReminder => vec![
                (
                    "LINK",
                    link_student_number_url(base_url, &sample_id.to_string()),
                ),
                ("NAME", "Alex".to_string()),
                ("STUDENT_NUMBER", "012345678".to_string()),
                ("COURSE_NAME", "Introduction to Programming".to_string()),
                ("MASKED_SISU_ADDRESS", "m*****n@example.com".to_string()),
                ("STATUS_LINK", sample_status_page.url(base_url)),
            ],
            Self::CreditRegistrationLikelyIgnoringNoticeAfterEarlierEmails
            | Self::CreditRegistrationLikelyIgnoringNoticeFirstContact
            | Self::CreditRegistrationLikelyIgnoringNoticeReminder => vec![
                ("COURSE_NAME", "Introduction to Programming".to_string()),
                ("MASKED_SISU_ADDRESS", "m*****n@example.com".to_string()),
                ("STATUS_LINK", sample_status_page.url(base_url)),
            ],
            Self::LtiFailureDigest => vec![
                ("PLATFORM_COUNT", "1".to_string()),
                ("GIVEN_UP_COUNT", "2".to_string()),
                ("FAILING_COUNT", "1".to_string()),
                (
                    "DETAILS",
                    "[Example University] Exam Introduction to Programming: 2 given up, 1 still tried.".to_string(),
                ),
                (
                    "LOG_LINK",
                    format!("{base_url}/manage/lti/launches?view=service-calls"),
                ),
            ],
            Self::CourseDesignerWeeklyDigest => vec![
                ("PLAN_NAME", "Introduction to Programming".to_string()),
                ("ACTIVE_STAGE", "Design".to_string()),
                ("ACTIVE_STAGE_ENDS_ON", "March 31, 2027".to_string()),
                ("SCHEDULE_STATUS", "The phase is on schedule.".to_string()),
                (
                    "COMPLETED_TASKS_LAST_WEEK",
                    "Learning goals; Content format".to_string(),
                ),
                ("COMPLETED_TASK_COUNT", "7".to_string()),
                ("TASK_COUNT", "24".to_string()),
                (
                    "COURSE_STATUS",
                    "3 pages still need content. 1 chapter has no exercises. The course is not published yet."
                        .to_string(),
                ),
                (
                    "PLAN_LINK",
                    format!("{base_url}/manage/course-plans/{sample_id}/workspace?stage=design"),
                ),
            ],
        };
        values
            .into_iter()
            .map(|(key, value)| (key.to_string(), value))
            .collect()
    }
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]

pub struct EmailTemplate {
    pub id: Uuid,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
    pub content: Option<serde_json::Value>,
    #[serde(rename = "template_type")]
    #[schema(rename = "template_type")]
    pub email_template_type: EmailTemplateType,
    pub subject: Option<String>,
    pub exercise_completions_threshold: Option<i32>,
    pub points_threshold: Option<i32>,
    pub course_id: Option<Uuid>,
    pub language: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]

pub struct EmailTemplateNew {
    pub template_type: EmailTemplateType,
    pub language: Option<String>,
    pub content: Option<serde_json::Value>,
    pub subject: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]

pub struct EmailTemplateUpdate {
    pub template_type: EmailTemplateType,
    pub subject: String,
    pub content: serde_json::Value,
    pub exercise_completions_threshold: Option<i32>,
    pub points_threshold: Option<i32>,
}

pub async fn get_email_templates(
    conn: &mut PgConnection,
    course_id: Uuid,
) -> ModelResult<Vec<EmailTemplate>> {
    let res = sqlx::query_as!(
        EmailTemplate,
        r#"
SELECT *
FROM email_templates
WHERE course_id = $1
  AND deleted_at IS NULL
        "#,
        course_id
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

pub async fn get_all_email_templates(conn: &mut PgConnection) -> ModelResult<Vec<EmailTemplate>> {
    let res = sqlx::query_as!(
        EmailTemplate,
        r#"
SELECT *
FROM email_templates
WHERE deleted_at IS NULL
        "#,
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

pub async fn get_generic_email_template_by_type_and_language(
    conn: &mut PgConnection,
    template_type: EmailTemplateType,
    language: &str,
) -> ModelResult<EmailTemplate> {
    let res = sqlx::query_as!(
        EmailTemplate,
        r#"
SELECT *
FROM email_templates
WHERE email_template_type = $1
  AND course_id IS NULL
  AND deleted_at IS NULL
  AND (
    language = $2
    OR language = 'en'
    OR language IS NULL
  )
ORDER BY CASE
    WHEN language = $2 THEN 0
    WHEN language = 'en' THEN 1
    WHEN language IS NULL THEN 2
    ELSE 3
  END
LIMIT 1
        "#,
        template_type as EmailTemplateType,
        language
    )
    .fetch_one(conn)
    .await?;
    Ok(res)
}

/// Whether a generic template of this type would actually be found: checks only the `"en"` and
/// `NULL` language rows, the two the lookup above always falls back to regardless of the caller's
/// UI language.
pub async fn generic_email_template_exists(
    conn: &mut PgConnection,
    template_type: EmailTemplateType,
) -> ModelResult<bool> {
    let res = sqlx::query_scalar!(
        r#"
SELECT EXISTS(
  SELECT 1
  FROM email_templates
  WHERE email_template_type = $1
    AND course_id IS NULL
    AND deleted_at IS NULL
    AND (language = 'en' OR language IS NULL)
) AS "exists!"
        "#,
        template_type as EmailTemplateType,
    )
    .fetch_one(conn)
    .await?;
    Ok(res)
}

pub async fn insert_email_template(
    conn: &mut PgConnection,
    course_id: Option<Uuid>,
    email_template: EmailTemplateNew,
    subject: Option<&'_ str>,
) -> ModelResult<EmailTemplate> {
    let subject_to_use = email_template.subject.as_deref().or(subject);
    let res = sqlx::query_as!(
        EmailTemplate,
        r#"
INSERT INTO email_templates (
    email_template_type,
    course_id,
    subject,
    language,
    content
  )
VALUES ($1, $2, $3, $4, $5) ON CONFLICT (email_template_type, language, deleted_at)
WHERE course_id IS NULL
  AND deleted_at IS NULL DO
UPDATE
SET subject = COALESCE(EXCLUDED.subject, email_templates.subject),
  content = COALESCE(EXCLUDED.content, email_templates.content),
  updated_at = NOW()
RETURNING *
        "#,
        email_template.template_type as EmailTemplateType,
        course_id,
        subject_to_use,
        email_template.language,
        email_template.content,
    )
    .fetch_one(conn)
    .await?;
    Ok(res)
}

/// Inserts a global template, or returns `None` if a live one of the same type and language exists.
/// Unlike [`insert_email_template`], never overwrites the existing row.
pub async fn insert_global_email_template_if_absent(
    conn: &mut PgConnection,
    email_template: EmailTemplateNew,
) -> ModelResult<Option<EmailTemplate>> {
    let res = sqlx::query_as!(
        EmailTemplate,
        r#"
INSERT INTO email_templates (
    email_template_type,
    subject,
    language,
    content
  )
VALUES ($1, $2, $3, $4) ON CONFLICT (email_template_type, language, deleted_at)
WHERE course_id IS NULL
  AND deleted_at IS NULL DO NOTHING
RETURNING *
        "#,
        email_template.template_type as EmailTemplateType,
        email_template.subject,
        email_template.language,
        email_template.content,
    )
    .fetch_optional(conn)
    .await?;
    Ok(res)
}

pub async fn get_email_template(
    conn: &mut PgConnection,
    email_template_id: Uuid,
) -> ModelResult<EmailTemplate> {
    let res = sqlx::query_as!(
        EmailTemplate,
        r#"
SELECT *
FROM email_templates
WHERE id = $1
  AND deleted_at IS NULL
        "#,
        email_template_id
    )
    .fetch_one(conn)
    .await?;
    Ok(res)
}

/// The language a template's mails are rendered in: its own, else its course's. `None` for a global
/// template without one.
pub async fn get_language(
    conn: &mut PgConnection,
    email_template_id: Uuid,
) -> ModelResult<Option<String>> {
    let res = sqlx::query_scalar!(
        r#"
SELECT email_template_language(et) AS language
FROM email_templates et
WHERE et.id = $1
  AND et.deleted_at IS NULL
        "#,
        email_template_id
    )
    .fetch_one(conn)
    .await?;
    Ok(res)
}

pub async fn update_email_template(
    conn: &mut PgConnection,
    email_template_id: Uuid,
    email_template_update: EmailTemplateUpdate,
) -> ModelResult<EmailTemplate> {
    let res = sqlx::query_as!(
        EmailTemplate,
        r#"
UPDATE email_templates
SET email_template_type = $1,
  subject = $2,
  content = $3,
  exercise_completions_threshold = $4,
  points_threshold = $5
WHERE id = $6
  AND deleted_at IS NULL
RETURNING *
  "#,
        email_template_update.template_type as EmailTemplateType,
        email_template_update.subject,
        email_template_update.content,
        email_template_update.exercise_completions_threshold,
        email_template_update.points_threshold,
        email_template_id
    )
    .fetch_one(conn)
    .await?;
    Ok(res)
}

pub async fn delete_email_template(
    conn: &mut PgConnection,
    email_template_id: Uuid,
) -> ModelResult<EmailTemplate> {
    let deleted = sqlx::query_as!(
        EmailTemplate,
        r#"
UPDATE email_templates
SET deleted_at = NOW()
WHERE id = $1
  AND deleted_at IS NULL
RETURNING *
  "#,
        email_template_id
    )
    .fetch_one(&mut *conn)
    .await?;
    // The sender claims only deliveries of live templates, so unsent ones would stay queued forever.
    sqlx::query!(
        "
UPDATE email_deliveries
SET deleted_at = NOW()
WHERE email_template_id = $1
  AND sent = FALSE
  AND deleted_at IS NULL
        ",
        email_template_id
    )
    .execute(conn)
    .await?;
    Ok(deleted)
}

/// The language a course's emails are written in: `fi-FI` and `fi_FI` both mean `fi`. The course's,
/// not the recipient's, who may have no account here and records no UI language.
pub fn template_language(course_language_code: &str) -> String {
    course_language_code
        .split(['-', '_'])
        .next()
        .unwrap_or(course_language_code)
        .to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_locale_narrows_to_the_language_the_templates_are_stored_under() {
        assert_eq!(template_language("fi-FI"), "fi");
        assert_eq!(template_language("en_US"), "en");
        assert_eq!(template_language("en"), "en");
    }
}
