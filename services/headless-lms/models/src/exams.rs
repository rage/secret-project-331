use chrono::Duration;
use std::collections::HashMap;
use utoipa::ToSchema;

use crate::{
    courses::Course,
    lti::{
        lti_score_changes::{self, ScoreChangeKind},
        scored_content::ScoredContent,
    },
    prelude::*,
};
use headless_lms_utils::document_schema_processor::GutenbergBlock;
#[derive(Debug, Serialize, ToSchema)]

pub struct Exam {
    pub id: Uuid,
    pub name: String,
    pub instructions: serde_json::Value,
    // TODO: page_id is not in the exams table, prevents from using select * with query_as!
    pub page_id: Uuid,
    pub courses: Vec<Course>,
    pub starts_at: Option<DateTime<Utc>>,
    pub ends_at: Option<DateTime<Utc>>,
    pub time_minutes: i32,
    pub minimum_points_treshold: i32,
    pub language: String,
    pub grade_manually: bool,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct ExamIdentity {
    pub id: Uuid,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
    pub organization_id: Uuid,
    pub name: String,
    pub instructions: serde_json::Value,
    pub page_id: Uuid,
    pub starts_at: Option<DateTime<Utc>>,
    pub ends_at: Option<DateTime<Utc>>,
    pub time_minutes: i32,
    pub minimum_points_treshold: i32,
    pub language: String,
    pub grade_manually: bool,
}

/// The points that complete a linked course automatically. A threshold of 0 is how teachers leave
/// "Related courses can be completed automatically" off, so it and manual grading both mean `None`.
fn automatic_pass_mark(grade_manually: bool, minimum_points_treshold: i32) -> Option<i32> {
    (!grade_manually && minimum_points_treshold > 0).then_some(minimum_points_treshold)
}

impl Exam {
    /// The points that complete the linked courses automatically; `None` when the teacher adds
    /// the completions.
    pub fn pass_mark(&self) -> Option<i32> {
        automatic_pass_mark(self.grade_manually, self.minimum_points_treshold)
    }

    /// Whether or not the exam has already started at the specified timestamp. If no start date for
    /// exam is defined, returns the provided default instead.
    pub fn started_at_or(&self, timestamp: DateTime<Utc>, default: bool) -> bool {
        match self.starts_at {
            Some(starts_at) => starts_at <= timestamp,
            None => default,
        }
    }

