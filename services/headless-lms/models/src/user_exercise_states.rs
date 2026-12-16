use derive_more::Display;
use std::collections::HashMap;

use futures::Stream;
use headless_lms_utils::numbers::{
    f32_to_hundredths, option_f32_to_f32_two_decimals_with_none_as_zero,
};
use itertools::Itertools;
use serde_json::Value;
use utoipa::ToSchema;

use crate::{
    chapters,
    course_module_completions::{self},
    course_module_ending_questions_answers::user_has_answered_all_questions_for_course_indexed_by_module_id,
    course_modules::{self, ChapterRequirements, CompletionMethod, CourseModule},
    courses,
    exercises::{ActivityProgress, Exercise, GradingProgress},
    library::chapter_unlocking::{self, UnlockRequirement},
    library::progressing::user_has_passed_exam_for_the_course_based_on_points,
    prelude::*,
};

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone, Copy, Type, Display, ToSchema)]
#[sqlx(type_name = "reviewing_stage", rename_all = "snake_case")]
/**
Tells what stage of reviewing the user is currently in. Used for for peer review, self review, and manual review. If an exercise does not involve reviewing, the value of this stage will always be `NotStarted`.
*/
pub enum ReviewingStage {
    /**
    In this stage the user submits answers to the exercise. If the exercise allows it, the user can answer the exercise multiple times. If the exercise is not in this stage, the user cannot answer the exercise. Most exercises will never leave this stage because other stages are reseverved for situations when we cannot give the user points just based on the automatic gradings.
    */
    NotStarted,
    /// In this stage the student is instructed to give peer reviews to other students.
    PeerReview,
    /// In this stage the student is instructed to review their own answer.
    SelfReview,
    /// In this stage the student has completed the neccessary peer and self reviews but is waiting for other students to peer review their answer before we can give points for this exercise.
    WaitingForPeerReviews,
    /**
    In this stage the student has completed everything they need to do, but before we can give points for this exercise, we need a manual grading from the teacher.

    Reasons for ending up in this stage may be one of these:

    1. The exercise is configured to require all answers to be reviewed by the teacher.
    2. The answer has received poor reviews from the peers, and the exercise has been configured so that the teacher has to double-check whether it is justified to not give full points to the student.
    */
    WaitingForManualGrading,
    /**
    In this stage the the reviews have been completed and the points have been awarded to the student. However, since the answer had to go though the review process, the student may no longer answer the exercise since because

    1. It is likely that we revealed the model solution to the student during the review process.
    2. In case of peer review, a new answer would have to be reviewed by other students again, and that would be unreasonable extra work for others.

    If the teacher for some reasoon feels bad for the student and wants to give them a new chance, the answers for this exercise should be reset, the reason should be recorded somewhere in the database, and the value of this column should be set to `NotStarted`. Deleting the whole user_exercise_state may also be wise. However, if we end up doing this for a teacher, we should make sure that the teacher realizes that they should not give an unfair advantage to anyone.
    */
    ReviewedAndLocked,
    /// In this stage the exercise has been locked due to chapter locking, but no review has been performed.
    Locked,
    /// In this stage the chapter was locked while the student had not returned an answer to the exercise. There is nothing for anyone to review, and the student can no longer answer the exercise.
    NotAnsweredAndLocked,
}

/// The course's exercise states whose automatic points chapter locking holds for a teacher's
/// review: answered, with no score yet, and not in a teacher's or peers' hands.
pub async fn get_ids_held_for_review_after_locking(
    conn: &mut PgConnection,
    course_id: Uuid,
) -> ModelResult<Vec<Uuid>> {
    let ids = sqlx::query_scalar!(
        r#"
SELECT ues.id
FROM user_exercise_states AS ues
  JOIN exercises AS e ON e.id = ues.exercise_id
WHERE ues.course_id = $1
  AND ues.deleted_at IS NULL
  AND e.deleted_at IS NULL
  AND e.teacher_reviews_answer_after_locking
  AND ues.score_given IS NULL
  AND ues.activity_progress <> 'initialized'
  AND ues.reviewing_stage = 'not_started'
"#,
        course_id
    )
    .fetch_all(conn)
    .await?;
    Ok(ids)
}

/// Lets the user answer the chapter's exercises that were locked unanswered with the chapter, after
/// a teacher unlocked the chapter for them.
pub async fn reopen_unanswered_locked_in_chapter(
    conn: &mut PgConnection,
    user_id: Uuid,
    course_id: Uuid,
    chapter_id: Uuid,
) -> ModelResult<u64> {
    let res = sqlx::query!(
        r#"
UPDATE user_exercise_states
SET reviewing_stage = 'not_started'
WHERE user_id = $1
  AND course_id = $2
  AND deleted_at IS NULL
  AND reviewing_stage = 'not_answered_and_locked'
  AND exercise_id IN (
    SELECT id
    FROM exercises
    WHERE chapter_id = $3
      AND deleted_at IS NULL
  )
"#,
        user_id,
        course_id,
        chapter_id
    )
    .execute(conn)
    .await?;
    Ok(res.rows_affected())
}

impl ReviewingStage {
    /// Whether the user may still submit answers to the exercise. Every stage past `NotStarted`
    /// locks the exercise until a teacher resets it, whatever the chapter's locking status.
    pub fn accepts_submissions(self) -> bool {
        self == Self::NotStarted
    }
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct UserExerciseState {
    pub id: Uuid,
    pub user_id: Uuid,
    pub exercise_id: Uuid,
    pub course_id: Option<Uuid>,
    pub exam_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
    pub score_given: Option<f32>,
    pub grading_progress: GradingProgress,
    pub activity_progress: ActivityProgress,
    pub reviewing_stage: ReviewingStage,
    pub selected_exercise_slide_id: Option<Uuid>,
}

impl UserExerciseState {
    pub fn get_course_id(&self) -> ModelResult<Uuid> {
        self.course_id.ok_or_else(|| {
            ModelError::new(
                ModelErrorType::Generic,
                "Exercise is not part of a course.".to_string(),
                None,
            )
        })
    }

    pub fn get_selected_exercise_slide_id(&self) -> ModelResult<Uuid> {
        self.selected_exercise_slide_id.ok_or_else(|| {
            ModelError::new(
                ModelErrorType::Generic,
                "No exercise slide selected.".to_string(),
                None,
            )
        })
    }
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone)]
pub struct UserExerciseStateUpdate {
    pub id: Uuid,
    pub score_given: Option<f32>,
    pub activity_progress: ActivityProgress,
    pub reviewing_stage: ReviewingStage,
    pub grading_progress: GradingProgress,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, Default, ToSchema)]

pub struct UserCourseProgress {
    pub course_module_id: Uuid,
    pub course_module_name: String,
    pub course_module_order_number: i32,
    pub score_given: f32,
    pub score_required: Option<i32>,
    pub score_maximum: Option<u32>,
    pub total_exercises: Option<u32>,
    pub attempted_exercises: Option<i32>,
    pub attempted_exercises_required: Option<i32>,
    /// The thresholds apply only to `by_requirements` and `by_exam`; for `by_exam` they only qualify
    /// the user to take the exam that completion also needs.
    pub completion_method: CompletionMethod,
    /// Only applies when the completion method requires an exam.
    pub exam_passed: bool,
    pub requires_ending_questionnaire: bool,
    pub ending_questionnaire_answered: bool,
    /// Helper field to indicate if the user meets all the requirements for passing
    /// and is now ready to answer the ending questionnaire, if not answered yet.
    pub ready_to_answer_ending_questionnaire: bool,
    pub completion_attained: bool,
    /// Set when the requirements count in every chapter with exercises instead of over the whole
    /// module, which leaves the thresholds above unset. A chapter's override replaces the points
    /// percentage in that chapter's `score_required`.
    pub per_chapter: Option<ChapterRequirements>,
    pub chapter_requirement_counts: ChapterRequirementCounts,
    /// The module's chapters with exercises, in chapter order, including those the student has not
    /// opened. Without the chapters whose `opens_at` is in the future when only open chapters were
    /// asked for, though the counts above still include them.
    pub chapters: Vec<ChapterProgress>,
}

/// A student's progress in one chapter with exercises, with what the chapter asks of them.
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct ChapterProgress {
    pub chapter_id: Uuid,
    pub chapter_number: i32,
    pub chapter_name: String,
    /// When the chapter opens to students; `None` when it opens with the course.
    pub opens_at: Option<DateTime<Utc>>,
    pub score_given: f32,
    pub score_maximum: i32,
    /// Exercises the student has submitted or completed.
    pub attempted_exercises: i32,
    pub total_exercises: i32,
    /// Points the module's per-chapter completion requirement asks of this chapter; `None` when
    /// the module counts overall or the chapter is exempt.
    pub score_required: Option<f32>,
    /// The share of the chapter's points, 1–100, that `score_required` is; `None` with it.
    pub score_required_percentage: Option<i32>,
    /// Exercises the per-chapter completion requirement asks the student to attempt; `None` when
    /// the module counts overall or the chapter is exempt.
    pub attempted_required: Option<i32>,
    /// The share of the chapter's exercises, 1–100, that `attempted_required` is; `None` with it.
    pub attempted_required_percentage: Option<i32>,
    /// Whether the student meets this chapter's per-chapter completion requirement; true when it
    /// has none.
    pub meets_requirement: bool,
    /// Points needed in this chapter to open the chapters after it, or to lock it; `None` when
    /// nothing is required. Unrelated to the completion requirement.
    pub unlock_points_required: Option<f32>,
    /// The share of the chapter's points, 1–100, that `unlock_points_required` is; `None` with it.
    pub unlock_points_percentage: Option<i32>,
    /// Whether the student has the points `unlock_points_required` asks for; true when it is
    /// `None`.
    pub meets_unlock_requirement: bool,
    /// The chapter whose `unlock_points_required` keeps this chapter closed until met. Set only
    /// when the course opens chapters by points.
    pub opens_after_chapter_id: Option<Uuid>,
    /// Answers in this chapter whose points wait for other students' peer reviews or a
    /// teacher's grading.
    pub pending_review_count: i32,
}

#[derive(Debug, Serialize, Deserialize, FromRow, PartialEq, Clone, ToSchema)]

pub struct UserCourseChapterExerciseProgress {
    pub exercise_id: Uuid,
    pub score_given: f32,
}

#[derive(Debug, Serialize, Deserialize, FromRow, PartialEq, Clone)]
pub struct DatabaseUserCourseChapterExerciseProgress {
    pub exercise_id: Uuid,
    pub score_given: Option<f32>,
}

#[derive(Debug, Serialize, Deserialize, FromRow, PartialEq, Clone)]
pub struct UserChapterMetrics {
    pub score_given: Option<f32>,
    pub attempted_exercises: Option<i64>,
}

