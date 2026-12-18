use std::collections::HashMap;
use utoipa::ToSchema;

use crate::prelude::*;
#[derive(Clone, PartialEq, Deserialize, Serialize, ToSchema)]
pub struct CourseModuleEndingQuestionsAnswer {
    pub id: Uuid,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
    pub question_id: Uuid,
    pub course_module_id: Uuid,
    pub user_id: Uuid,
    pub answer_text_value: Option<String>,
    pub answer_select_value: Option<String>,
    pub answer_multi_select_value: Option<Vec<String>>,
}

#[derive(Clone, PartialEq, Deserialize, Serialize, ToSchema)]
pub struct CourseModuleEndingQuestionWithAnswer {
    pub question_id: Uuid,
    pub answer_id: Uuid,
    pub answer_created_at: DateTime<Utc>,
    pub answer_updated_at: DateTime<Utc>,
    pub answer_deleted_at: Option<DateTime<Utc>>,
    pub user_id: Uuid,
    pub course_module_id: Uuid,
    pub question_serial_number: i32,
    pub question_text: String,
    pub question_free_text_instruction: Option<String>,
    pub select_labels: Option<Vec<String>>,
    pub multi_select_labels: Option<Vec<String>>,
    pub answer_text_value: Option<String>,
    pub answer_select_value: Option<String>,
    pub answer_multi_select_value: Option<Vec<String>>,
}

#[derive(Clone, PartialEq, Deserialize, Debug, Serialize, ToSchema)]
pub struct NewCourseModuleEndingQuestionsAnswer {
    pub question_id: Uuid,
    pub answer_text_value: Option<String>,
    pub answer_select_value: Option<String>,
    pub answer_multi_select_value: Option<Vec<String>>,
}

pub async fn insert(
    conn: &mut PgConnection,
    user_id: &Uuid,
    course_id: &Uuid,
    course_module_id: &Uuid,
    input: &NewCourseModuleEndingQuestionsAnswer,
) -> ModelResult<CourseModuleEndingQuestionsAnswer> {
    let question =
        crate::course_module_ending_questions::get_by_id(conn, &input.question_id).await?;

    // check that:
    // if the question has select labels, the answer has a select value, and vice versa.
    let valid = (input.answer_select_value.is_some() != question.select_labels.is_none())
    // the same for multible select values
        && (input.answer_multi_select_value.is_some() != question.multi_select_labels.is_none())
        // if the question has no select or multi select labels, then the answer
        // text value has to be some
        && (!(question.select_labels.is_none()
            && question.multi_select_labels.is_none())
            || input.answer_text_value.is_some());

    if !valid {
        return Err(model_err!(
            InvalidRequest,
            "The fields for the end question don't match the answer fields in the request."
        ));
    }

    let res = sqlx::query_as!(
        CourseModuleEndingQuestionsAnswer,
        r#"
INSERT INTO course_module_ending_questions_answers (
    question_id,
    user_id,
    course_module_id,
    answer_text_value,
    answer_select_value,
    answer_multi_select_value
  )
VALUES ($1, $2, $3, $4, $5, $6)
RETURNING *
        "#,
        input.question_id,
        user_id,
        course_module_id,
        input.answer_text_value,
        input.answer_select_value,
        input.answer_multi_select_value.as_deref()
    )
    .fetch_one(&mut *conn)
    .await?;

    let answered_all = user_has_answered_all_questions_for_module_id(
        &mut *conn,
        course_module_id,
        course_id,
        user_id,
    )
    .await?;

    if answered_all {
        // save the status
        let course_module = super::course_modules::get_by_id(conn, *course_module_id).await?;
        super::library::progressing::update_automatic_completion_status_and_grant_if_eligible(
            conn,
            &course_module,
            *user_id,
        )
        .await?;
    }

    Ok(res)
}

