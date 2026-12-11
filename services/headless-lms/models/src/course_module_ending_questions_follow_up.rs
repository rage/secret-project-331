use crate::prelude::*;
use utoipa::ToSchema;

#[derive(Clone, PartialEq, Deserialize, Serialize, ToSchema)]
pub struct CourseModuleEndingQuestionsFollowUp {
    pub id: Uuid,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
    pub user_id: Uuid,
    pub course_module_id: Uuid,
    pub question: String,
    pub student_answer: Option<String>,
}

pub struct NewCourseModuleEndingQuestionsFollowUp {
    pub question: String,
    pub student_answer: Option<String>,
}

pub async fn insert(
    conn: &mut PgConnection,
    user_id: &Uuid,
    course_module_id: &Uuid,
    input: Vec<NewCourseModuleEndingQuestionsFollowUp>,
) -> ModelResult<Vec<CourseModuleEndingQuestionsFollowUp>> {
    let (questions, answers): (Vec<String>, Vec<Option<String>>) = input
        .into_iter()
        .map(|x| (x.question, x.student_answer))
        .unzip();

    // it shouldn't happen that there's one null student answer. if any is null, all are
    let a: Vec<String> = answers
        .into_iter()
        .collect::<Option<Vec<String>>>()
        .unwrap_or_default();

    let res = sqlx::query_as!(
        CourseModuleEndingQuestionsFollowUp,
        r#"
INSERT INTO course_module_ending_questions_follow_up (
    user_id,
    course_module_id,
    question,
    student_answer
  )
SELECT $1,
  $2,
  question,
  answer
FROM UNNEST($3::text []) AS question,
  UNNEST($4::text []) AS answer
RETURNING *
        "#,
        user_id,
        course_module_id,
        &questions,
        &a
    )
    .fetch_all(&mut *conn)
    .await?;
    Ok(res)
}

pub async fn update_answers(
    conn: &mut PgConnection,
    user_id: &Uuid,
    input: Vec<(Uuid, String)>,
) -> ModelResult<Vec<CourseModuleEndingQuestionsFollowUp>> {
    let (question_ids, answers): (Vec<Uuid>, Vec<String>) = input.into_iter().unzip();

    let res = sqlx::query_as!(
        CourseModuleEndingQuestionsFollowUp,
        r#"
UPDATE course_module_ending_questions_follow_up AS t
SET student_answer = data.student_answer
FROM UNNEST($2::UUID [], $3::text []) AS data(id, student_answer)
WHERE t.id = data.id
  AND t.user_id = $1
RETURNING t.*
        "#,
        user_id,
        &question_ids,
        &answers
    )
    .fetch_all(&mut *conn)
    .await?;
    Ok(res)
}

pub async fn insert_questions(
    conn: &mut PgConnection,
    user_id: &Uuid,
    course_module_id: &Uuid,
    input: Vec<String>,
) -> ModelResult<Vec<CourseModuleEndingQuestionsFollowUp>> {
    let res = sqlx::query_as!(
        CourseModuleEndingQuestionsFollowUp,
        r#"
INSERT INTO course_module_ending_questions_follow_up (user_id, course_module_id, question)
SELECT $1,
  $2,
  q
FROM UNNEST($3::text []) AS q
RETURNING *
        "#,
        user_id,
        course_module_id,
        &input,
    )
    .fetch_all(&mut *conn)
    .await?;
    Ok(res)
}

pub async fn get(
    conn: &mut PgConnection,
    user_id: &Uuid,
    course_module_id: &Uuid,
) -> ModelResult<Vec<CourseModuleEndingQuestionsFollowUp>> {
    let res = sqlx::query_as!(
        CourseModuleEndingQuestionsFollowUp,
        r#"
SELECT *
FROM course_module_ending_questions_follow_up
WHERE user_id = $1
  AND course_module_id = $2
        "#,
        user_id,
        course_module_id,
    )
    .fetch_all(&mut *conn)
    .await?;
    Ok(res)
}