#[derive(Debug, Serialize, Deserialize, FromRow, PartialEq, Clone)]
pub struct UserCourseMetrics {
    pub course_module_id: Uuid,
    pub score_given: Option<f32>,
    pub attempted_exercises: Option<i64>,
}

#[derive(Debug, Serialize, Deserialize, FromRow, PartialEq, Clone)]
pub struct CourseExerciseMetrics {
    course_module_id: Uuid,
    total_exercises: Option<i64>,
    score_maximum: Option<i64>,
}

#[derive(Debug, Serialize, Deserialize, FromRow, PartialEq, Clone, ToSchema)]

pub struct ExerciseUserCounts {
    exercise_name: String,
    exercise_order_number: i32,
    page_order_number: i32,
    chapter_number: i32,
    exercise_id: Uuid,

    n_users_attempted: Option<i64>,

    n_users_with_some_points: Option<i64>,

    n_users_with_max_points: Option<i64>,
}

pub async fn get_course_metrics(
    conn: &mut PgConnection,
    course_id: Uuid,
) -> ModelResult<Vec<CourseExerciseMetrics>> {
    let res = sqlx::query_as!(
        CourseExerciseMetrics,
        r"
SELECT chapters.course_module_id,
  COUNT(exercises.id) AS total_exercises,
  SUM(exercises.score_maximum) AS score_maximum
FROM courses c
  LEFT JOIN exercises ON (c.id = exercises.course_id)
  LEFT JOIN chapters ON (exercises.chapter_id = chapters.id)
WHERE exercises.deleted_at IS NULL
  AND c.id = $1
  AND chapters.course_module_id IS NOT NULL
GROUP BY chapters.course_module_id
        ",
        course_id
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

pub async fn get_course_metrics_open_chapters(
    conn: &mut PgConnection,
    course_id: Uuid,
) -> ModelResult<Vec<CourseExerciseMetrics>> {
    let res = sqlx::query_as!(
        CourseExerciseMetrics,
        r"
SELECT chapters.course_module_id,
  COUNT(exercises.id) AS total_exercises,
  SUM(exercises.score_maximum) AS score_maximum
FROM courses c
  LEFT JOIN exercises ON (c.id = exercises.course_id)
  LEFT JOIN chapters ON (exercises.chapter_id = chapters.id)
WHERE exercises.deleted_at IS NULL
  AND c.id = $1
  AND chapters.course_module_id IS NOT NULL
  AND chapters.deleted_at IS NULL
  AND ((chapters.opens_at < now()) OR chapters.opens_at IS NULL)
GROUP BY chapters.course_module_id
        ",
        course_id
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

pub async fn get_course_metrics_indexed_by_module_id(
    conn: &mut PgConnection,
    course_id: Uuid,
    only_open_chapters: bool,
) -> ModelResult<HashMap<Uuid, CourseExerciseMetrics>> {
    let res = if only_open_chapters {
        get_course_metrics_open_chapters(conn, course_id)
            .await?
            .into_iter()
            .map(|x| (x.course_module_id, x))
            .collect()
    } else {
        get_course_metrics(conn, course_id)
            .await?
            .into_iter()
            .map(|x| (x.course_module_id, x))
            .collect()
    };
    Ok(res)
}

/// Gets course metrics for a single module.
pub async fn get_single_module_metrics(
    conn: &mut PgConnection,
    course_id: Uuid,
    course_module_id: Uuid,
    user_id: Uuid,
) -> ModelResult<UserCourseMetrics> {
    let res = sqlx::query!(
        "
SELECT COUNT(ues.exercise_id) AS attempted_exercises,
  COALESCE(SUM(ues.score_given), 0) AS score_given
FROM user_exercise_states AS ues
  LEFT JOIN exercises ON (ues.exercise_id = exercises.id)
  LEFT JOIN chapters ON (exercises.chapter_id = chapters.id)
WHERE chapters.course_module_id = $1
  AND ues.course_id = $2
  AND ues.activity_progress IN ('completed', 'submitted')
  AND ues.user_id = $3
  AND ues.deleted_at IS NULL
        ",
        course_module_id,
        course_id,
        user_id,
    )
    .map(|x| UserCourseMetrics {
        course_module_id,
        score_given: x.score_given,
        attempted_exercises: x.attempted_exercises,
    })
    .fetch_one(conn)
    .await?;
    Ok(res)
}

/// A student's points and attempts in one chapter with exercises, with the chapter's requirements
/// resolved from its overrides and its module.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UserChapterStanding {
    pub user_id: Uuid,
    pub course_id: Uuid,
    pub course_module_id: Uuid,
    pub chapter_id: Uuid,
    pub chapter_number: i32,
    pub chapter_name: String,
    pub opens_at: Option<DateTime<Utc>>,
    pub score_given: f32,
    pub score_maximum: i32,
    /// Exercises the student has submitted or completed.
    pub attempted_exercises: i32,
    pub total_exercises: i32,
    /// Points needed in this chapter to open the chapters after it, or to lock it.
    pub unlock_requirement: UnlockRequirement,
    /// Set only in per-chapter modules, and unset in chapters exempted by a completion override of 0.
    pub completion_points_percentage: Option<i32>,
    /// Set only in per-chapter modules, and unset in chapters exempted by a completion override of 0.
    pub completion_exercises_attempted_percentage: Option<i32>,
}

impl UserChapterStanding {
    /// Whether the student has at least `percentage` % of this chapter's points. Points are
    /// rounded to two decimals as the UI shows them. Always true for a chapter worth no points.
    pub fn has_points_percentage(&self, percentage: i32) -> bool {
        f32_to_hundredths(self.score_given) >= i64::from(percentage) * i64::from(self.score_maximum)
    }

    /// Points needed in this chapter to open the chapters after it, or to lock it; `None` when
    /// nothing is required.
    pub fn unlock_points_required(&self) -> Option<f32> {
        self.unlock_points_percentage()
            .map(|percentage| self.points_for_percentage(percentage))
    }

    /// Percentage of this chapter's points needed to open the chapters after it, or to lock it;
    /// `None` when nothing is required, including in a chapter worth no points.
    pub fn unlock_points_percentage(&self) -> Option<i32> {
        self.unlock_requirement
            .percentage()
            .filter(|_| self.score_maximum > 0)
    }

    /// Points the per-chapter completion requirement asks of this chapter; `None` when it asks
    /// none.
    pub fn completion_points_required(&self) -> Option<f32> {
        self.completion_points_percentage
            .map(|percentage| self.points_for_percentage(percentage))
    }

    /// Exercises the per-chapter completion requirement asks the student to attempt; `None` when it
    /// asks none.
    pub fn completion_exercises_attempted_required(&self) -> Option<i32> {
        self.completion_exercises_attempted_percentage
            .map(|percentage| (percentage * self.total_exercises + 99) / 100)
    }

    /// Whether a per-chapter completion requirement applies to this chapter.
    pub fn has_completion_requirement(&self) -> bool {
        self.completion_points_percentage.is_some()
            || self.completion_exercises_attempted_percentage.is_some()
    }

    fn points_for_percentage(&self, percentage: i32) -> f32 {
        (percentage * self.score_maximum) as f32 / 100.0
    }

    /// Whether the student has the points this chapter asks for before the chapters after it open,
    /// or before they may lock it.
    pub fn meets_unlock_requirement(&self) -> bool {
        self.unlock_points_percentage()
            .is_none_or(|percentage| self.has_points_percentage(percentage))
    }

    /// Whether the student meets this chapter's part of a per-chapter module's completion
    /// requirements; always true outside per-chapter modules.
    pub fn meets_completion_requirements(&self) -> bool {
        self.completion_points_percentage
            .is_none_or(|percentage| self.has_points_percentage(percentage))
            && self
                .completion_exercises_attempted_percentage
                .is_none_or(|percentage| {
                    i64::from(self.attempted_exercises) * 100
                        >= i64::from(percentage) * i64::from(self.total_exercises)
                })
    }
}

/// Every given user's standing in every non-deleted chapter with exercises of the given courses,
/// optionally only in one module. Users without answers in a chapter get a row with zeros. Ordered
/// by user, course and chapter number.
pub async fn get_user_chapter_standings(
    conn: &mut PgConnection,
    course_ids: &[Uuid],
    user_ids: &[Uuid],
    course_module_id: Option<Uuid>,
) -> ModelResult<Vec<UserChapterStanding>> {
    let rows = sqlx::query!(
        r#"
WITH chapter_totals AS (
  SELECT c.id AS chapter_id,
    c.course_id,
    c.course_module_id,
    c.chapter_number,
    c.name AS chapter_name,
    c.opens_at,
    c.unlock_points_percentage_override,
    cm.chapter_unlock_points_percentage AS module_unlock_points_percentage,
    CASE
      WHEN cm.requirement_scope = 'per_chapter'
      AND c.completion_points_percentage_override IS DISTINCT FROM 0 THEN COALESCE(
        c.completion_points_percentage_override,
        cm.chapter_points_percentage_threshold
      )
    END AS completion_points_percentage,
    CASE
      WHEN cm.requirement_scope = 'per_chapter'
      AND c.completion_points_percentage_override IS DISTINCT FROM 0 THEN cm.chapter_exercises_attempted_percentage_threshold
    END AS completion_exercises_attempted_percentage,
    COUNT(e.id)::integer AS total_exercises,
    SUM(e.score_maximum)::integer AS score_maximum
  FROM chapters c
    JOIN course_modules cm ON cm.id = c.course_module_id
    AND cm.deleted_at IS NULL
    JOIN exercises e ON e.chapter_id = c.id
    AND e.deleted_at IS NULL
  WHERE c.course_id = ANY($1)
    AND c.deleted_at IS NULL
    AND (
      $3::uuid IS NULL
      OR c.course_module_id = $3
    )
  GROUP BY c.id,
    cm.id
),
user_totals AS (
  SELECT ues.user_id,
    e.chapter_id,
    SUM(ues.score_given) AS score_given,
    COUNT(*)::integer AS attempted_exercises
  FROM user_exercise_states ues
    JOIN exercises e ON e.id = ues.exercise_id
    AND e.deleted_at IS NULL
  WHERE ues.course_id = ANY($1)
    AND ues.user_id = ANY($2)
    AND ues.deleted_at IS NULL
    AND ues.activity_progress IN ('completed', 'submitted')
  GROUP BY ues.user_id,
    e.chapter_id
)
SELECT u.user_id AS "user_id!",
  ct.course_id AS "course_id!",
  ct.course_module_id AS "course_module_id!",
  ct.chapter_id AS "chapter_id!",
  ct.chapter_number AS "chapter_number!",
  ct.chapter_name AS "chapter_name!",
  ct.opens_at AS "opens_at?",
  COALESCE(ut.score_given, 0) AS "score_given!",
  ct.score_maximum AS "score_maximum!",
  COALESCE(ut.attempted_exercises, 0) AS "attempted_exercises!",
  ct.total_exercises AS "total_exercises!",
  ct.unlock_points_percentage_override AS "unlock_points_percentage_override?",
  ct.module_unlock_points_percentage AS "module_unlock_points_percentage?",
  ct.completion_points_percentage AS "completion_points_percentage?",
  ct.completion_exercises_attempted_percentage AS "completion_exercises_attempted_percentage?"
FROM chapter_totals ct
  CROSS JOIN UNNEST($2::uuid []) AS u(user_id)
  LEFT JOIN user_totals ut ON ut.user_id = u.user_id
  AND ut.chapter_id = ct.chapter_id
ORDER BY u.user_id,
  ct.course_id,
  ct.chapter_number
        "#,
        course_ids,
        user_ids,
        course_module_id,
    )
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| UserChapterStanding {
            user_id: row.user_id,
            course_id: row.course_id,
            course_module_id: row.course_module_id,
            chapter_id: row.chapter_id,
            chapter_number: row.chapter_number,
            chapter_name: row.chapter_name,
            opens_at: row.opens_at,
            score_given: row.score_given,
            score_maximum: row.score_maximum,
            attempted_exercises: row.attempted_exercises,
            total_exercises: row.total_exercises,
            unlock_requirement: UnlockRequirement::resolve(
                row.unlock_points_percentage_override,
                row.module_unlock_points_percentage,
            ),
            completion_points_percentage: row.completion_points_percentage,
            completion_exercises_attempted_percentage: row
                .completion_exercises_attempted_percentage,
        })
        .collect())
}

/// The user's standing in the chapter; `None` for a chapter without exercises.
pub async fn get_user_chapter_standing(
    conn: &mut PgConnection,
    user_id: Uuid,
    chapter: &chapters::DatabaseChapter,
) -> ModelResult<Option<UserChapterStanding>> {
    let standings = get_user_chapter_standings(
        conn,
        &[chapter.course_id],
        &[user_id],
        Some(chapter.course_module_id),
    )
    .await?;
    Ok(standings.into_iter().find(|s| s.chapter_id == chapter.id))
}

/// `standings` grouped by course module id, keeping their order.
fn standings_by_module(
    standings: Vec<UserChapterStanding>,
) -> HashMap<Uuid, Vec<UserChapterStanding>> {
    standings
        .into_iter()
        .into_group_map_by(|standing| standing.course_module_id)
}

pub async fn get_user_course_metrics(
    conn: &mut PgConnection,
    course_id: Uuid,
    user_id: Uuid,
) -> ModelResult<Vec<UserCourseMetrics>> {
    let res = sqlx::query_as!(
        UserCourseMetrics,
        r"
SELECT chapters.course_module_id,
  COUNT(ues.exercise_id) AS attempted_exercises,
  COALESCE(SUM(ues.score_given), 0) AS score_given
FROM user_exercise_states AS ues
  LEFT JOIN exercises ON (ues.exercise_id = exercises.id)
  LEFT JOIN chapters ON (exercises.chapter_id = chapters.id)
WHERE ues.course_id = $1
  AND ues.activity_progress IN ('completed', 'submitted')
  AND ues.user_id = $2
  AND ues.deleted_at IS NULL
GROUP BY chapters.course_module_id;
        ",
        course_id,
        user_id,
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

pub async fn get_user_course_metrics_only_open_chapters(
    conn: &mut PgConnection,
    course_id: Uuid,
    user_id: Uuid,
) -> ModelResult<Vec<UserCourseMetrics>> {
    let res = sqlx::query_as!(
        UserCourseMetrics,
        r"
SELECT chapters.course_module_id,
  COUNT(ues.exercise_id) AS attempted_exercises,
  COALESCE(SUM(ues.score_given), 0) AS score_given
FROM user_exercise_states AS ues
  LEFT JOIN exercises ON (ues.exercise_id = exercises.id)
  LEFT JOIN chapters ON (exercises.chapter_id = chapters.id)
WHERE ues.course_id = $1
  AND ues.activity_progress IN ('completed', 'submitted')
  AND ues.user_id = $2
  AND ues.deleted_at IS NULL
  AND chapters.deleted_at IS NULL
  AND ((chapters.opens_at < now()) OR chapters.opens_at IS NULL)
GROUP BY chapters.course_module_id;
        ",
        course_id,
        user_id,
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

pub async fn get_user_course_metrics_indexed_by_module_id(
    conn: &mut PgConnection,
    course_id: Uuid,
    user_id: Uuid,
    only_open_chapters: bool,
) -> ModelResult<HashMap<Uuid, UserCourseMetrics>> {
    let res = if only_open_chapters {
        get_user_course_metrics_only_open_chapters(conn, course_id, user_id)
            .await?
            .into_iter()
            .map(|x| (x.course_module_id, x))
            .collect()
    } else {
        get_user_course_metrics(conn, course_id, user_id)
            .await?
            .into_iter()
            .map(|x| (x.course_module_id, x))
            .collect()
    };
    Ok(res)
}

pub async fn get_user_course_chapter_metrics(
    conn: &mut PgConnection,
    course_id: Uuid,
    exercise_ids: &[Uuid],
    user_id: Uuid,
) -> ModelResult<UserChapterMetrics> {
    let res = sqlx::query_as!(
        UserChapterMetrics,
        r#"
SELECT COUNT(ues.exercise_id) AS attempted_exercises,
  COALESCE(SUM(ues.score_given), 0) AS score_given
FROM user_exercise_states AS ues
WHERE ues.exercise_id IN (
    SELECT UNNEST($1::uuid [])
  )
  AND ues.deleted_at IS NULL
  AND ues.activity_progress IN ('completed', 'submitted')
  AND ues.user_id = $2
  AND ues.course_id = $3;
                "#,
        &exercise_ids,
        user_id,
        course_id
    )
    .fetch_one(conn)
    .await?;
    Ok(res)
}

pub async fn get_user_course_progress(
    conn: &mut PgConnection,
    course_id: Uuid,
    user_id: Uuid,
    only_open_chapters: bool,
) -> ModelResult<Vec<UserCourseProgress>> {
    let mut course_metrics =
        get_course_metrics_indexed_by_module_id(&mut *conn, course_id, only_open_chapters).await?;
    let mut user_metrics =
        get_user_course_metrics_indexed_by_module_id(conn, course_id, user_id, only_open_chapters)
            .await?;
    let course = courses::get_course(conn, course_id).await?;
    let course_modules = if only_open_chapters {
        course_modules::get_by_course_id_only_with_open_chapters(conn, course_id).await?
    } else {
        course_modules::get_by_course_id(conn, course_id).await?
    };
    let has_passed_course_exam =
        user_has_passed_exam_for_the_course_based_on_points(conn, user_id, course_id).await?;
    let mut user_answered_module_end_questions =
        user_has_answered_all_questions_for_course_indexed_by_module_id(conn, &course_id, &user_id)
            .await?;
    let mut user_module_completions =
        course_module_completions::get_all_by_course_id_and_user_id(conn, course_id, user_id)
            .await?
            .iter()
            .map(|x| (x.course_module_id, true))
            .collect::<HashMap<Uuid, bool>>();
    let course_modules_metrics: Vec<ModuleProgressMetrics> = course_modules
        .into_iter()
        .map(|m| {
            let user_metrics = user_metrics.remove(&m.id);
            let course_metrics = course_metrics.remove(&m.id);
            let completion_attained = user_module_completions.remove(&m.id);
            let end_questions_answered = user_answered_module_end_questions.remove(&m.id);
            ModuleProgressMetrics {
                module: m,
                user_metrics,
                course_metrics,
                completion_attained,
                end_questions_answered,
            }
        })
        .collect();

    let chapters_by_module = standings_by_module(
        get_user_chapter_standings(conn, &[course_id], &[user_id], None).await?,
    );
    let pending_review_counts = count_pending_reviews_by_chapter(conn, user_id, course_id).await?;
    let gating_chapters = chapter_unlocking::points_gating_chapters(conn, &course).await?;
    merge_modules_with_metrics(
        course_modules_metrics,
        &course.name,
        has_passed_course_exam,
        &ChapterProgressInputs {
            standings_by_course_module_id: chapters_by_module,
            list_only_open_at: only_open_chapters.then(Utc::now),
            pending_review_counts_by_chapter_id: pending_review_counts,
            gating_chapter_by_chapter_id: gating_chapters,
        },
    )
}

/// One course module's exercise standing for one user, and the thresholds an automatic completion
/// measures it against. Points are exercise scores, never ECTS credits.
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone)]
pub struct UserCourseModuleProgress {
    pub score_given: f32,
    /// `None` when the module has no exercises.
    pub score_maximum: Option<u32>,
    /// `None` when the module is completed manually or sets no point threshold.
    pub score_required: Option<i32>,
    /// `None` when the module has no exercises.
    pub total_exercises: Option<u32>,
    /// Exercises the user has answered, counted as the completion check counts them.
    pub attempted_exercises: i32,
    /// `None` when the module is completed manually or sets no attempt threshold.
    pub attempted_exercises_required: Option<i32>,
    /// The thresholds apply only to `by_requirements` and `by_exam`; for `by_exam` they only qualify
    /// the user to take the exam that completion also needs.
    pub completion_method: CompletionMethod,
    /// Set when the requirements count in every chapter with exercises instead of over the whole
    /// module.
    pub per_chapter: Option<ChapterRequirements>,
    pub chapter_requirement_counts: ChapterRequirementCounts,
}

/// How a student stands in a module's per-chapter completion requirements, counting chapters the
/// student has not opened. All zero or empty unless the module counts requirements per chapter.
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone, Default, ToSchema)]
pub struct ChapterRequirementCounts {
    /// Chapters with a requirement the student meets.
    pub met: i32,
    /// Chapters with a requirement.
    pub total: i32,
    /// Numbers of the chapters whose requirement the student does not meet yet, ascending.
    pub unmet_chapter_numbers: Vec<i32>,
}

impl ChapterRequirementCounts {
    /// Counts over one module's chapter standings, in chapter order.
    fn of(standings: &[UserChapterStanding]) -> Self {
        let with_requirement = standings.iter().filter(|s| s.has_completion_requirement());
        let unmet_chapter_numbers: Vec<i32> = with_requirement
            .clone()
            .filter(|s| !s.meets_completion_requirements())
            .map(|s| s.chapter_number)
            .collect();
        let total = with_requirement.count() as i32;
        Self {
            met: total - unmet_chapter_numbers.len() as i32,
            total,
            unmet_chapter_numbers,
        }
    }
}

/// The user's standing in every module of the given courses, keyed by course module id.
///
/// Every non-deleted module of those courses gets an entry, whether or not the user has answered
/// anything in it. Closed chapters are included. Confusable with `get_user_course_progress`, which
/// answers the same question one course at a time.
pub async fn get_user_course_module_progress(
    conn: &mut PgConnection,
    course_ids: &[Uuid],
    user_id: Uuid,
) -> ModelResult<HashMap<Uuid, UserCourseModuleProgress>> {
    let exercise_rows = sqlx::query!(
        r#"
SELECT chapters.course_module_id AS "course_module_id!",
  SUM(exercises.score_maximum) AS "score_maximum!",
  COUNT(exercises.id) AS "total_exercises!"
FROM exercises
  JOIN chapters ON (exercises.chapter_id = chapters.id)
WHERE exercises.course_id = ANY($1)
  AND exercises.deleted_at IS NULL
  AND chapters.deleted_at IS NULL
  AND chapters.course_module_id IS NOT NULL
GROUP BY chapters.course_module_id
        "#,
        course_ids
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut score_maximum_by_module: HashMap<Uuid, i64> = HashMap::new();
    let mut total_exercises_by_module: HashMap<Uuid, i64> = HashMap::new();
    for row in exercise_rows {
        score_maximum_by_module.insert(row.course_module_id, row.score_maximum);
        total_exercises_by_module.insert(row.course_module_id, row.total_exercises);
    }

    let answered_rows = sqlx::query!(
        r#"
SELECT chapters.course_module_id AS "course_module_id!",
  COALESCE(SUM(ues.score_given), 0) AS "score_given!",
  COUNT(ues.exercise_id) AS "attempted_exercises!"
FROM user_exercise_states AS ues
  JOIN exercises ON (ues.exercise_id = exercises.id)
  JOIN chapters ON (exercises.chapter_id = chapters.id)
WHERE ues.course_id = ANY($1)
  AND ues.user_id = $2
  AND ues.activity_progress IN ('completed', 'submitted')
  AND ues.deleted_at IS NULL
  AND exercises.deleted_at IS NULL
  AND chapters.deleted_at IS NULL
  AND chapters.course_module_id IS NOT NULL
GROUP BY chapters.course_module_id
        "#,
        course_ids,
        user_id
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut score_given_by_module: HashMap<Uuid, f32> = HashMap::new();
    let mut attempted_exercises_by_module: HashMap<Uuid, i64> = HashMap::new();
    for row in answered_rows {
        score_given_by_module.insert(row.course_module_id, row.score_given);
        attempted_exercises_by_module.insert(row.course_module_id, row.attempted_exercises);
    }

    let standings_by_module =
        standings_by_module(get_user_chapter_standings(conn, course_ids, &[user_id], None).await?);

    course_modules::get_by_course_ids(conn, course_ids)
        .await?
        .into_iter()
        .map(|course_module| {
            let requirements = course_module.completion_policy.requirements();
            let standings = standings_by_module
                .get(&course_module.id)
                .map(Vec::as_slice)
                .unwrap_or_default();
            let progress = UserCourseModuleProgress {
                score_given: option_f32_to_f32_two_decimals_with_none_as_zero(
                    score_given_by_module.get(&course_module.id).copied(),
                ),
                score_maximum: score_maximum_by_module
                    .get(&course_module.id)
                    .copied()
                    .map(TryInto::try_into)
                    .transpose()?,
                score_required: requirements.and_then(|x| x.number_of_points_treshold),
                total_exercises: total_exercises_by_module
                    .get(&course_module.id)
                    .copied()
                    .map(TryInto::try_into)
                    .transpose()?,
                attempted_exercises: attempted_exercises_by_module
                    .get(&course_module.id)
                    .copied()
                    .unwrap_or(0)
                    .try_into()?,
                attempted_exercises_required: requirements
                    .and_then(|x| x.number_of_exercises_attempted_treshold),
                completion_method: course_module.completion_policy.method(),
                per_chapter: requirements.and_then(|x| x.per_chapter.clone()),
                chapter_requirement_counts: ChapterRequirementCounts::of(standings),
            };
            Ok((course_module.id, progress))
        })
        .collect::<ModelResult<_>>()
}

/// Gets the total amount of points that the user has received from an exam.
///
/// The caller should take into consideration that for an ongoing exam the result will be volatile.
pub async fn get_user_total_exam_points(
    conn: &mut PgConnection,
    user_id: Uuid,
    exam_id: Uuid,
) -> ModelResult<Option<f32>> {
    let res = sqlx::query!(
        r#"
SELECT SUM(score_given) AS "points"
FROM user_exercise_states
WHERE user_id = $2
  AND exam_id = $1
  AND deleted_at IS NULL
        "#,
        exam_id,
        user_id,
    )
    .map(|x| x.points)
    .fetch_one(conn)
    .await?;
    Ok(res)
}

impl ChapterProgress {
    fn new(
        standing: &UserChapterStanding,
        pending_review_count: i32,
        opens_after_chapter_id: Option<Uuid>,
    ) -> Self {
        Self {
            chapter_id: standing.chapter_id,
            chapter_number: standing.chapter_number,
            chapter_name: standing.chapter_name.clone(),
            opens_at: standing.opens_at,
            score_given: option_f32_to_f32_two_decimals_with_none_as_zero(Some(
                standing.score_given,
            )),
            score_maximum: standing.score_maximum,
            attempted_exercises: standing.attempted_exercises,
            total_exercises: standing.total_exercises,
            score_required: standing.completion_points_required(),
            score_required_percentage: standing.completion_points_percentage,
            attempted_required: standing.completion_exercises_attempted_required(),
            attempted_required_percentage: standing.completion_exercises_attempted_percentage,
            meets_requirement: standing.meets_completion_requirements(),
            unlock_points_required: standing.unlock_points_required(),
            unlock_points_percentage: standing.unlock_points_percentage(),
            meets_unlock_requirement: standing.meets_unlock_requirement(),
            opens_after_chapter_id,
            pending_review_count,
        }
    }
}

/// The user's per-chapter standing that [`merge_modules_with_metrics`] lists under each module.
#[derive(Default)]
struct ChapterProgressInputs {
    standings_by_course_module_id: HashMap<Uuid, Vec<UserChapterStanding>>,
    /// Lists only the chapters open at this time; unopened ones still count towards requirements.
    list_only_open_at: Option<DateTime<Utc>>,
    pending_review_counts_by_chapter_id: HashMap<Uuid, i32>,
    gating_chapter_by_chapter_id: HashMap<Uuid, Uuid>,
}

struct ModuleProgressMetrics {
    module: CourseModule,
    user_metrics: Option<UserCourseMetrics>,
    course_metrics: Option<CourseExerciseMetrics>,
    completion_attained: Option<bool>,
    end_questions_answered: Option<bool>,
}

fn merge_modules_with_metrics(
    course_modules_metrics: Vec<ModuleProgressMetrics>,
    default_course_module_name_placeholder: &str,
    has_passed_course_exam: bool,
    chapters: &ChapterProgressInputs,
) -> ModelResult<Vec<UserCourseProgress>> {
    let ChapterProgressInputs {
        standings_by_course_module_id: chapter_standings_by_course_module_id,
        list_only_open_at: list_only_chapters_open_at,
        pending_review_counts_by_chapter_id,
        gating_chapter_by_chapter_id,
    } = chapters;
    course_modules_metrics
        .into_iter()
        .map(|metrics| {
            let course_module = metrics.module;
            let user_metrics: Option<UserCourseMetrics> = metrics.user_metrics;
            let course_metrics: Option<CourseExerciseMetrics> = metrics.course_metrics;
            let requirements = course_module.completion_policy.requirements();
            let standings = chapter_standings_by_course_module_id
                .get(&course_module.id)
                .map(Vec::as_slice)
                .unwrap_or_default();
            let chapters: Vec<ChapterProgress> = standings
                .iter()
                .filter(|standing| {
                    list_only_chapters_open_at
                        .is_none_or(|now| chapters::is_open_at(standing.opens_at, now))
                })
                .map(|standing| {
                    ChapterProgress::new(
                        standing,
                        pending_review_counts_by_chapter_id
                            .get(&standing.chapter_id)
                            .copied()
                            .unwrap_or(0),
                        gating_chapter_by_chapter_id
                            .get(&standing.chapter_id)
                            .copied(),
                    )
                })
                .collect();
            let ending_questionnaire_answered = metrics.end_questions_answered.unwrap_or(false);
            let completion_method = course_module.completion_policy.method();
            let completion_attained = metrics.completion_attained.unwrap_or(false);
            let requires_ending_questionnaire = course_module.ending_questions_required;

            // is the user ready to answer end questionnaire?
            // todo: check the per chapter requirements!!
            let ready_to_answer_ending_questionnaire = if !completion_attained
                && requires_ending_questionnaire
                && !ending_questionnaire_answered
                && (CompletionMethod::ByExam == completion_method
                    || CompletionMethod::ByRequirements == completion_method)
            {
                if let Some(req) = requirements
                    && let Some(u_m) = &user_metrics
                {
                    // does the user meet the exercise requirements to pass?
                    u_m.score_given.unwrap_or(0_f32)
                        >= req.number_of_points_treshold.unwrap_or(0_i32) as f32
                        && u_m.attempted_exercises.unwrap_or(0)
                            >= req.number_of_exercises_attempted_treshold.unwrap_or(0) as i64
                } else {
                    // check per chapter requirements
                    false
                }
            } else {
                false
            };

            let progress = UserCourseProgress {
                course_module_id: course_module.id,
                // Only default course module doesn't have a name.
                course_module_name: course_module
                    .name
                    .unwrap_or_else(|| default_course_module_name_placeholder.to_string()),
                course_module_order_number: course_module.order_number,
                score_given: option_f32_to_f32_two_decimals_with_none_as_zero(
                    user_metrics.as_ref().and_then(|x| x.score_given.to_owned()),
                ),
                score_required: requirements.and_then(|x| x.number_of_points_treshold),
                score_maximum: course_metrics
                    .as_ref()
                    .and_then(|x| x.score_maximum)
                    .map(TryInto::try_into)
                    .transpose()?,
                total_exercises: course_metrics
                    .and_then(|x| x.total_exercises)
                    .map(TryInto::try_into)
                    .transpose()?,
                attempted_exercises: user_metrics
                    .and_then(|x| x.attempted_exercises)
                    .map(TryInto::try_into)
                    .transpose()?,
                attempted_exercises_required: requirements
                    .and_then(|x| x.number_of_exercises_attempted_treshold),
                requires_ending_questionnaire,
                ending_questionnaire_answered,
                completion_attained,
                ready_to_answer_ending_questionnaire,
                exam_passed: has_passed_course_exam,
                completion_method,
                per_chapter: requirements.and_then(|x| x.per_chapter.clone()),
                chapter_requirement_counts: ChapterRequirementCounts::of(standings),
                chapters,
            };
            Ok(progress)
        })
        .collect::<ModelResult<_>>()
}

pub async fn get_user_course_chapter_exercises_progress(
    conn: &mut PgConnection,
    course_id: Uuid,
    exercise_ids: &[Uuid],
    user_id: Uuid,
) -> ModelResult<Vec<DatabaseUserCourseChapterExerciseProgress>> {
    let res = sqlx::query_as!(
        DatabaseUserCourseChapterExerciseProgress,
        r#"
SELECT COALESCE(ues.score_given, 0) AS score_given,
  ues.exercise_id AS exercise_id
FROM user_exercise_states AS ues
WHERE ues.deleted_at IS NULL
  AND ues.exercise_id IN (
    SELECT UNNEST($1::uuid [])
  )
  AND ues.course_id = $2
  AND ues.user_id = $3;
        "#,
        exercise_ids,
        course_id,
        user_id,
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

pub async fn get_or_create_user_exercise_state(
    conn: &mut PgConnection,
    user_id: Uuid,
    exercise_id: Uuid,
    course_id: Option<Uuid>,
    exam_id: Option<Uuid>,
) -> ModelResult<UserExerciseState> {
    let existing = sqlx::query_as!(
        UserExerciseState,
        r#"
SELECT *FROM user_exercise_states
WHERE user_id = $1
  AND exercise_id = $2
  AND (course_id = $3 OR exam_id = $4)
  AND deleted_at IS NULL
"#,
        user_id,
        exercise_id,
        course_id,
        exam_id
    )
    .fetch_optional(&mut *conn)
    .await?;

    let res = if let Some(existing) = existing {
        existing
    } else {
        sqlx::query_as!(
            UserExerciseState,
            r#"
    INSERT INTO user_exercise_states (user_id, exercise_id, course_id, exam_id)
    VALUES ($1, $2, $3, $4)
    RETURNING *      "#,
            user_id,
            exercise_id,
            course_id,
            exam_id
        )
        .fetch_one(&mut *conn)
        .await?
    };
    Ok(res)
}

pub async fn get_or_create_user_exercise_state_for_users(
    conn: &mut PgConnection,
    user_ids: &[Uuid],
    exercise_id: Uuid,
    course_id: Option<Uuid>,
    exam_id: Option<Uuid>,
) -> ModelResult<HashMap<Uuid, UserExerciseState>> {
    let existing = sqlx::query_as!(
        UserExerciseState,
        r#"
SELECT *FROM user_exercise_states
WHERE user_id IN (
    SELECT UNNEST($1::uuid [])
  )
  AND exercise_id = $2
  AND (course_id = $3 OR exam_id = $4)
  AND deleted_at IS NULL
"#,
        user_ids,
        exercise_id,
        course_id,
        exam_id
    )
    .fetch_all(&mut *conn)
    .await?;

    let mut res = HashMap::with_capacity(user_ids.len());
    for item in existing.into_iter() {
        res.insert(item.user_id, item);
    }

    let missing_user_ids = user_ids
        .iter()
        .filter(|user_id| !res.contains_key(user_id))
        .copied()
        .collect::<Vec<_>>();

    let created = sqlx::query_as!(
        UserExerciseState,
        r#"
    INSERT INTO user_exercise_states (user_id, exercise_id, course_id, exam_id)
    SELECT UNNEST($1::uuid []), $2, $3, $4
    RETURNING *      "#,
        &missing_user_ids,
        exercise_id,
        course_id,
        exam_id
    )
    .fetch_all(&mut *conn)
    .await?;

    for item in created.into_iter() {
        res.insert(item.user_id, item);
    }
    Ok(res)
}

pub async fn get_by_user_ids_and_exercise_id(
    conn: &mut PgConnection,
    user_ids: &[Uuid],
    exercise_id: Uuid,
) -> ModelResult<Vec<UserExerciseState>> {
    let res = sqlx::query_as!(
        UserExerciseState,
        r#"
SELECT *FROM user_exercise_states
WHERE user_id = ANY($1)
  AND exercise_id = $2
  AND deleted_at IS NULL
        "#,
        user_ids,
        exercise_id
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

pub async fn get_by_course_id_and_user_ids_and_exercise_ids(
    conn: &mut PgConnection,
    course_id: Uuid,
    user_ids: &[Uuid],
    exercise_ids: &[Uuid],
) -> ModelResult<Vec<UserExerciseState>> {
    let res = sqlx::query_as!(
        UserExerciseState,
        r#"
SELECT ues.id,
  ues.user_id,
  ues.exercise_id,
  ues.course_id,
  ues.exam_id,
  ues.created_at,
  ues.updated_at,
  ues.deleted_at,
  ues.score_given,
  ues.grading_progress,
  ues.activity_progress,
  ues.reviewing_stage,
  ues.selected_exercise_slide_id
FROM user_exercise_states ues
  JOIN exercises e ON e.id = ues.exercise_id
WHERE ues.course_id = $1
  AND e.course_id = $1
  AND ues.user_id = ANY($2)
  AND ues.exercise_id = ANY($3)
  AND ues.deleted_at IS NULL
  AND e.deleted_at IS NULL
        "#,
        course_id,
        user_ids,
        exercise_ids
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

pub async fn get_by_id(conn: &mut PgConnection, id: Uuid) -> ModelResult<UserExerciseState> {
    let res = sqlx::query_as!(
        UserExerciseState,
        r#"
SELECT *FROM user_exercise_states
WHERE id = $1
  AND deleted_at IS NULL
        "#,
        id,
    )
    .fetch_one(conn)
    .await?;
    Ok(res)
}

pub async fn recalculate_by_id_and_exercise_id(
    conn: &mut PgConnection,
    state_id: Uuid,
    exercise_id: Uuid,
) -> ModelResult<UserExerciseState> {
    sqlx::query!(
        r#"
SELECT id
FROM user_exercise_states
WHERE id = $1
  AND exercise_id = $2
  AND deleted_at IS NULL
        "#,
        state_id,
        exercise_id
    )
    .fetch_one(&mut *conn)
    .await?;

    crate::library::user_exercise_state_updater::update_user_exercise_state(conn, state_id).await
}

pub async fn get_by_ids(
    conn: &mut PgConnection,
    ids: &[Uuid],
) -> ModelResult<Vec<UserExerciseState>> {
    let res = sqlx::query_as!(
        UserExerciseState,
        r#"
SELECT *FROM user_exercise_states
WHERE id = ANY($1)
AND deleted_at IS NULL
"#,
        &ids
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

pub async fn get_user_total_course_points(
    conn: &mut PgConnection,
    user_id: Uuid,
    course_id: Uuid,
) -> ModelResult<Option<f32>> {
    let res = sqlx::query!(
        r#"
SELECT SUM(score_given) AS "total_points"
FROM user_exercise_states
WHERE user_id = $1
  AND course_id = $2
  AND deleted_at IS NULL
  GROUP BY user_id
        "#,
        user_id,
        course_id,
    )
    .map(|x| x.total_points)
    .fetch_one(conn)
    .await?;
    Ok(res)
}

pub async fn get_users_current_by_exercise(
    conn: &mut PgConnection,
    user_id: Uuid,
    exercise: &Exercise,
) -> ModelResult<UserExerciseState> {
    let course_or_exam_id =
        CourseOrExamId::from_course_and_exam_ids(exercise.course_id, exercise.exam_id)?;

    let user_exercise_state =
        get_user_exercise_state_if_exists(conn, user_id, exercise.id, course_or_exam_id)
            .await?
            .ok_or_else(|| {
                ModelError::new(
                    ModelErrorType::PreconditionFailed,
                    "Missing user exercise state.".to_string(),
                    None,
                )
            })?;
    Ok(user_exercise_state)
}

pub async fn get_user_exercise_state_if_exists(
    conn: &mut PgConnection,
    user_id: Uuid,
    exercise_id: Uuid,
    course_or_exam_id: CourseOrExamId,
) -> ModelResult<Option<UserExerciseState>> {
    let (course_id, exam_id) = course_or_exam_id.to_course_and_exam_ids();
    let res = sqlx::query_as!(
        UserExerciseState,
        r#"
SELECT *FROM user_exercise_states
WHERE user_id = $1
  AND exercise_id = $2
  AND (course_id = $3 OR exam_id = $4)
  AND deleted_at IS NULL
      "#,
        user_id,
        exercise_id,
        course_id,
        exam_id
    )
    .fetch_optional(conn)
    .await?;
    Ok(res)
}

/// Returns true when user has chapter exercises pending teacher review.
pub async fn has_pending_manual_reviews_in_chapter(
    conn: &mut PgConnection,
    user_id: Uuid,
    chapter_id: Uuid,
) -> ModelResult<bool> {
    struct PendingManualReviewsInChapterRow {
        exists: bool,
    }

    let pending_manual_reviews = sqlx::query_as!(
        PendingManualReviewsInChapterRow,
        r#"
SELECT EXISTS (
    SELECT 1
    FROM user_exercise_states ues
    JOIN exercises e ON e.id = ues.exercise_id
    WHERE ues.user_id = $1
      AND e.chapter_id = $2
      AND ues.reviewing_stage = 'waiting_for_manual_grading'::reviewing_stage
      AND ues.deleted_at IS NULL
      AND e.deleted_at IS NULL
 ) as "exists!"
        "#,
        user_id,
        chapter_id
    )
    .fetch_one(conn)
    .await?
    .exists;
    Ok(pending_manual_reviews)
}

/// The user's answers in each chapter of the course whose points wait for other students' peer
/// reviews or a teacher's grading, by chapter id; chapters with none are left out. Answers still
/// waiting for the student's own peer or self reviews are not counted.
pub async fn count_pending_reviews_by_chapter(
    conn: &mut PgConnection,
    user_id: Uuid,
    course_id: Uuid,
) -> ModelResult<HashMap<Uuid, i32>> {
    Ok(
        count_pending_reviews_by_user_and_chapter(conn, &[user_id], course_id)
            .await?
            .into_iter()
            .map(|((_, chapter_id), count)| (chapter_id, count))
            .collect(),
    )
}

/// [`count_pending_reviews_by_chapter`] for several users, keyed by user id and chapter id.
pub async fn count_pending_reviews_by_user_and_chapter(
    conn: &mut PgConnection,
    user_ids: &[Uuid],
    course_id: Uuid,
) -> ModelResult<HashMap<(Uuid, Uuid), i32>> {
    let rows = sqlx::query!(
        r#"
SELECT ues.user_id,
  e.chapter_id AS "chapter_id!",
  COUNT(*)::integer AS "count!"
FROM user_exercise_states ues
  JOIN exercises e ON e.id = ues.exercise_id
WHERE ues.user_id = ANY($1)
  AND ues.course_id = $2
  AND e.chapter_id IS NOT NULL
  AND ues.reviewing_stage IN (
    'waiting_for_peer_reviews',
    'waiting_for_manual_grading'
  )
  AND ues.deleted_at IS NULL
  AND e.deleted_at IS NULL
GROUP BY ues.user_id,
  e.chapter_id
        "#,
        user_ids,
        course_id
    )
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| ((r.user_id, r.chapter_id), r.count))
        .collect())
}

/// Returns true when the user has exercises in the given course module pending teacher review.
pub async fn has_pending_manual_reviews_in_module(
    conn: &mut PgConnection,
    user_id: Uuid,
    course_id: Uuid,
    course_module_id: Uuid,
) -> ModelResult<bool> {
    struct PendingManualReviewsInModuleRow {
        exists: bool,
    }

    let pending_manual_reviews = sqlx::query_as!(
        PendingManualReviewsInModuleRow,
        r#"
SELECT EXISTS (
    SELECT 1
    FROM user_exercise_states ues
    JOIN exercises e ON e.id = ues.exercise_id
    JOIN chapters c ON c.id = e.chapter_id
    WHERE ues.user_id = $1
      AND ues.course_id = $2
      AND c.course_module_id = $3
      AND ues.reviewing_stage = 'waiting_for_manual_grading'::reviewing_stage
      AND ues.deleted_at IS NULL
      AND e.deleted_at IS NULL
      AND c.deleted_at IS NULL
 ) as "exists!"
        "#,
        user_id,
        course_id,
        course_module_id
    )
    .fetch_one(conn)
    .await?
    .exists;
    Ok(pending_manual_reviews)
}

pub async fn get_all_for_user_and_course_or_exam(
    conn: &mut PgConnection,
    user_id: Uuid,
    course_or_exam_id: CourseOrExamId,
) -> ModelResult<Vec<UserExerciseState>> {
    let (course_id, exam_id) = course_or_exam_id.to_course_and_exam_ids();
    let res = sqlx::query_as!(
        UserExerciseState,
        r#"
SELECT *FROM user_exercise_states
WHERE user_id = $1
  AND (course_id = $2 OR exam_id = $3)
  AND deleted_at IS NULL
      "#,
        user_id,
        course_id,
        exam_id
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

pub async fn upsert_selected_exercise_slide_id(
    conn: &mut PgConnection,
    user_id: Uuid,
    exercise_id: Uuid,
    course_id: Option<Uuid>,
    exam_id: Option<Uuid>,
    selected_exercise_slide_id: Option<Uuid>,
) -> ModelResult<()> {
    let existing = sqlx::query!(
        "
SELECT
FROM user_exercise_states
WHERE user_id = $1
  AND exercise_id = $2
  AND (course_id = $3 OR exam_id = $4)
  AND deleted_at IS NULL
",
        user_id,
        exercise_id,
        course_id,
        exam_id
    )
    .fetch_optional(&mut *conn)
    .await?;
    if existing.is_some() {
        sqlx::query!(
            "
UPDATE user_exercise_states
SET selected_exercise_slide_id = $4
WHERE user_id = $1
  AND exercise_id = $2
  AND (course_id = $3 OR exam_id = $5)
  AND deleted_at IS NULL
    ",
            user_id,
            exercise_id,
            course_id,
            selected_exercise_slide_id,
            exam_id
        )
        .execute(&mut *conn)
        .await?;
    } else {
        sqlx::query!(
            "
    INSERT INTO user_exercise_states (
        user_id,
        exercise_id,
        course_id,
        selected_exercise_slide_id,
        exam_id
      )
    VALUES ($1, $2, $3, $4, $5)
    ",
            user_id,
            exercise_id,
            course_id,
            selected_exercise_slide_id,
            exam_id
        )
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

/// TODO: should be moved to the user_exercise_state_updater as a private module so that this cannot be called outside of that module
pub async fn update(
    conn: &mut PgConnection,
    user_exercise_state_update: UserExerciseStateUpdate,
) -> ModelResult<UserExerciseState> {
    let res = sqlx::query_as!(
        UserExerciseState,
        r#"
UPDATE user_exercise_states
SET score_given = $1,
  activity_progress = $2,
  reviewing_stage = $3,
  grading_progress = $4
WHERE id = $5
  AND deleted_at IS NULL
RETURNING *        "#,
        user_exercise_state_update.score_given,
        user_exercise_state_update.activity_progress as ActivityProgress,
        user_exercise_state_update.reviewing_stage as ReviewingStage,
        user_exercise_state_update.grading_progress as GradingProgress,
        user_exercise_state_update.id,
    )
    .fetch_one(conn)
    .await?;
    Ok(res)
}

pub async fn update_reviewing_stage(
    conn: &mut PgConnection,
    user_id: Uuid,
    course_or_exam_id: CourseOrExamId,
    exercise_id: Uuid,
    new_reviewing_stage: ReviewingStage,
) -> ModelResult<UserExerciseState> {
    let (course_id, exam_id) = course_or_exam_id.to_course_and_exam_ids();
    let res = sqlx::query_as!(
        UserExerciseState,
        r#"
UPDATE user_exercise_states
SET reviewing_stage = $5
WHERE user_id = $1
AND (course_id = $2 OR exam_id = $3)
AND exercise_id = $4
RETURNING *        "#,
        user_id,
        course_id,
        exam_id,
        exercise_id,
        new_reviewing_stage as ReviewingStage
    )
    .fetch_one(conn)
    .await?;
    Ok(res)
}

/// TODO: should be removed
pub async fn update_exercise_progress(
    conn: &mut PgConnection,
    id: Uuid,
    reviewing_stage: ReviewingStage,
) -> ModelResult<UserExerciseState> {
    let res = sqlx::query_as!(
        UserExerciseState,
        r#"
UPDATE user_exercise_states
SET reviewing_stage = $1
WHERE id = $2
  AND deleted_at IS NULL
RETURNING *        "#,
        reviewing_stage as ReviewingStage,
        id
    )
    .fetch_one(conn)
    .await?;
    Ok(res)
}

/// Convenience struct that combines user state to the exercise.
///
/// Many operations require information about both the user state and the exercise. However, because
/// exercises can either belong to a course or an exam it can get difficult to track the proper context.
pub struct ExerciseWithUserState {
    exercise: Exercise,
    user_exercise_state: UserExerciseState,
    type_data: EwusCourseOrExam,
}

impl ExerciseWithUserState {
    pub fn new(exercise: Exercise, user_exercise_state: UserExerciseState) -> ModelResult<Self> {
        let state = EwusCourseOrExam::from_exercise_and_user_exercise_state(
            &exercise,
            &user_exercise_state,
        )?;
        Ok(Self {
            exercise,
            user_exercise_state,
            type_data: state,
        })
    }

    /// Provides a reference to the inner `Exercise`.
    pub fn exercise(&self) -> &Exercise {
        &self.exercise
    }

    /// Provides a reference to the inner `UserExerciseState`.
    pub fn user_exercise_state(&self) -> &UserExerciseState {
        &self.user_exercise_state
    }

    pub fn exercise_context(&self) -> &EwusCourseOrExam {
        &self.type_data
    }

    pub fn set_user_exercise_state(
        &mut self,
        user_exercise_state: UserExerciseState,
    ) -> ModelResult<()> {
        self.type_data = EwusCourseOrExam::from_exercise_and_user_exercise_state(
            &self.exercise,
            &user_exercise_state,
        )?;
        self.user_exercise_state = user_exercise_state;
        Ok(())
    }

    pub fn is_exam_exercise(&self) -> bool {
        match self.type_data {
            EwusCourseOrExam::Course(_) => false,
            EwusCourseOrExam::Exam(_) => true,
        }
    }
}

pub struct EwusCourse {
    pub course_id: Uuid,
}

pub struct EwusExam {
    pub exam_id: Uuid,
}

pub enum EwusContext<C, E> {
    Course(C),
    Exam(E),
}

pub enum EwusCourseOrExam {
    Course(EwusCourse),
    Exam(EwusExam),
}

impl EwusCourseOrExam {
    pub fn from_exercise_and_user_exercise_state(
        exercise: &Exercise,
        user_exercise_state: &UserExerciseState,
    ) -> ModelResult<Self> {
        if exercise.id == user_exercise_state.exercise_id {
            let course_id = exercise.course_id;
            let exam_id = exercise.exam_id;
            match (course_id, exam_id) {
                (None, Some(exam_id)) => Ok(Self::Exam(EwusExam { exam_id })),
                (Some(course_id), None) => Ok(Self::Course(EwusCourse { course_id })),
                _ => Err(ModelError::new(
                    ModelErrorType::Generic,
                    "Invalid initializer data.".to_string(),
                    None,
                )),
            }
        } else {
            Err(ModelError::new(
                ModelErrorType::Generic,
                "Exercise doesn't match the state.".to_string(),
                None,
            ))
        }
    }
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone)]
pub struct CourseUserPoints {
    pub user_id: Uuid,
    pub points_for_each_chapter: Vec<CourseUserPointsInner>,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone)]
pub struct CourseUserPointsInner {
    pub chapter_number: i32,
    pub points_for_chapter: f32,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone)]
pub struct ExamUserPoints {
    pub user_id: Uuid,
    pub email: String,
    pub points_for_exercise: Vec<ExamUserPointsInner>,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone)]
pub struct ExamUserPointsInner {
    pub exercise_id: Uuid,
    pub score_given: f32,
}

pub fn stream_course_points(
    conn: &mut PgConnection,
    course_id: Uuid,
) -> impl Stream<Item = sqlx::Result<CourseUserPoints>> + '_ {
    sqlx::query!(
        "
SELECT user_id,
  to_jsonb(array_agg(to_jsonb(uue) - 'email' - 'user_id')) AS points_for_each_chapter
FROM (
    SELECT ud.email,
      u.id AS user_id,
      c.chapter_number,
      COALESCE(SUM(ues.score_given), 0) AS points_for_chapter
    FROM user_exercise_states ues
      JOIN users u ON u.id = ues.user_id
      JOIN user_details ud ON ud.user_id = u.id
      JOIN exercises e ON e.id = ues.exercise_id
      JOIN chapters c on e.chapter_id = c.id
    WHERE ues.course_id = $1
      AND ues.deleted_at IS NULL
      AND c.deleted_at IS NULL
      AND u.deleted_at IS NULL
      AND e.deleted_at IS NULL
    GROUP BY ud.email,
      u.id,
      c.chapter_number
  ) as uue
GROUP BY user_id

",
        course_id
    )
    .try_map(|i| {
        let user_id = i.user_id;
        let points_for_each_chapter = i.points_for_each_chapter.unwrap_or(Value::Null);
        serde_json::from_value(points_for_each_chapter)
            .map(|points_for_each_chapter| CourseUserPoints {
                user_id,
                points_for_each_chapter,
            })
            .map_err(|e| sqlx::Error::Decode(Box::new(e)))
    })
    .fetch(conn)
}

pub fn stream_exam_points(
    conn: &mut PgConnection,
    exam_id: Uuid,
) -> impl Stream<Item = sqlx::Result<ExamUserPoints>> + '_ {
    sqlx::query!(
        "
SELECT user_id,
  email,
  to_jsonb(array_agg(to_jsonb(uue) - 'email' - 'user_id')) AS points_for_exercises
FROM (
    SELECT u.id AS user_id,
      ud.email,
      exercise_id,
      COALESCE(score_given, 0) as score_given
    FROM user_exercise_states ues
      JOIN users u ON u.id = ues.user_id
      JOIN user_details ud ON ud.user_id = u.id
      JOIN exercises e ON e.id = ues.exercise_id
    WHERE ues.exam_id = $1
      AND ues.deleted_at IS NULL
      AND u.deleted_at IS NULL
      AND e.deleted_at IS NULL
  ) as uue
GROUP BY user_id,
  email
",
        exam_id
    )
    .try_map(|i| {
        let user_id = i.user_id;
        let points_for_exercises = i.points_for_exercises.unwrap_or(Value::Null);
        serde_json::from_value(points_for_exercises)
            .map(|points_for_exercise| ExamUserPoints {
                user_id,
                points_for_exercise,
                email: i.email,
            })
            .map_err(|e| sqlx::Error::Decode(Box::new(e)))
    })
    .fetch(conn)
}

pub async fn get_course_users_counts_by_exercise(
    conn: &mut PgConnection,
    course_id: Uuid,
) -> ModelResult<Vec<ExerciseUserCounts>> {
    let res = sqlx::query_as!(
        ExerciseUserCounts,
        r#"
SELECT exercises.name as exercise_name,
  exercises.order_number as exercise_order_number,
  pages.order_number as page_order_number,
  chapters.chapter_number,
  stat_data.*
FROM (
    SELECT exercise_id,
      COUNT(DISTINCT user_id) FILTER (
        WHERE ues.activity_progress = 'completed'
      ) as n_users_attempted,
      COUNT(DISTINCT user_id) FILTER (
        WHERE ues.score_given IS NOT NULL
          and ues.score_given > 0
          AND ues.activity_progress = 'completed'
      ) as n_users_with_some_points,
      COUNT(DISTINCT user_id) FILTER (
        WHERE ues.score_given IS NOT NULL
          and ues.score_given >= exercises.score_maximum
          and ues.activity_progress = 'completed'
      ) as n_users_with_max_points
    FROM exercises
      JOIN user_exercise_states ues on exercises.id = ues.exercise_id
    WHERE exercises.course_id = $1
      AND exercises.deleted_at IS NULL
      AND ues.deleted_at IS NULL
    GROUP BY exercise_id
  ) as stat_data
  JOIN exercises ON stat_data.exercise_id = exercises.id
  JOIN pages on exercises.page_id = pages.id
  JOIN chapters on pages.chapter_id = chapters.id
WHERE exercises.deleted_at IS NULL
  AND pages.deleted_at IS NULL
  AND chapters.deleted_at IS NULL
          "#,
        course_id
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone)]

pub struct ExportedUserExerciseState {
    pub id: Uuid,
    pub user_id: Uuid,
    pub exercise_id: Uuid,
    pub course_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub score_given: Option<f32>,
    pub grading_progress: GradingProgress,
    pub activity_progress: ActivityProgress,
    pub reviewing_stage: ReviewingStage,
    pub selected_exercise_slide_id: Option<Uuid>,
}

pub fn stream_user_exercise_states_for_course<'a>(
    conn: &'a mut PgConnection,
    course_ids: &'a [Uuid],
) -> impl Stream<Item = sqlx::Result<ExportedUserExerciseState>> + 'a {
    sqlx::query_as!(
        ExportedUserExerciseState,
        r#"
SELECT id,
  user_id,
  exercise_id,
  course_id,
  created_at,
  updated_at,
  score_given,
  grading_progress,
  activity_progress,
  reviewing_stage,
  selected_exercise_slide_id
FROM user_exercise_states
WHERE course_id = ANY($1)
  AND deleted_at IS NULL
        "#,
        course_ids
    )
    .fetch(conn)
}

pub async fn get_all_for_course(
    conn: &mut PgConnection,
    course_id: Uuid,
) -> ModelResult<Vec<UserExerciseState>> {
    let res = sqlx::query_as!(
        UserExerciseState,
        r#"
SELECT *FROM user_exercise_states
WHERE course_id = $1
  AND deleted_at IS NULL
"#,
        course_id,
    )
    .fetch_all(&mut *conn)
    .await?;
    Ok(res)
}

pub async fn get_returned_exercise_ids_for_user_and_course(
    conn: &mut PgConnection,
    exercise_ids: &[Uuid],
    user_id: Uuid,
    course_id: Uuid,
) -> ModelResult<Vec<Uuid>> {
    let returned_exercise_ids = sqlx::query_scalar!(
        r#"
SELECT DISTINCT exercise_id
FROM user_exercise_states
WHERE exercise_id = ANY($1::uuid[])
  AND user_id = $2
  AND course_id = $3
  AND deleted_at IS NULL
  AND activity_progress IN ('completed', 'submitted')
        "#,
        exercise_ids,
        user_id,
        course_id,
    )
    .fetch_all(conn)
    .await?;

    Ok(returned_exercise_ids)
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, FromRow)]
pub struct UserExerciseStateWithExerciseName {
    pub exercise_id: Uuid,
    pub exercise_name: String,
    pub reviewing_stage: ReviewingStage,
    pub score_given: Option<f32>,
}

/// The user's exercise states in the given course currently sitting in one of `stages`, e.g. to
/// list what is awaiting peer/self/manual review.
pub async fn get_states_in_reviewing_stages_for_user_and_course(
    conn: &mut PgConnection,
    user_id: Uuid,
    course_id: Uuid,
    stages: &[ReviewingStage],
) -> ModelResult<Vec<UserExerciseStateWithExerciseName>> {
    let res = sqlx::query_as!(
        UserExerciseStateWithExerciseName,
        r#"
SELECT e.id AS exercise_id,
  e.name AS exercise_name,
  ues.reviewing_stage,
  ues.score_given
FROM user_exercise_states ues
  JOIN exercises e ON e.id = ues.exercise_id
WHERE ues.user_id = $1
  AND ues.course_id = $2
  AND ues.reviewing_stage = ANY($3::reviewing_stage[])
  AND ues.deleted_at IS NULL
  AND e.deleted_at IS NULL
        "#,
        user_id,
        course_id,
        stages as &[ReviewingStage],
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;

    use super::*;
    use crate::{
        chapters::NewChapter,
        exercise_slides, exercises,
        library::content_management::create_new_chapter,
        pages::{NewPage, insert_page},
        test_helper::*,
    };

    mod chapter_standing_requirements {
        use super::*;

        fn standing(score_given: f32, attempted_exercises: i32) -> UserChapterStanding {
            UserChapterStanding {
                user_id: Uuid::nil(),
                course_id: Uuid::nil(),
                course_module_id: Uuid::nil(),
                chapter_id: Uuid::nil(),
                chapter_number: 1,
                chapter_name: "Chapter".to_string(),
                opens_at: None,
                score_given,
                score_maximum: 40,
                attempted_exercises,
                total_exercises: 4,
                unlock_requirement: UnlockRequirement::Unset,
                completion_points_percentage: Some(25),
                completion_exercises_attempted_percentage: Some(50),
            }
        }

        #[test]
        fn compares_points_rounded_to_two_decimals() {
            assert!(standing(9.999, 2).meets_completion_requirements());
            assert!(!standing(9.99, 2).meets_completion_requirements());
        }

        #[test]
        fn needs_both_percentages() {
            assert!(!standing(40.0, 1).meets_completion_requirements());
            assert!(standing(10.0, 2).meets_completion_requirements());
        }

        #[test]
        fn skips_points_rule_in_chapter_without_points() {
            let mut chapter = standing(0.0, 1);
            chapter.score_maximum = 0;
            assert!(chapter.has_points_percentage(100));
            assert!(!chapter.meets_completion_requirements());
            chapter.attempted_exercises = 2;
            assert!(chapter.meets_completion_requirements());
        }

        #[test]
        fn passes_without_requirements() {
            let mut chapter = standing(0.0, 0);
            chapter.completion_points_percentage = None;
            chapter.completion_exercises_attempted_percentage = None;
            assert!(chapter.meets_completion_requirements());
        }
    }

    mod getting_single_module_course_metrics {
        use super::*;

        #[tokio::test]
        async fn works_without_any_user_exercise_states() {
            insert_data!(:tx, :user, :org, :course, instance: _instance, :course_module);
            let res = get_single_module_metrics(tx.as_mut(), course, course_module.id, user).await;
            assert!(res.is_ok())
        }
    }

    #[test]
    fn merges_course_modules_with_metrics() {
        let timestamp = Utc.with_ymd_and_hms(2022, 6, 22, 0, 0, 0).unwrap();
        let module_id = Uuid::parse_str("9e831ecc-9751-42f1-ae7e-9b2f06e523e8").unwrap();
        let course_modules = vec![
            CourseModule::new(
                module_id,
                Uuid::parse_str("3fa4bee6-7390-415e-968f-ecdc5f28330e").unwrap(),
            )
            .set_timestamps(timestamp, timestamp, None)
            .set_registration_info(None, Some(5.0), None),
        ];
        let mut course_metrics_by_course_module_id = HashMap::from([(
            module_id,
            CourseExerciseMetrics {
                course_module_id: module_id,
                total_exercises: Some(4),
                score_maximum: Some(10),
            },
        )]);
        let mut user_metrics_by_course_module_id = HashMap::from([(
            module_id,
            UserCourseMetrics {
                course_module_id: module_id,
                score_given: Some(1.0),
                attempted_exercises: Some(3),
            },
        )]);
        let mut end_questions_answered_by_course_module_id = HashMap::from([(module_id, false)]);
        let mut completions = HashMap::from([(module_id, false)]);
        let course_modules_metrics: Vec<ModuleProgressMetrics> = course_modules
            .into_iter()
            .map(|m| {
                let user_metrics = user_metrics_by_course_module_id.remove(&m.id);
                let course_metrics = course_metrics_by_course_module_id.remove(&m.id);
                let completion_attained = completions.remove(&m.id);
                let end_questions_answered =
                    end_questions_answered_by_course_module_id.remove(&m.id);
                ModuleProgressMetrics {
                    module: m,
                    user_metrics,
                    course_metrics,
                    completion_attained,
                    end_questions_answered,
                }
            })
            .collect();

        let metrics = merge_modules_with_metrics(
            course_modules_metrics,
            "Default module",
            false,
            &ChapterProgressInputs::default(),
        )
        .unwrap();
        assert_eq!(metrics.len(), 1);
        let metric = metrics.first().unwrap();
        assert_eq!(metric.attempted_exercises, Some(3));
        assert_eq!(&metric.course_module_name, "Default module");
        assert_eq!(metric.score_given, 1.0);
        assert_eq!(metric.score_maximum, Some(10));
        assert_eq!(metric.total_exercises, Some(4));
    }

    #[tokio::test]
    async fn get_user_course_progress_open_closed_chapters() {
        insert_data!(:tx, :user, :org, :course, instance: _instance, :course_module, chapter: _chapter, page: _page);
        // creating a new course inserts one empty default module.
        // there will be one empty module and one module with two chapters
        // one of which is open
        let (new_chapter, _) = create_new_chapter(
            tx.as_mut(),
            PKeyPolicy::Generate,
            &NewChapter {
                name: "best chapter 1".to_string(),
                color: None,
                course_id: course,
                chapter_number: 2,
                front_page_id: None,
                deadline: None,
                opens_at: Some(
                    DateTime::parse_from_str(
                        // chapter is not open yet
                        "2983 Apr 13 12:09:14 +0000",
                        "%Y %b %d %H:%M:%S %z",
                    )
                    .unwrap()
                    .to_utc(),
                ),
                course_module_id: Some(course_module.id),
                unlock_points_percentage_override: None,
                completion_points_percentage_override: None,
            },
            user,
            |_, _, _, _| unimplemented!(),
            |_| unimplemented!(),
        )
        .await
        .unwrap();

        // insert a page with an exercise to the not-open chapter
        let page = insert_page(
            tx.as_mut(),
            NewPage {
                exercises: vec![],
                exercise_slides: vec![],
                exercise_tasks: vec![],
                content: vec![],
                url_path: "/page1".to_string(),
                title: "title".to_string(),
                course_id: Some(course),
                exam_id: None,
                chapter_id: Some(new_chapter.id),
                front_page_of_chapter_id: Some(new_chapter.id),
                content_search_language: None,
                hidden: false,
            },
            user,
            |_, _, _, _| unimplemented!(),
            |_| unimplemented!(),
        )
        .await
        .unwrap();
        let ex = exercises::insert(
            tx.as_mut(),
            PKeyPolicy::Generate,
            course,
            "ex 1",
            page.id,
            new_chapter.id,
            1,
        )
        .await
        .unwrap();
        exercise_slides::insert(tx.as_mut(), PKeyPolicy::Generate, ex, 1)
            .await
            .unwrap();
        // another chapter
        let (new_chapter2, _) = create_new_chapter(
            tx.as_mut(),
            PKeyPolicy::Generate,
            &NewChapter {
                name: "best chapter 2".to_string(),
                color: None,
                course_id: course,
                chapter_number: 3,
                front_page_id: None,
                deadline: None,
                opens_at: Some(
                    DateTime::parse_from_str(
                        // chapter is open yet
                        "1983 Apr 13 12:09:14 +0000",
                        "%Y %b %d %H:%M:%S %z",
                    )
                    .unwrap()
                    .to_utc(),
                ),
                course_module_id: Some(course_module.id),
                unlock_points_percentage_override: None,
                completion_points_percentage_override: None,
            },
            user,
            |_, _, _, _| unimplemented!(),
            |_| unimplemented!(),
        )
        .await
        .unwrap();

        // insert a page with an exercise to the not-open chapter
        let page2 = insert_page(
            tx.as_mut(),
            NewPage {
                exercises: vec![],
                exercise_slides: vec![],
                exercise_tasks: vec![],
                content: vec![],
                url_path: "/page2".to_string(),
                title: "title".to_string(),
                course_id: Some(course),
                exam_id: None,
                chapter_id: Some(new_chapter2.id),
                front_page_of_chapter_id: Some(new_chapter2.id),
                content_search_language: None,
                hidden: false,
            },
            user,
            |_, _, _, _| unimplemented!(),
            |_| unimplemented!(),
        )
        .await
        .unwrap();
        let ex = exercises::insert(
            tx.as_mut(),
            PKeyPolicy::Generate,
            course,
            "ex 1",
            page2.id,
            new_chapter2.id,
            1,
        )
        .await
        .unwrap();
        exercise_slides::insert(tx.as_mut(), PKeyPolicy::Generate, ex, 1)
            .await
            .unwrap();

        // should list all modules and exercises
        let progress_all = get_user_course_progress(tx.as_mut(), course, user, false)
            .await
            .unwrap();
        // should only list modules with chapters and the exercises from open chapters
        let progress_open_chapters = get_user_course_progress(tx.as_mut(), course, user, true)
            .await
            .unwrap();

        assert_ne!(progress_all, progress_open_chapters);
        assert_eq!(progress_all.len(), 2);
        assert_eq!(progress_open_chapters.len(), 1);
        assert_eq!(
            progress_all[1].course_module_id,
            progress_open_chapters[0].course_module_id
        );
        assert_eq!(progress_all[1].total_exercises, Some(2));
        assert_eq!(progress_open_chapters[0].total_exercises, Some(1));
    }

    #[tokio::test]
    async fn get_user_course_progress_filter_out_closed_module() {
        insert_data!(:tx, :user, :org, :course, instance: _instance, :course_module);
        // creating a new course inserts one empty default module.
        // there will be one other module with one closed chapter only
        let (new_chapter, _) = create_new_chapter(
            tx.as_mut(),
            PKeyPolicy::Generate,
            &NewChapter {
                name: "best chapter".to_string(),
                color: None,
                course_id: course,
                chapter_number: 2,
                front_page_id: None,
                deadline: None,
                opens_at: Some(
                    DateTime::parse_from_str(
                        // chapter is not open yet
                        "2983 Apr 13 12:09:14 +0000",
                        "%Y %b %d %H:%M:%S %z",
                    )
                    .unwrap()
                    .to_utc(),
                ),
                course_module_id: Some(course_module.id),
                unlock_points_percentage_override: None,
                completion_points_percentage_override: None,
            },
            user,
            |_, _, _, _| unimplemented!(),
            |_| unimplemented!(),
        )
        .await
        .unwrap();

        // insert a page with an exercise to the not-open chapter
        let page = insert_page(
            tx.as_mut(),
            NewPage {
                exercises: vec![],
                exercise_slides: vec![],
                exercise_tasks: vec![],
                content: vec![],
                url_path: "/page2".to_string(),
                title: "title".to_string(),
                course_id: Some(course),
                exam_id: None,
                chapter_id: Some(new_chapter.id),
                front_page_of_chapter_id: Some(new_chapter.id),
                content_search_language: None,
                hidden: false,
            },
            user,
            |_, _, _, _| unimplemented!(),
            |_| unimplemented!(),
        )
        .await
        .unwrap();
        let ex = exercises::insert(
            tx.as_mut(),
            PKeyPolicy::Generate,
            course,
            "ex 1",
            page.id,
            new_chapter.id,
            1,
        )
        .await
        .unwrap();
        exercise_slides::insert(tx.as_mut(), PKeyPolicy::Generate, ex, 1)
            .await
            .unwrap();

        // should list one empty module and one module with only one chapter
        // which is closed
        let progress_all = get_user_course_progress(tx.as_mut(), course, user, false)
            .await
            .unwrap();
        // should be empty
        let progress_open_chapters_modules =
            get_user_course_progress(tx.as_mut(), course, user, true)
                .await
                .unwrap();

        assert_ne!(progress_all, progress_open_chapters_modules);
        assert_eq!(progress_all.len(), 2);
        assert_eq!(progress_open_chapters_modules.len(), 0);
        assert_eq!(progress_all[1].total_exercises, Some(1));
    }

    #[tokio::test]
    async fn has_pending_manual_reviews_in_chapter_reflects_review_state() {
        insert_data!(
            :tx,
            :user,
            :org,
            :course,
            instance: _instance,
            :course_module,
            chapter: chapter_id,
            page: _page_id,
            exercise: exercise_id,
            slide: _exercise_slide_id,
            task: _exercise_task_id
        );

        exercises::update_teacher_reviews_answer_after_locking(tx.as_mut(), exercise_id, true)
            .await
            .unwrap();
        get_or_create_user_exercise_state(tx.as_mut(), user, exercise_id, Some(course), None)
            .await
            .unwrap();

        update_reviewing_stage(
            tx.as_mut(),
            user,
            CourseOrExamId::Course(course),
            exercise_id,
            ReviewingStage::WaitingForManualGrading,
        )
        .await
        .unwrap();

        let has_pending = has_pending_manual_reviews_in_chapter(tx.as_mut(), user, chapter_id)
            .await
            .unwrap();
        assert!(has_pending);

        update_reviewing_stage(
            tx.as_mut(),
            user,
            CourseOrExamId::Course(course),
            exercise_id,
            ReviewingStage::ReviewedAndLocked,
        )
        .await
        .unwrap();

        let has_pending = has_pending_manual_reviews_in_chapter(tx.as_mut(), user, chapter_id)
            .await
            .unwrap();
        assert!(!has_pending);
    }

    #[tokio::test]
    async fn has_pending_manual_reviews_in_chapter_counts_self_review_manual_flows() {
        insert_data!(
            :tx,
            :user,
            :org,
            :course,
            instance: _instance,
            :course_module,
            chapter: chapter_id,
            page: _page_id,
            exercise: exercise_id,
            slide: _exercise_slide_id,
            task: _exercise_task_id
        );

        exercises::set_exercise_to_use_exercise_specific_peer_or_self_review_config(
            tx.as_mut(),
            exercise_id,
            false,
            true,
            false,
        )
        .await
        .unwrap();
        get_or_create_user_exercise_state(tx.as_mut(), user, exercise_id, Some(course), None)
            .await
            .unwrap();

        update_reviewing_stage(
            tx.as_mut(),
            user,
            CourseOrExamId::Course(course),
            exercise_id,
            ReviewingStage::WaitingForManualGrading,
        )
        .await
        .unwrap();

        let has_pending = has_pending_manual_reviews_in_chapter(tx.as_mut(), user, chapter_id)
            .await
            .unwrap();
        assert!(has_pending);
    }

    #[tokio::test]
    async fn pending_review_counts_only_answers_waiting_for_others() {
        insert_data!(
            :tx,
            :user,
            :org,
            :course,
            instance: _instance,
            :course_module,
            chapter: chapter_id,
            page: _page_id,
            exercise: exercise_id
        );
        get_or_create_user_exercise_state(tx.as_mut(), user, exercise_id, Some(course), None)
            .await
            .unwrap();

        for (stage, expected) in [
            (ReviewingStage::PeerReview, None),
            (ReviewingStage::SelfReview, None),
            (ReviewingStage::WaitingForPeerReviews, Some(1)),
            (ReviewingStage::WaitingForManualGrading, Some(1)),
        ] {
            update_reviewing_stage(
                tx.as_mut(),
                user,
                CourseOrExamId::Course(course),
                exercise_id,
                stage,
            )
            .await
            .unwrap();
            let counts = count_pending_reviews_by_chapter(tx.as_mut(), user, course)
                .await
                .unwrap();
            assert_eq!(counts.get(&chapter_id).copied(), expected, "{stage:?}");
        }
    }
}