    /// Whether or not the exam has already ended at the specified timestamp. If no end date for exam
    /// is defined, returns the provided default instead.
    pub fn ended_at_or(&self, timestamp: DateTime<Utc>, default: bool) -> bool {
        match self.ends_at {
            Some(ends_at) => ends_at < timestamp,
            None => default,
        }
    }
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]

pub struct OrgExam {
    pub id: Uuid,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
    pub name: String,
    pub instructions: serde_json::Value,
    pub starts_at: Option<DateTime<Utc>>,
    pub ends_at: Option<DateTime<Utc>>,
    pub language: Option<String>,
    pub time_minutes: i32,
    pub organization_id: Uuid,
    pub minimum_points_treshold: i32,
    pub grade_manually: bool,
}

impl OrgExam {
    /// See [`Exam::pass_mark`].
    pub fn pass_mark(&self) -> Option<i32> {
        automatic_pass_mark(self.grade_manually, self.minimum_points_treshold)
    }
}

/// Returns exam identity metadata for a non-deleted exam id.
pub async fn get_identity_by_id(conn: &mut PgConnection, id: Uuid) -> ModelResult<ExamIdentity> {
    let exam = sqlx::query_as!(
        ExamIdentity,
        r#"
SELECT exams.id,
  exams.created_at,
  exams.updated_at,
  exams.deleted_at,
  exams.organization_id,
  exams.name,
  exams.instructions,
  pages.id AS page_id,
  exams.starts_at,
  exams.ends_at,
  exams.time_minutes,
  exams.minimum_points_treshold,
  COALESCE(exams.language, 'en-US') AS "language!",
  exams.grade_manually
FROM exams
  JOIN pages ON pages.exam_id = exams.id
WHERE exams.id = $1
  AND exams.deleted_at IS NULL
  AND pages.deleted_at IS NULL
        "#,
        id
    )
    .fetch_one(conn)
    .await?;
    Ok(exam)
}

/// Returns exam details for a non-deleted exam id.
pub async fn get(conn: &mut PgConnection, id: Uuid) -> ModelResult<Exam> {
    let exam = sqlx::query!(
        "
SELECT exams.id,
  exams.name,
  exams.instructions,
  pages.id AS page_id,
  exams.starts_at,
  exams.ends_at,
  exams.time_minutes,
  exams.minimum_points_treshold,
  exams.language,
  exams.grade_manually
FROM exams
  JOIN pages ON pages.exam_id = exams.id
WHERE exams.id = $1
",
        id
    )
    .fetch_one(&mut *conn)
    .await?;

    let courses = sqlx::query_as!(
        Course,
        r#"
SELECT id,
  slug,
  courses.created_at,
  courses.updated_at,
  courses.deleted_at,
  name,
  description,
  organization_id,
  language_code,
  copied_from,
  content_search_language::text,
  course_language_group_id,
  is_draft,
  is_test_mode,
  base_module_completion_requires_n_submodule_completions,
  can_add_chatbot,
  is_unlisted,
  is_joinable_by_code_only,
  join_code,
  ask_marketing_consent,
  flagged_answers_threshold,
  flagged_answers_skip_manual_review_and_allow_retry,
  closed_at,
  closed_additional_message,
  closed_course_successor_id,
  chapter_locking_enabled,
  cheater_detection_enabled,
  ai_policy,
  course_material_ai_instructions,
  chapter_unlock_rule,
  exercise_numbering
FROM courses
  JOIN course_exams ON courses.id = course_exams.course_id
WHERE course_exams.exam_id = $1
  AND courses.deleted_at IS NULL
  AND course_exams.deleted_at IS NULL
"#,
        id
    )
    .fetch_all(&mut *conn)
    .await?;

    Ok(Exam {
        id: exam.id,
        name: exam.name,
        instructions: exam.instructions,
        page_id: exam.page_id,
        starts_at: exam.starts_at,
        ends_at: exam.ends_at,
        time_minutes: exam.time_minutes,
        courses,
        minimum_points_treshold: exam.minimum_points_treshold,
        language: exam.language.unwrap_or("en-US".to_string()),
        grade_manually: exam.grade_manually,
    })
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]

pub struct CourseExam {
    pub id: Uuid,
    pub course_id: Uuid,
    pub course_name: String,
    pub name: String,
}

/// The exam fields needed to describe an exam without the courses/page join [`get`] does.
pub struct ExamSummary {
    pub id: Uuid,
    pub name: String,
    pub starts_at: Option<DateTime<Utc>>,
    pub ends_at: Option<DateTime<Utc>>,
    pub time_minutes: i32,
    pub minimum_points_treshold: i32,
    pub grade_manually: bool,
}

impl ExamSummary {
    /// See [`Exam::pass_mark`].
    pub fn pass_mark(&self) -> Option<i32> {
        automatic_pass_mark(self.grade_manually, self.minimum_points_treshold)
    }
}

pub async fn get_summaries_by_ids(
    conn: &mut PgConnection,
    ids: &[Uuid],
) -> ModelResult<Vec<ExamSummary>> {
    let exams = sqlx::query_as!(
        ExamSummary,
        "
SELECT id,
  name,
  starts_at,
  ends_at,
  time_minutes,
  minimum_points_treshold,
  grade_manually
FROM exams
WHERE id = ANY($1)
  AND deleted_at IS NULL
        ",
        ids,
    )
    .fetch_all(conn)
    .await?;
    Ok(exams)
}

/// The exams linked to the course, earliest start first and those without a start before them.
pub async fn get_summaries_by_course_id(
    conn: &mut PgConnection,
    course_id: Uuid,
) -> ModelResult<Vec<ExamSummary>> {
    let exams = sqlx::query_as!(
        ExamSummary,
        "
SELECT e.id,
  e.name,
  e.starts_at,
  e.ends_at,
  e.time_minutes,
  e.minimum_points_treshold,
  e.grade_manually
FROM exams e
  JOIN course_exams ce ON ce.exam_id = e.id
WHERE ce.course_id = $1
  AND ce.deleted_at IS NULL
  AND e.deleted_at IS NULL
ORDER BY e.starts_at NULLS FIRST,
  e.name
        ",
        course_id,
    )
    .fetch_all(conn)
    .await?;
    Ok(exams)
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]

pub struct NewExam {
    pub name: String,
    pub starts_at: Option<DateTime<Utc>>,
    pub ends_at: Option<DateTime<Utc>>,
    pub time_minutes: i32,
    pub organization_id: Uuid,
    pub minimum_points_treshold: i32,
    pub grade_manually: bool,
}

#[derive(Debug, Serialize, ToSchema)]

pub struct ExamInstructions {
    pub id: Uuid,
    pub instructions: serde_json::Value,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]

pub struct ExamInstructionsUpdate {
    pub instructions: serde_json::Value,
}

pub async fn insert(
    conn: &mut PgConnection,
    pkey_policy: PKeyPolicy<Uuid>,
    exam: &NewExam,
) -> ModelResult<Uuid> {
    let res = sqlx::query!(
        "
INSERT INTO exams (
    id,
    name,
    instructions,
    starts_at,
    ends_at,
    time_minutes,
    organization_id,
    minimum_points_treshold,
    grade_manually
  )
VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
RETURNING *
        ",
        pkey_policy.into_uuid(),
        exam.name,
        serde_json::Value::Array(vec![]),
        exam.starts_at,
        exam.ends_at,
        exam.time_minutes,
        exam.organization_id,
        exam.minimum_points_treshold,
        exam.grade_manually,
    )
    .fetch_one(conn)
    .await?;

    Ok(res.id)
}

pub async fn edit(conn: &mut PgConnection, id: Uuid, new_exam: NewExam) -> ModelResult<()> {
    sqlx::query!(
        "
UPDATE exams
SET name = COALESCE($2, name),
  starts_at = $3,
  ends_at = $4,
  time_minutes = $5,
  minimum_points_treshold = $6,
  grade_manually = $7
WHERE id = $1
",
        id,
        new_exam.name,
        new_exam.starts_at,
        new_exam.ends_at,
        new_exam.time_minutes,
        new_exam.minimum_points_treshold,
        new_exam.grade_manually,
    )
    .execute(&mut *conn)
    .await?;
    // The time when held scores may leave can be another one now.
    lti_score_changes::content_changed(
        conn,
        ScoredContent::Exam(id),
        None,
        ScoreChangeKind::Changed,
    )
    .await
}

pub async fn get_exams_for_organization(
    conn: &mut PgConnection,
    organization: Uuid,
) -> ModelResult<Vec<OrgExam>> {
    let res = sqlx::query_as!(
        OrgExam,
        "
SELECT *
FROM exams
WHERE exams.organization_id = $1
  AND exams.deleted_at IS NULL
",
        organization
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

pub async fn get_organization_exam_with_exam_id(
    conn: &mut PgConnection,
    exam_id: Uuid,
) -> ModelResult<OrgExam> {
    let res = sqlx::query_as!(
        OrgExam,
        "
SELECT *
FROM exams
WHERE exams.id = $1
  AND exams.deleted_at IS NULL
",
        exam_id
    )
    .fetch_one(conn)
    .await?;
    Ok(res)
}

pub async fn get_course_exams_for_organization(
    conn: &mut PgConnection,
    organization: Uuid,
) -> ModelResult<Vec<CourseExam>> {
    let res = sqlx::query_as!(
        CourseExam,
        "
SELECT exams.id,
  courses.id as course_id,
  courses.name as course_name,
  exams.name
FROM exams
  JOIN course_exams ON course_exams.exam_id = exams.id
  JOIN courses ON courses.id = course_exams.course_id
WHERE exams.organization_id = $1
  AND exams.deleted_at IS NULL
  AND course_exams.deleted_at IS NULL
  AND courses.deleted_at IS NULL
",
        organization
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

pub async fn get_exams_for_course(
    conn: &mut PgConnection,
    course: Uuid,
) -> ModelResult<Vec<CourseExam>> {
    let res = sqlx::query_as!(
        CourseExam,
        "
SELECT exams.id,
  courses.id as course_id,
  courses.name as course_name,
  exams.name
FROM exams
  JOIN course_exams ON course_id = $1
  JOIN courses ON courses.id = $1
  AND exams.deleted_at IS NULL
  AND courses.deleted_at IS NULL
",
        course
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

pub async fn enroll(
    conn: &mut PgConnection,
    exam_id: Uuid,
    user_id: Uuid,
    is_teacher_testing: bool,
) -> ModelResult<()> {
    sqlx::query!(
        "
INSERT INTO exam_enrollments (exam_id, user_id, is_teacher_testing)
VALUES ($1, $2, $3)
",
        exam_id,
        user_id,
        is_teacher_testing
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// Checks whether a submission can be made for the given exam.
pub async fn verify_exam_submission_can_be_made(
    conn: &mut PgConnection,
    exam_id: Uuid,
    user_id: Uuid,
) -> ModelResult<bool> {
    let exam = get(conn, exam_id).await?;
    let enrollment = get_enrollment(conn, exam_id, user_id)
        .await?
        .ok_or_else(|| {
            model_err!(
                PreconditionFailed,
                "User has no enrollment for the exam".to_string()
            )
        })?;
    let student_has_time = Utc::now() <= enrollment.time_runs_out_at(exam.time_minutes);
    let exam_is_ongoing = exam.ends_at.map(|ea| Utc::now() < ea).unwrap_or_default();
    // A student who ended their exam early has handed it in. Teacher testing resets progress
    // without clearing `ended_at`, so it is exempt.
    let not_handed_in = enrollment.ended_at.is_none() || enrollment.is_teacher_testing;
    Ok(student_has_time && exam_is_ongoing && not_handed_in)
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]

pub struct ExamEnrollment {
    pub user_id: Uuid,
    pub exam_id: Uuid,
    pub started_at: DateTime<Utc>,
    pub ended_at: Option<DateTime<Utc>>,
    pub is_teacher_testing: bool,
    pub show_exercise_answers: Option<bool>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
}

/// How long after the end of an exam its results become final. Covers an answer that was being saved
/// at the end, and clocks that differ between servers.
pub const FINAL_AFTER_END: chrono::Duration = chrono::Duration::minutes(5);

impl ExamEnrollment {
    /// When the user's own time runs out, even if the exam closes before that. `time_minutes` is the
    /// exam's.
    pub fn time_runs_out_at(&self, time_minutes: i32) -> DateTime<Utc> {
        self.started_at + Duration::minutes(time_minutes.into())
    }

    /// Whether the user's answers are final at `now`: they ended the exam, or [`FINAL_AFTER_END`] has
    /// passed since their own time ran out or the exam closed. `ended_at` alone is not enough, because a
    /// nightly job fills it in for those who did not end the exam themselves.
    pub fn has_final_answers(&self, exam: &OrgExam, now: DateTime<Utc>) -> bool {
        let final_since = now - FINAL_AFTER_END;
        self.ended_at.is_some()
            || final_since > self.time_runs_out_at(exam.time_minutes)
            || exam.ends_at.is_some_and(|ends_at| ends_at < final_since)
    }
}

pub async fn get_enrollment(
    conn: &mut PgConnection,
    exam_id: Uuid,
    user_id: Uuid,
) -> ModelResult<Option<ExamEnrollment>> {
    let res = sqlx::query_as!(
        ExamEnrollment,
        "
SELECT *
FROM exam_enrollments
WHERE exam_id = $1
  AND user_id = $2
  AND deleted_at IS NULL
",
        exam_id,
        user_id
    )
    .fetch_optional(conn)
    .await?;
    Ok(res)
}

/// Everyone who has started the exam, testing teachers included.
pub async fn get_enrolled_user_ids(
    conn: &mut PgConnection,
    exam_id: Uuid,
) -> ModelResult<Vec<Uuid>> {
    let res = sqlx::query_scalar!(
        "
SELECT user_id
FROM exam_enrollments
WHERE exam_id = $1
  AND deleted_at IS NULL
        ",
        exam_id
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

pub async fn get_exam_enrollments_for_users(
    conn: &mut PgConnection,
    exam_id: Uuid,
    user_ids: &[Uuid],
) -> ModelResult<HashMap<Uuid, ExamEnrollment>> {
    let enrollments = sqlx::query_as!(
        ExamEnrollment,
        "
SELECT *
FROM exam_enrollments
WHERE user_id IN (
    SELECT UNNEST($1::uuid [])
  )
  AND exam_id = $2
  AND deleted_at IS NULL
",
        user_ids,
        exam_id,
    )
    .fetch_all(conn)
    .await?;

    let mut res: HashMap<Uuid, ExamEnrollment> = HashMap::new();
    for item in enrollments.into_iter() {
        res.insert(item.user_id, item);
    }
    Ok(res)
}

/// The exams the user has started and not handed in, whether or not their time is still running.
/// Pair with [`verify_exam_submission_can_be_made`] to find the ones they can still answer.
pub async fn get_unfinished_enrollment_exam_ids_for_user(
    conn: &mut PgConnection,
    user_id: Uuid,
) -> ModelResult<Vec<Uuid>> {
    let ids = sqlx::query_scalar!(
        "
SELECT exam_id
FROM exam_enrollments
WHERE user_id = $1
  AND (ended_at IS NULL OR is_teacher_testing)
  AND deleted_at IS NULL
",
        user_id
    )
    .fetch_all(conn)
    .await?;
    Ok(ids)
}

pub async fn get_ongoing_exam_enrollments(
    conn: &mut PgConnection,
) -> ModelResult<Vec<ExamEnrollment>> {
    let enrollments = sqlx::query_as!(
        ExamEnrollment,
        "
SELECT *
FROM exam_enrollments
WHERE
    ended_at IS NULL
  AND deleted_at IS NULL
"
    )
    .fetch_all(conn)
    .await?;
    Ok(enrollments)
}

pub async fn get_exams(conn: &mut PgConnection) -> ModelResult<HashMap<Uuid, OrgExam>> {
    let exams = sqlx::query_as!(
        OrgExam,
        "
SELECT *
FROM exams
WHERE deleted_at IS NULL
"
    )
    .fetch_all(conn)
    .await?;

    let mut res: HashMap<Uuid, OrgExam> = HashMap::new();
    for item in exams.into_iter() {
        res.insert(item.id, item);
    }
    Ok(res)
}

pub async fn update_exam_start_time(
    conn: &mut PgConnection,
    exam_id: Uuid,
    user_id: Uuid,
    started_at: DateTime<Utc>,
) -> ModelResult<()> {
    sqlx::query!(
        "
UPDATE exam_enrollments
SET started_at = $3
WHERE exam_id = $1
  AND user_id = $2
  AND deleted_at IS NULL
",
        exam_id,
        user_id,
        started_at
    )
    .execute(conn)
    .await?;
    Ok(())
}

pub async fn update_exam_ended_at(
    conn: &mut PgConnection,
    exam_id: Uuid,
    user_id: Uuid,
    ended_at: DateTime<Utc>,
) -> ModelResult<()> {
    sqlx::query!(
        "
UPDATE exam_enrollments
SET ended_at = $3
WHERE exam_id = $1
  AND user_id = $2
  AND deleted_at IS NULL
",
        exam_id,
        user_id,
        ended_at
    )
    .execute(conn)
    .await?;
    Ok(())
}

pub async fn update_exam_ended_at_for_users_with_exam_id(
    conn: &mut PgConnection,
    exam_id: Uuid,
    user_ids: &[Uuid],
    ended_at: DateTime<Utc>,
) -> ModelResult<()> {
    sqlx::query!(
        "
UPDATE exam_enrollments
SET ended_at = $3
WHERE user_id IN (
    SELECT UNNEST($1::uuid [])
  )
  AND exam_id = $2
  AND deleted_at IS NULL
",
        user_ids,
        exam_id,
        ended_at
    )
    .execute(conn)
    .await?;
    Ok(())
}

pub async fn reset_progress_by_exam_id_and_user_id(
    conn: &mut PgConnection,
    exam_id: Uuid,
    user_id: Uuid,
) -> ModelResult<()> {
    let mut tx = conn.begin().await?;

    // The states first, as in a submit: one in progress finishes before its rows are deleted.
    sqlx::query!(
        "
SELECT id
FROM user_exercise_states
WHERE exam_id = $1
  AND user_id = $2
  AND deleted_at IS NULL
ORDER BY id
FOR UPDATE
        ",
        exam_id,
        user_id
    )
    .fetch_all(&mut *tx)
    .await?;

    sqlx::query!(
        r#"
UPDATE peer_review_queue_entries
SET deleted_at = NOW()
WHERE user_id = $2
  AND exercise_id IN (
    SELECT id
    FROM exercises
    WHERE exam_id = $1
      AND deleted_at IS NULL
  )
  AND deleted_at IS NULL
        "#,
        exam_id,
        user_id
    )
    .execute(&mut *tx)
    .await?;

    sqlx::query!(
        r#"
UPDATE exercise_task_gradings
SET deleted_at = NOW()
WHERE exercise_task_submission_id IN (
    SELECT ets.id
    FROM exercise_task_submissions ets
      JOIN exercise_slide_submissions ess
        ON ess.id = ets.exercise_slide_submission_id
    WHERE ess.exam_id = $1
      AND ess.user_id = $2
      AND ess.deleted_at IS NULL
      AND ets.deleted_at IS NULL
  )
  AND deleted_at IS NULL
        "#,
        exam_id,
        user_id
    )
    .execute(&mut *tx)
    .await?;

    sqlx::query!(
        r#"
UPDATE exercise_task_submissions
SET deleted_at = NOW()
WHERE exercise_slide_submission_id IN (
    SELECT id
    FROM exercise_slide_submissions
    WHERE exam_id = $1
      AND user_id = $2
      AND deleted_at IS NULL
  )
  AND deleted_at IS NULL
        "#,
        exam_id,
        user_id
    )
    .execute(&mut *tx)
    .await?;

    sqlx::query!(
        r#"
UPDATE teacher_grading_decisions
SET deleted_at = NOW()
WHERE user_exercise_state_id IN (
    SELECT id
    FROM user_exercise_states
    WHERE exam_id = $1
      AND user_id = $2
      AND deleted_at IS NULL
  )
  AND deleted_at IS NULL
        "#,
        exam_id,
        user_id
    )
    .execute(&mut *tx)
    .await?;

    sqlx::query!(
        r#"
UPDATE user_exercise_task_states
SET deleted_at = NOW()
WHERE user_exercise_slide_state_id IN (
    SELECT uess.id
    FROM user_exercise_slide_states uess
      JOIN user_exercise_states ues ON ues.id = uess.user_exercise_state_id
    WHERE ues.exam_id = $1
      AND ues.user_id = $2
      AND ues.deleted_at IS NULL
      AND uess.deleted_at IS NULL
  )
  AND deleted_at IS NULL
        "#,
        exam_id,
        user_id
    )
    .execute(&mut *tx)
    .await?;

    sqlx::query!(
        r#"
UPDATE exercise_slide_submissions
SET deleted_at = NOW()
WHERE exam_id = $1
  AND user_id = $2
  AND deleted_at IS NULL
        "#,
        exam_id,
        user_id
    )
    .execute(&mut *tx)
    .await?;

    sqlx::query!(
        r#"
UPDATE user_exercise_slide_states
SET deleted_at = NOW()
WHERE user_exercise_state_id IN (
    SELECT id
    FROM user_exercise_states
    WHERE exam_id = $1
      AND user_id = $2
      AND deleted_at IS NULL
  )
  AND deleted_at IS NULL
        "#,
        exam_id,
        user_id
    )
    .execute(&mut *tx)
    .await?;

    sqlx::query!(
        r#"
UPDATE user_exercise_states
SET deleted_at = NOW()
WHERE exam_id = $1
  AND user_id = $2
  AND deleted_at IS NULL
        "#,
        exam_id,
        user_id
    )
    .execute(&mut *tx)
    .await?;

    lti_score_changes::exam_result_changed(&mut tx, exam_id, user_id, ScoreChangeKind::Reset)
        .await?;

    tx.commit().await?;
    Ok(())
}

pub async fn update_show_exercise_answers(
    conn: &mut PgConnection,
    exam_id: Uuid,
    user_id: Uuid,
    show_exercise_answers: bool,
) -> ModelResult<()> {
    sqlx::query!(
        "
UPDATE exam_enrollments
SET show_exercise_answers = $3
WHERE exam_id = $1
  AND user_id = $2
  AND deleted_at IS NULL
",
        exam_id,
        user_id,
        show_exercise_answers
    )
    .execute(conn)
    .await?;
    Ok(())
}

pub async fn get_organization_id(conn: &mut PgConnection, exam_id: Uuid) -> ModelResult<Uuid> {
    let organization_id = sqlx::query!(
        "
SELECT *
FROM exams
WHERE id = $1
",
        exam_id
    )
    .fetch_one(conn)
    .await?
    .organization_id;
    Ok(organization_id)
}

pub async fn get_exam_instructions_data(
    conn: &mut PgConnection,
    exam_id: Uuid,
) -> ModelResult<ExamInstructions> {
    let exam_instructions_data = sqlx::query_as!(
        ExamInstructions,
        "
SELECT id, instructions
FROM exams
WHERE id = $1;
",
        exam_id
    )
    .fetch_one(conn)
    .await?;
    Ok(exam_instructions_data)
}

pub async fn update_exam_instructions(
    conn: &mut PgConnection,
    exam_id: Uuid,
    instructions_update: ExamInstructionsUpdate,
) -> ModelResult<ExamInstructions> {
    let parsed_content: Vec<GutenbergBlock> =
        serde_json::from_value(instructions_update.instructions)?;
    let updated_data = sqlx::query_as!(
        ExamInstructions,
        "
    UPDATE exams
    SET instructions = $1
    WHERE id = $2
    RETURNING id,
        instructions
    ",
        serde_json::to_value(parsed_content)?,
        exam_id
    )
    .fetch_one(conn)
    .await?;

    Ok(updated_data)
}

/// As [`edit`], but changes the exam as `edit` does. Its organization stays.
///
/// Only for test setup: it does not note that held scores may leave at another time now.
pub async fn edit_for_testing(
    conn: &mut PgConnection,
    id: Uuid,
    edit: impl FnOnce(&mut NewExam),
) -> ModelResult<()> {
    let mut exam = sqlx::query_as!(
        NewExam,
        "
SELECT name,
  starts_at,
  ends_at,
  time_minutes,
  organization_id,
  minimum_points_treshold,
  grade_manually
FROM exams
WHERE id = $1
  AND deleted_at IS NULL
        ",
        id
    )
    .fetch_one(&mut *conn)
    .await?;
    edit(&mut exam);
    sqlx::query!(
        "
UPDATE exams
SET name = $2,
  starts_at = $3,
  ends_at = $4,
  time_minutes = $5,
  minimum_points_treshold = $6,
  grade_manually = $7
WHERE id = $1
        ",
        id,
        exam.name,
        exam.starts_at,
        exam.ends_at,
        exam.time_minutes,
        exam.minimum_points_treshold,
        exam.grade_manually
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// Soft-deletes the exam alone.
///
/// Only for test setup: its page, exercises and enrollments stay.
pub async fn delete_for_testing(conn: &mut PgConnection, id: Uuid) -> ModelResult<()> {
    sqlx::query!(
        "
UPDATE exams
SET deleted_at = now()
WHERE id = $1
  AND deleted_at IS NULL
        ",
        id
    )
    .execute(conn)
    .await?;
    Ok(())
}
