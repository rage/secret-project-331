use crate::prelude::*;
use utoipa::ToSchema;

#[derive(Clone, PartialEq, Deserialize, Serialize, Type, ToSchema)]
#[sqlx(type_name = "end_question_type", rename_all = "kebab-case")]
pub enum EndQuestionType {
    FreeText,
    NumericRating,
}

#[derive(Clone, PartialEq, Deserialize, Serialize, ToSchema)]
pub struct CourseModuleEndingQuestion {
    pub id: Uuid,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
    pub course_id: Option<Uuid>,
    pub question_serial_number: i32,
    pub question_text: String,
    pub question_free_text_instruction: Option<String>,
    pub select_labels: Option<Vec<String>>,
    pub multi_select_labels: Option<Vec<String>>,
}

pub async fn insert(
    conn: &mut PgConnection,
    question: &CourseModuleEndingQuestion,
) -> ModelResult<CourseModuleEndingQuestion> {
    let res = sqlx::query_as!(
        CourseModuleEndingQuestion,
        r#"
INSERT INTO course_module_ending_questions (
    question_text,
    question_serial_number,
    select_labels,
    multi_select_labels,
    question_free_text_instruction
  )
VALUES ($1, $2, $3, $4, $5)
RETURNING *
        "#,
        question.question_text,
        question.question_serial_number,
        question.select_labels.as_deref(),
        question.multi_select_labels.as_deref(),
        question.question_free_text_instruction
    )
    .fetch_one(&mut *conn)
    .await?;

    Ok(res)
}

pub async fn get_by_id(
    conn: &mut PgConnection,
    course_id: &Uuid,
) -> ModelResult<CourseModuleEndingQuestion> {
    let res = sqlx::query_as!(
        CourseModuleEndingQuestion,
        r#"
SELECT *
FROM course_module_ending_questions
WHERE id = $1
    AND deleted_at IS NULL
        "#,
        course_id,
    )
    .fetch_one(conn)
    .await?;
    Ok(res)
}

pub async fn get_by_course_id(
    conn: &mut PgConnection,
    course_id: &Uuid,
) -> ModelResult<Vec<CourseModuleEndingQuestion>> {
    let res: Vec<CourseModuleEndingQuestion> = sqlx::query_as!(
        CourseModuleEndingQuestion,
        r#"
SELECT *
FROM course_module_ending_questions
WHERE course_id = $1 OR course_id IS NULL
    AND deleted_at IS NULL
        "#,
        course_id,
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}
