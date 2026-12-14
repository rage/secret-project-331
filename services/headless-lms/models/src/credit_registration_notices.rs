//! Notices staff put up by hand in the database for students on the credit registration page, for
//! example while Sisu is down.

use utoipa::ToSchema;

use crate::library::credit_registration::StudentFacingCreditRegistrationStatus;
use crate::prelude::*;

/// A notice in force now.
#[derive(Debug, Clone, PartialEq)]
pub struct CreditRegistrationNotice {
    pub id: Uuid,
    pub student_facing_statuses: Vec<StudentFacingCreditRegistrationStatus>,
    pub course_id: Option<Uuid>,
    pub course_module_id: Option<Uuid>,
    /// Never empty: a notice without text is left out.
    pub translations: Vec<CreditRegistrationNoticeTranslation>,
}

/// The plain-text content of a notice in one language.
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct CreditRegistrationNoticeTranslation {
    pub language_code: String,
    pub content: String,
}

impl CreditRegistrationNotice {
    /// Whether the notice is for a registration of this status and subject. A mooc.fi registration
    /// has no course or module, so only notices for every course apply to it.
    pub fn applies_to(
        &self,
        status: StudentFacingCreditRegistrationStatus,
        course_id: Option<Uuid>,
        course_module_id: Option<Uuid>,
    ) -> bool {
        self.student_facing_statuses.contains(&status)
            && self.course_id.is_none_or(|id| course_id == Some(id))
            && self
                .course_module_id
                .is_none_or(|id| course_module_id == Some(id))
    }
}

/// The notices in force now, oldest first.
pub async fn get_active(conn: &mut PgConnection) -> ModelResult<Vec<CreditRegistrationNotice>> {
    let rows = sqlx::query!(
        r#"
SELECT n.id,
  n.student_facing_statuses AS "statuses: Vec<StudentFacingCreditRegistrationStatus>",
  n.course_id,
  n.course_module_id,
  t.language_code,
  t.content
FROM credit_registration_notices n
  JOIN credit_registration_notice_translations t ON t.credit_registration_notice_id = n.id
  AND t.deleted_at IS NULL
WHERE n.deleted_at IS NULL
  AND (
    n.starts_at IS NULL
    OR n.starts_at <= now()
  )
  AND (
    n.ends_at IS NULL
    OR n.ends_at > now()
  )
ORDER BY n.created_at,
  n.id,
  t.language_code
        "#,
    )
    .fetch_all(conn)
    .await?;

    let mut notices: Vec<CreditRegistrationNotice> = Vec::new();
    for row in rows {
        let translation = CreditRegistrationNoticeTranslation {
            language_code: row.language_code,
            content: row.content,
        };
        match notices.last_mut() {
            Some(notice) if notice.id == row.id => notice.translations.push(translation),
            _ => notices.push(CreditRegistrationNotice {
                id: row.id,
                student_facing_statuses: row.statuses,
                course_id: row.course_id,
                course_module_id: row.course_module_id,
                translations: vec![translation],
            }),
        }
    }
    Ok(notices)
}