/* pub async fn insert_many(
    conn: &mut PgConnection,
    user_id: &Uuid,
    input: Vec<NewCourseModuleEndingQuestionsAnswer>,
) -> ModelResult<CourseModuleEndingQuestionsAnswer> {
    let question_ids = input.iter().map(|x| x.question_id).collect();
    let answer_text_values = input.iter().map(|x| x.answer_text_value).collect();
    let answer_select_values = input.iter().map(|x| x.answer_select_value).collect();
    let answer_multi_select_values: Vec<&[String]> = input
        .iter()
        .map(|x| x.answer_multi_select_value.unwrap_or(vec![]).as_slice())
        .collect();
    // todo validate!!!!!

    let res = sqlx::query_as!(
        CourseModuleEndingQuestionsAnswer,
        r#"


INSERT INTO course_module_ending_questions_answers (
    user_id,
    question_id,
    answer_text_value,
    answer_select_value,
    answer_multi_select_value
  )
SELECT $1,
  question_id_x,
  answer_text_value_x,
  answer_select_value_x,
  answer_multi_select_value_x
FROM (
    SELECT $2::UUID [] question_id,
      $3::TEXT [] answer_text_value,
      $4::TEXT [] answer_select_value,
      $5::TEXT [] [] answer_multi_select_value
  ) AS input
LEFT JOIN LATERAL UNNEST(input.question_id) question_id_x ON TRUE
LEFT JOIN LATERAL UNNEST(input.answer_text_value) answer_text_value_x ON TRUE
LEFT JOIN LATERAL UNNEST(input.answer_select_value) answer_select_value_x ON TRUE
LEFT JOIN LATERAL unnest_2d_1d(input.answer_multi_select_value) answer_multi_select_value_x ON TRUE

RETURNING *
        "#,
        user_id,
        question_ids,
        answer_text_values,
        answer_select_values,
        answer_multi_select_values.as_slice(),
    )
    .fetch_one(&mut *conn)
    .await?;

    Ok(res)
}
 */

/// Check whether this module requires end questions to be answered,
/// and if yes, if the user has answered
/// Outputs:
///     True if no end questions required
///     True if end questions are required AND answered by user
///     False if end questions are required AND NOT answered by user.
pub async fn user_has_answered_all_questions_for_module_id(
    conn: &mut PgConnection,
    course_module_id: &Uuid,
    course_id: &Uuid,
    user_id: &Uuid,
) -> ModelResult<bool> {
    // the user is allowed to answer the end questions only once and it happens in
    // a transaction, so the n of answers should always be 0 or the n on questions
    let res = sqlx::query!(
        r#"
SELECT (
    COUNT(CASE WHEN required THEN 1 END) = 0
    OR COUNT(questions) = COUNT(user_answers)
  ) AS has_answered
FROM (
    SELECT DISTINCT q.id AS questions,
      a.question_id AS user_answers,
      cm.ending_questions_required AS required
    FROM course_module_ending_questions AS q
      LEFT JOIN course_modules AS cm ON cm.id = $3
      LEFT JOIN course_module_ending_questions_answers AS a ON a.question_id = q.id
      AND a.user_id = $1
      AND a.course_module_id = $3
    WHERE (
        q.course_id = $2
        OR q.course_id IS NULL
      )
      AND q.deleted_at IS NULL
      AND a.deleted_at IS NULL
      AND cm.deleted_at IS NULL
  )
        "#,
        user_id,
        course_id,
        course_module_id
    )
    .fetch_one(&mut *conn)
    .await?;

    Ok(res.has_answered.unwrap_or(false))
}

pub async fn user_has_answered_all_questions_for_course_indexed_by_module_id(
    conn: &mut PgConnection,
    course_id: &Uuid,
    user_id: &Uuid,
) -> ModelResult<HashMap<Uuid, bool>> {
    let res = sqlx::query!(
        r#"
SELECT COUNT(DISTINCT a.question_id) = COUNT(DISTINCT q.id) AS has_answered,
  cm.id AS cm_id
FROM course_modules AS cm
  FULL OUTER JOIN (
    SELECT q.id
    FROM course_module_ending_questions AS q
    WHERE q.course_id = $1
      OR q.course_id IS NULL
  ) AS q ON TRUE
  FULL OUTER JOIN (
    SELECT a.question_id,
      a.course_module_id
    FROM course_module_ending_questions_answers AS a
    WHERE a.user_id = $2
  ) AS a ON a.course_module_id = cm.id
WHERE cm.course_id = $1
GROUP BY cm.id
        "#,
        course_id,
        user_id
    )
    .fetch_all(&mut *conn)
    .await?
    .iter()
    .map(|x| (x.cm_id, x.has_answered.unwrap_or(false)))
    .collect::<HashMap<Uuid, bool>>();
    Ok(res)
}

pub async fn get_all_questions_with_answers_for_user_by_course_id(
    conn: &mut PgConnection,
    course_id: &Uuid,
    user_id: &Uuid,
) -> ModelResult<Vec<CourseModuleEndingQuestionWithAnswer>> {
    let res = sqlx::query_as!(
        CourseModuleEndingQuestionWithAnswer,
        r#"
SELECT q.id AS question_id,
  a.id AS answer_id,
  a.created_at AS answer_created_at,
  a.updated_at AS answer_updated_at,
  a.deleted_at AS answer_deleted_at,
  a.user_id,
  a.course_module_id,
  q.question_serial_number,
  q.question_text,
  q.question_free_text_instruction,
  q.select_labels,
  q.multi_select_labels,
  a.answer_text_value,
  a.answer_select_value,
  a.answer_multi_select_value
FROM course_module_ending_questions_answers AS a
  JOIN course_module_ending_questions AS q ON a.question_id = q.id
  JOIN course_modules AS cm ON cm.id = a.course_module_id
WHERE (
    q.course_id = $1
    OR q.course_id IS NULL
  )
  AND cm.course_id = $1
  AND a.user_id = $2
  AND q.deleted_at IS NULL
  AND a.deleted_at IS NULL
  AND cm.deleted_at IS NULL
        "#,
        course_id,
        user_id
    )
    .fetch_all(&mut *conn)
    .await?;

    Ok(res)
}

pub async fn get_all_questions_with_answers_for_user_by_course_module_id(
    conn: &mut PgConnection,
    course_module_id: &Uuid,
    user_id: &Uuid,
) -> ModelResult<Vec<CourseModuleEndingQuestionWithAnswer>> {
    let res = sqlx::query_as!(
        CourseModuleEndingQuestionWithAnswer,
        r#"
SELECT q.id AS question_id,
  a.id AS answer_id,
  a.created_at AS answer_created_at,
  a.updated_at AS answer_updated_at,
  a.deleted_at AS answer_deleted_at,
  a.user_id,
  a.course_module_id,
  q.question_serial_number,
  q.question_text,
  q.question_free_text_instruction,
  q.select_labels,
  q.multi_select_labels,
  a.answer_text_value,
  a.answer_select_value,
  a.answer_multi_select_value
FROM course_module_ending_questions_answers AS a
  JOIN course_module_ending_questions AS q ON a.question_id = q.id
WHERE a.course_module_id = $1
  AND a.user_id = $2
  AND q.deleted_at IS NULL
  AND a.deleted_at IS NULL
        "#,
        course_module_id,
        user_id
    )
    .fetch_all(&mut *conn)
    .await?;

    Ok(res)
}

pub async fn get_all_questions_with_answers_for_suspected_cheaters_by_course_id(
    conn: &mut PgConnection,
    course_id: &Uuid,
) -> ModelResult<Vec<CourseModuleEndingQuestionWithAnswer>> {
    let res = sqlx::query_as!(
        CourseModuleEndingQuestionWithAnswer,
        r#"
SELECT q.id AS question_id,
  a.id AS answer_id,
  a.created_at AS answer_created_at,
  a.updated_at AS answer_updated_at,
  a.deleted_at AS answer_deleted_at,
  a.user_id,
  a.course_module_id,
  q.question_serial_number,
  q.question_text,
  q.question_free_text_instruction,
  q.select_labels,
  q.multi_select_labels,
  a.answer_text_value,
  a.answer_select_value,
  a.answer_multi_select_value
FROM course_module_ending_questions_answers AS a
  JOIN course_module_ending_questions AS q ON a.question_id = q.id
  JOIN suspected_cheaters AS sc ON sc.user_id = a.user_id
  JOIN course_modules AS cm ON cm.course_id = sc.course_id
WHERE (
    q.course_id = $1
    OR q.course_id IS NULL
  )
  AND sc.course_id = $1
  AND a.course_module_id = cm.id
  AND q.deleted_at IS NULL
  AND a.deleted_at IS NULL
  AND sc.deleted_at IS NULL
  AND cm.deleted_at IS NULL
        "#,
        course_id,
    )
    .fetch_all(&mut *conn)
    .await?;

    Ok(res)
}
