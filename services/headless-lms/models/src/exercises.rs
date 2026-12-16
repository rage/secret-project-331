use derive_more::Display;
use futures::future::BoxFuture;
use itertools::Itertools;
use tracing::info;
use url::Url;
use utoipa::ToSchema;

use crate::{
    course_module_completions, course_modules, exams, exercise_reset_logs,
    exercise_service_info::ExerciseServiceInfoApi,
    exercise_slide_submissions::{
        ExerciseSlideSubmission, get_exercise_slide_submission_counts_for_exercise_user,
    },
    exercise_slides::{self, CourseMaterialExerciseSlide},
    exercise_tasks,
    library::progressing,
    peer_or_self_review_configs::CourseMaterialPeerOrSelfReviewConfig,
    peer_or_self_review_question_submissions::PeerOrSelfReviewQuestionSubmission,
    peer_or_self_review_questions::PeerOrSelfReviewQuestion,
    peer_or_self_review_submissions::PeerOrSelfReviewSubmissionWithSubmissionOwner,
    peer_review_queue_entries::PeerReviewQueueEntry,
    prelude::*,
    teacher_grading_decisions::{TeacherDecisionType, TeacherGradingDecision},
    user_chapter_locking_statuses,
    user_course_exercise_service_variables::UserCourseExerciseServiceVariable,
    user_course_settings,
    user_exercise_states::{self, ReviewingStage, UserExerciseState},
};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]

pub struct Exercise {
    pub id: Uuid,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub name: String,
    pub course_id: Option<Uuid>,
    pub exam_id: Option<Uuid>,
    pub page_id: Uuid,
    pub chapter_id: Option<Uuid>,
    pub deadline: Option<DateTime<Utc>>,
    pub deleted_at: Option<DateTime<Utc>>,
    pub score_maximum: i32,
    pub order_number: i32,
    pub copied_from: Option<Uuid>,
    pub max_tries_per_slide: Option<i32>,
    pub limit_number_of_tries: bool,
    pub needs_peer_review: bool,
    pub needs_self_review: bool,
    pub use_course_default_peer_or_self_review_config: bool,
    pub exercise_language_group_id: Option<Uuid>,
    pub teacher_reviews_answer_after_locking: bool,
}

/// Whether a score is full points on an exercise worth `score_maximum`, tolerating float rounding.
pub fn is_full_points(score_given: f32, score_maximum: i32) -> bool {
    score_given >= score_maximum as f32 || (score_given - score_maximum as f32).abs() < 0.0001
}

impl Exercise {
    pub fn get_course_id(&self) -> ModelResult<Uuid> {
        self.course_id.ok_or_else(|| {
            ModelError::new(
                ModelErrorType::Generic,
                "Exercise is not related to a course.".to_string(),
                None,
            )
        })
    }

    /// The per-slide try limit, or `None` when the exercise does not limit tries.
    pub fn try_limit(&self) -> Option<i64> {
        self.limit_number_of_tries
            .then_some(self.max_tries_per_slide)
            .flatten()
            .map(i64::from)
    }

    /// The deadline submissions are refused from: the exercise's own deadline takes precedence
    /// over its chapter's.
    pub fn effective_deadline(
        &self,
        chapter_deadline: Option<DateTime<Utc>>,
    ) -> Option<DateTime<Utc>> {
        self.deadline.or(chapter_deadline)
    }
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone)]

pub struct ExerciseGradingStatus {
    pub exercise_id: Uuid,
    pub exercise_name: String,
    pub score_maximum: i32,
    pub score_given: Option<f32>,
    pub teacher_decision: Option<TeacherDecisionType>,
    pub submission_id: Uuid,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]

pub struct ExerciseStatusSummaryForUser {
    pub exercise: Exercise,
    pub user_exercise_state: Option<UserExerciseState>,
    pub exercise_slide_submissions: Vec<ExerciseSlideSubmission>,
    pub given_peer_or_self_review_submissions: Vec<PeerOrSelfReviewSubmissionWithSubmissionOwner>,
    pub given_peer_or_self_review_question_submissions: Vec<PeerOrSelfReviewQuestionSubmission>,
    pub received_peer_or_self_review_submissions:
        Vec<PeerOrSelfReviewSubmissionWithSubmissionOwner>,
    pub received_peer_or_self_review_question_submissions: Vec<PeerOrSelfReviewQuestionSubmission>,
    pub peer_review_queue_entry: Option<PeerReviewQueueEntry>,
    pub teacher_grading_decision: Option<TeacherGradingDecision>,
    pub peer_or_self_review_questions: Vec<PeerOrSelfReviewQuestion>,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]

pub struct CourseMaterialExercise {
    pub exercise: Exercise,
    pub can_post_submission: bool,
    pub current_exercise_slide: CourseMaterialExerciseSlide,
    /// None for logged out users.
    pub exercise_status: Option<ExerciseStatus>,
    pub exercise_slide_submission_counts: HashMap<Uuid, i64>,
    pub peer_or_self_review_config: Option<CourseMaterialPeerOrSelfReviewConfig>,
    pub previous_exercise_slide_submission: Option<ExerciseSlideSubmission>,
    pub user_course_instance_exercise_service_variables: Vec<UserCourseExerciseServiceVariable>,
    pub should_show_reset_message: Option<String>,
    /// The latest non-FullPoints grading decision addressed to the student, unless the teacher marked it hidden.
    pub teacher_grading_decision: Option<CourseMaterialTeacherGradingDecision>,
}

/// What the student is told about a teacher's grading decision.
///
/// The decision type is included so the material can explain the decision in the student's own
/// language; the justification is whatever the teacher wrote on top of that, if anything.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct CourseMaterialTeacherGradingDecision {
    pub teacher_decision: TeacherDecisionType,
    pub justification: Option<String>,
}

impl CourseMaterialExercise {
    pub fn clear_grading_information(&mut self) {
        self.exercise_status = None;
        self.teacher_grading_decision = None;
        self.current_exercise_slide
            .exercise_tasks
            .iter_mut()
            .for_each(|task| {
                task.model_solution_spec = None;
                task.previous_submission_grading = None;
            });
    }

    pub fn clear_model_solution_specs(&mut self) {
        self.current_exercise_slide
            .exercise_tasks
            .iter_mut()
            .for_each(|task| {
                task.model_solution_spec = None;
            });
    }
}

/**
Indicates what is the user's completion status for a exercise.

As close as possible to LTI's activity progress for compatibility: <https://www.imsglobal.org/spec/lti-ags/v2p0#activityprogress>.
*/
#[derive(
    Debug,
    Serialize,
    Deserialize,
    PartialEq,
    Eq,
    Clone,
    Copy,
    Default,
    Display,
    sqlx::Type,
    ToSchema,
)]
#[sqlx(type_name = "activity_progress", rename_all = "kebab-case")]
pub enum ActivityProgress {
    /// The user has not started the activity, or the activity has been reset for that student.
    #[default]
    Initialized,
    /// The activity associated with the exercise has been started by the user to which the result relates.
    Started,
    /// The activity is being drafted and is available for comment.
    InProgress,
    /// The activity has been submitted at least once by the user but the user is still able make further submissions.
    Submitted,
    /// The user has completed the activity associated with the exercise.
    Completed,
}

/**

Tells what's the status of the grading progress for a user and exercise.

As close as possible LTI's grading progress for compatibility: <https://www.imsglobal.org/spec/lti-ags/v2p0#gradingprogress>
*/
#[derive(
    Clone,
    Copy,
    Debug,
    Deserialize,
    Eq,
    Serialize,
    Ord,
    PartialEq,
    PartialOrd,
    Display,
    sqlx::Type,
    ToSchema,
)]
#[sqlx(type_name = "grading_progress", rename_all = "kebab-case")]
pub enum GradingProgress {
    /// The grading could not complete.
    Failed,
    /// There is no grading process occurring; for example, the student has not yet made any submission.
    NotReady,
    /// Final Grade is pending, and it does require human intervention; if a Score value is present, it indicates the current value is partial and may be updated during the manual grading.
    PendingManual,
    /// Final Grade is pending, but does not require manual intervention; if a Score value is present, it indicates the current value is partial and may be updated.
    Pending,
    /// The grading process is completed; the score value, if any, represents the current Final Grade;
    FullyGraded,
}

impl GradingProgress {
    pub fn is_complete(self) -> bool {
        self == Self::FullyGraded || self == Self::Failed
    }
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]

pub struct ExerciseStatus {
    // None when grading has not completed yet. Max score can be found from the associated exercise.
    pub score_given: Option<f32>,
    pub activity_progress: ActivityProgress,
    pub grading_progress: GradingProgress,
    pub reviewing_stage: ReviewingStage,
}

/// How many exercises of the course with peer or self reviews use its default review config.
pub async fn count_using_course_default_review_config(
    conn: &mut PgConnection,
    course_id: Uuid,
) -> ModelResult<i64> {
    let count = sqlx::query_scalar!(
        r#"
SELECT COUNT(*) AS "count!"
FROM exercises
WHERE course_id = $1
  AND use_course_default_peer_or_self_review_config
  AND (
    needs_peer_review
    OR needs_self_review
  )
  AND deleted_at IS NULL
        "#,
        course_id
    )
    .fetch_one(conn)
    .await?;
    Ok(count)
}

#[allow(clippy::too_many_arguments)]
pub async fn insert(
    conn: &mut PgConnection,
    pkey_policy: PKeyPolicy<Uuid>,
    course_id: Uuid,
    name: &str,
    page_id: Uuid,
    chapter_id: Uuid,
    order_number: i32,
) -> ModelResult<Uuid> {
    let course = crate::courses::get_course(conn, course_id).await?;
    let exercise_language_group_id = crate::exercise_language_groups::insert(
        conn,
        PKeyPolicy::Generate,
        course.course_language_group_id,
    )
    .await?;

    let res = sqlx::query!(
        "
INSERT INTO exercises (
    id,
    course_id,
    name,
    page_id,
    chapter_id,
    order_number,
    exercise_language_group_id
  )
VALUES ($1, $2, $3, $4, $5, $6, $7)
RETURNING *
        ",
        pkey_policy.into_uuid(),
        course_id,
        name,
        page_id,
        chapter_id,
        order_number,
        exercise_language_group_id,
    )
    .fetch_one(conn)
    .await?;
    Ok(res.id)
}

pub async fn get_by_id(conn: &mut PgConnection, id: Uuid) -> ModelResult<Exercise> {
    let exercise = sqlx::query_as!(
        Exercise,
        "
SELECT *
FROM exercises
WHERE id = $1
",
        id
    )
    .fetch_one(conn)
    .await?;
    Ok(exercise)
}

pub async fn get_non_deleted_by_id(conn: &mut PgConnection, id: Uuid) -> ModelResult<Exercise> {
    let exercise = sqlx::query_as!(
        Exercise,
        "
SELECT *
FROM exercises
WHERE id = $1
  AND deleted_at IS NULL
",
        id
    )
    .fetch_one(conn)
    .await?;
    Ok(exercise)
}

pub async fn get_non_deleted_by_ids(
    conn: &mut PgConnection,
    ids: &[Uuid],
) -> ModelResult<Vec<Exercise>> {
    let exercises = sqlx::query_as!(
        Exercise,
        "
SELECT *
FROM exercises
WHERE id = ANY($1)
  AND deleted_at IS NULL
",
        ids
    )
    .fetch_all(conn)
    .await?;
    Ok(exercises)
}

pub async fn get_exercise_by_id(conn: &mut PgConnection, id: Uuid) -> ModelResult<Exercise> {
    let exercise = sqlx::query_as!(Exercise, "SELECT * FROM exercises WHERE id = $1;", id)
        .fetch_one(conn)
        .await?;
    Ok(exercise)
}

pub async fn get_exercises_by_course_id(
    conn: &mut PgConnection,
    course_id: Uuid,
) -> ModelResult<Vec<Exercise>> {
    let exercises = sqlx::query_as!(
        Exercise,
        r#"
SELECT *
FROM exercises
WHERE course_id = $1
  AND deleted_at IS NULL
"#,
        course_id
    )
    .fetch_all(&mut *conn)
    .await?;
    Ok(exercises)
}

/// The course's exercises among `ids`, skipping deleted ones and other courses' exercises.
pub async fn get_course_exercises_by_ids(
    conn: &mut PgConnection,
    course_id: Uuid,
    ids: &[Uuid],
) -> ModelResult<Vec<Exercise>> {
    let exercises = sqlx::query_as!(
        Exercise,
        r#"
SELECT *
FROM exercises
WHERE course_id = $1
  AND id = ANY($2)
  AND deleted_at IS NULL
"#,
        course_id,
        ids
    )
    .fetch_all(&mut *conn)
    .await?;
    Ok(exercises)
}

pub async fn get_exercise_submissions_and_status_by_course_instance_id(
    conn: &mut PgConnection,
    course_instance_id: Uuid,
    user_id: Uuid,
) -> ModelResult<Vec<ExerciseGradingStatus>> {
    let exercises = sqlx::query_as!(
        ExerciseGradingStatus,
        r#"
        SELECT
        e.id as exercise_id,
        e.name as exercise_name,
        e.score_maximum,
        ues.score_given,
        tgd.teacher_decision,
        ess.id as submission_id,
        ess.updated_at
        FROM exercises e
        LEFT JOIN user_exercise_states ues on e.id = ues.exercise_id
        LEFT JOIN teacher_grading_decisions tgd on tgd.user_exercise_state_id = ues.id
        LEFT JOIN exercise_slide_submissions ess on e.id = ess.exercise_id
        WHERE e.course_id = (
            SELECT course_id
            FROM course_instances
            WHERE id = $1
          )
          AND e.deleted_at IS NULL
          AND ess.user_id = $2
          AND ues.user_id = $2
        ORDER BY e.order_number ASC;
"#,
        course_instance_id,
        user_id
    )
    .fetch_all(conn)
    .await?;
    Ok(exercises)
}

pub async fn get_exercises_by_chapter_id(
    conn: &mut PgConnection,
    chapter_id: Uuid,
) -> ModelResult<Vec<Exercise>> {
    let exercises = sqlx::query_as!(
        Exercise,
        r#"
SELECT *
FROM exercises
WHERE chapter_id = $1
  AND deleted_at IS NULL
"#,
        chapter_id
    )
    .fetch_all(&mut *conn)
    .await?;
    Ok(exercises)
}

pub async fn get_exercises_by_chapter_ids(
    conn: &mut PgConnection,
    chapter_ids: &[Uuid],
) -> ModelResult<Vec<Exercise>> {
    if chapter_ids.is_empty() {
        return Ok(Vec::new());
    }
    let exercises = sqlx::query_as!(
        Exercise,
        r#"
SELECT *
FROM exercises
WHERE chapter_id = ANY($1)
  AND deleted_at IS NULL
"#,
        chapter_ids as &[Uuid]
    )
    .fetch_all(&mut *conn)
    .await?;
    Ok(exercises)
}

/// The undeleted exercises on the pages.
pub async fn get_exercises_by_page_ids(
    conn: &mut PgConnection,
    page_ids: &[Uuid],
) -> ModelResult<Vec<Exercise>> {
    let exercises = sqlx::query_as!(
        Exercise,
        r#"
SELECT *
  FROM exercises
WHERE page_id = ANY($1)
  AND deleted_at IS NULL;
"#,
        page_ids,
    )
    .fetch_all(&mut *conn)
    .await?;
    Ok(exercises)
}

pub async fn get_exercises_by_exam_id(
    conn: &mut PgConnection,
    exam_id: Uuid,
) -> ModelResult<Vec<Exercise>> {
    let exercises = sqlx::query_as!(
        Exercise,
        r#"
SELECT *
FROM exercises
WHERE exam_id = $1
  AND deleted_at IS NULL
"#,
        exam_id,
    )
    .fetch_all(&mut *conn)
    .await?;
    Ok(exercises)
}

/// Turns a course exercise into an exam exercise, since [`insert`] creates only course exercises.
///
/// Nothing in production moves an exercise into an exam; this exists for tests, and is not
/// `#[cfg(test)]` because `bin/sqlx-prepare` caches only the library's queries.
pub async fn move_to_exam_for_tests(
    conn: &mut PgConnection,
    exercise_id: Uuid,
    exam_id: Uuid,
) -> ModelResult<()> {
    sqlx::query!(
        "
UPDATE exercises
SET course_id = NULL,
  exam_id = $2
WHERE id = $1
  AND deleted_at IS NULL
",
        exercise_id,
        exam_id
    )
    .execute(conn)
    .await?;
    Ok(())
}

pub async fn get_course_or_exam_id(
    conn: &mut PgConnection,
    id: Uuid,
) -> ModelResult<CourseOrExamId> {
    let res = sqlx::query!(
        "
SELECT course_id,
  exam_id
FROM exercises
WHERE id = $1
",
        id
    )
    .fetch_one(conn)
    .await?;
    CourseOrExamId::from_course_and_exam_ids(res.course_id, res.exam_id)
}

pub async fn get_course_material_exercise(
    conn: &mut PgConnection,
    user_id: Option<Uuid>,
    exercise_id: Uuid,
    fetch_service_info: impl Fn(Url) -> BoxFuture<'static, ModelResult<ExerciseServiceInfoApi>>,
    file_store: &dyn FileStore,
    app_conf: &ApplicationConfiguration,
) -> ModelResult<CourseMaterialExercise> {
    let mut exercise = get_by_id(conn, exercise_id).await?;
    if exercise.deadline.is_none()
        && let Some(chapter_id) = exercise.chapter_id
    {
        let chapter = crate::chapters::get_chapter(conn, chapter_id).await?;
        exercise.deadline = exercise.effective_deadline(chapter.deadline);
    }
    let (current_exercise_slide, instance_or_exam_id) = get_or_select_exercise_slide(
        &mut *conn,
        user_id,
        &exercise,
        fetch_service_info,
        file_store,
        app_conf,
    )
    .await?;
    info!(
        "Current exercise slide id: {:#?}",
        current_exercise_slide.id
    );

    let user_exercise_state = match (user_id, instance_or_exam_id) {
        (Some(user_id), Some(course_or_exam_id)) => {
            user_exercise_states::get_user_exercise_state_if_exists(
                conn,
                user_id,
                exercise.id,
                course_or_exam_id,
            )
            .await?
        }
        _ => None,
    };

    let teacher_grading_decision = if let Some(user_id) = user_id {
        let decision = crate::teacher_grading_decisions::try_to_get_latest_grading_decision_still_addressed_to_student(
            &mut *conn, user_id, exercise.id,
        )
        .await?;
        decision.and_then(|d| {
            if d.teacher_decision != TeacherDecisionType::FullPoints && d.hidden != Some(true) {
                Some(CourseMaterialTeacherGradingDecision {
                    teacher_decision: d.teacher_decision,
                    justification: d.justification,
                })
            } else {
                None
            }
        })
    } else {
        None
    };

    let exercise_slide_submission_counts = if let Some(user_id) = user_id {
        if let Some(cioreid) = instance_or_exam_id {
            get_exercise_slide_submission_counts_for_exercise_user(
                &mut *conn,
                exercise_id,
                cioreid,
                user_id,
            )
            .await?
        } else {
            HashMap::new()
        }
    } else {
        HashMap::new()
    };

    let can_post_submission = determine_can_post_submission(
        &mut *conn,
        user_id,
        &exercise,
        &user_exercise_state,
        &exercise_slide_submission_counts,
    )
    .await?;

    let previous_exercise_slide_submission = match user_id {
        Some(user_id) => {
            crate::exercise_slide_submissions::try_to_get_users_latest_exercise_slide_submission(
                conn,
                current_exercise_slide.id,
                user_id,
            )
            .await?
        }
        _ => None,
    };

    let exercise_status = user_exercise_state.map(|user_exercise_state| ExerciseStatus {
        score_given: user_exercise_state.score_given,
        activity_progress: user_exercise_state.activity_progress,
        grading_progress: user_exercise_state.grading_progress,
        reviewing_stage: user_exercise_state.reviewing_stage,
    });

    let peer_or_self_review_config = if let Some(course_id) = exercise.course_id {
        if exercise.needs_peer_review || exercise.needs_self_review {
            let prc = crate::peer_or_self_review_configs::get_by_exercise_or_course_id(
                conn, &exercise, course_id,
            )
            .await
            .optional()?;
            prc.map(|prc| CourseMaterialPeerOrSelfReviewConfig {
                id: prc.id,
                course_id: prc.course_id,
                exercise_id: prc.exercise_id,
                peer_reviews_to_give: prc.peer_reviews_to_give,
                peer_reviews_to_receive: prc.peer_reviews_to_receive,
            })
        } else {
            None
        }
    } else {
        None
    };

    let user_course_instance_exercise_service_variables = match (user_id, instance_or_exam_id) {
        (Some(user_id), Some(course_or_exam_id)) => {
            Some(crate::user_course_exercise_service_variables::get_all_variables_for_user_and_course_or_exam(conn, user_id, course_or_exam_id).await?)
        }
        _ => None,
    }.unwrap_or_default();

    let should_show_reset_message = if let Some(user_id) = user_id {
        crate::exercise_reset_logs::user_should_see_reset_message_for_exercise(
            conn,
            user_id,
            exercise_id,
        )
        .await?
    } else {
        None
    };

    Ok(CourseMaterialExercise {
        exercise,
        can_post_submission,
        current_exercise_slide,
        exercise_status,
        exercise_slide_submission_counts,
        peer_or_self_review_config,
        user_course_instance_exercise_service_variables,
        previous_exercise_slide_submission,
        should_show_reset_message,
        teacher_grading_decision,
    })
}

async fn determine_can_post_submission(
    conn: &mut PgConnection,
    user_id: Option<Uuid>,
    exercise: &Exercise,
    user_exercise_state: &Option<UserExerciseState>,
    exercise_slide_submission_counts: &HashMap<Uuid, i64>,
) -> Result<bool, ModelError> {
    if let Some(user_exercise_state) = user_exercise_state {
        // Once the user has started peer review or self review, they cannot no longer answer the exercise because they have already seen a model solution in the review instructions and they have seen submissions from other users.
        if !user_exercise_state.reviewing_stage.accepts_submissions() {
            return Ok(false);
        }
    }

    let Some(user_id) = user_id else {
        return Ok(false);
    };
    if let Some(exam_id) = exercise.exam_id {
        return exams::verify_exam_submission_can_be_made(conn, exam_id, user_id).await;
    }
    if let (Some(max_tries), Some(slide_id)) = (
        exercise.try_limit(),
        user_exercise_state
            .as_ref()
            .and_then(|state| state.selected_exercise_slide_id),
    ) {
        let used = exercise_slide_submission_counts
            .get(&slide_id)
            .copied()
            .unwrap_or(0);
        if used >= max_tries {
            return Ok(false);
        }
    }
    Ok(true)
}

pub async fn get_or_select_exercise_slide(
    conn: &mut PgConnection,
    user_id: Option<Uuid>,
    exercise: &Exercise,
    fetch_service_info: impl Fn(Url) -> BoxFuture<'static, ModelResult<ExerciseServiceInfoApi>>,
    file_store: &dyn FileStore,
    app_conf: &ApplicationConfiguration,
) -> ModelResult<(CourseMaterialExerciseSlide, Option<CourseOrExamId>)> {
    match (user_id, exercise.course_id, exercise.exam_id) {
        (None, ..) => {
            // No signed in user. Show random exercise without model solution.
            let random_slide =
                exercise_slides::get_random_exercise_slide_for_exercise(conn, exercise.id).await?;
            let random_slide_tasks = exercise_tasks::get_course_material_exercise_tasks(
                conn,
                random_slide.id,
                None,
                fetch_service_info,
                file_store,
                app_conf,
            )
            .await?;
            Ok((
                CourseMaterialExerciseSlide {
                    id: random_slide.id,
                    exercise_tasks: random_slide_tasks,
                },
                None,
            ))
        }
        (Some(user_id), Some(course_id), None) => {
            // signed in, course exercise
            let user_course_settings = user_course_settings::get_user_course_settings_by_course_id(
                conn, user_id, course_id,
            )
            .await?;
            match user_course_settings {
                Some(settings) if settings.current_course_id == course_id => {
                    // User is enrolled on an instance of the given course.
                    let course_or_exam_id: CourseOrExamId = exercise.try_into()?;
                    let tasks =
                        exercise_tasks::get_or_select_user_exercise_slide_for_course_or_exam(
                            conn,
                            user_id,
                            exercise.id,
                            course_or_exam_id,
                            fetch_service_info,
                            file_store,
                            app_conf,
                        )
                        .await?;
                    Ok((tasks, Some(CourseOrExamId::Course(course_id))))
                }
                Some(_) => {
                    // User is enrolled on a different language version of the course. Show exercise
                    // slide based on their latest enrollment or a random one.
                    let exercise_tasks =
                        exercise_tasks::get_existing_users_exercise_slide_for_course(
                            conn,
                            user_id,
                            exercise.id,
                            course_id,
                            &fetch_service_info,
                            file_store,
                            app_conf,
                        )
                        .await?;
                    if let Some(exercise_tasks) = exercise_tasks {
                        Ok((exercise_tasks, Some(CourseOrExamId::Course(course_id))))
                    } else {
                        // no exercise task has been chosen for the user
                        let random_slide = exercise_slides::get_random_exercise_slide_for_exercise(
                            conn,
                            exercise.id,
                        )
                        .await?;
                        let random_tasks = exercise_tasks::get_course_material_exercise_tasks(
                            conn,
                            random_slide.id,
                            Some(user_id),
                            &fetch_service_info,
                            file_store,
                            app_conf,
                        )
                        .await?;

                        Ok((
                            CourseMaterialExerciseSlide {
                                id: random_slide.id,
                                exercise_tasks: random_tasks,
                            },
                            None,
                        ))
                    }
                }
                None => {
                    // User is not enrolled on any course version. This is not a valid scenario because
                    // tasks are based on a specific instance.
                    Err(ModelError::new(
                        ModelErrorType::PreconditionFailed,
                        "User must be enrolled to the course".to_string(),
                        None,
                    ))
                }
            }
        }
        (Some(user_id), _, Some(exam_id)) => {
            info!("selecting exam task");
            // signed in, exam exercise
            let tasks = exercise_tasks::get_or_select_user_exercise_slide_for_course_or_exam(
                conn,
                user_id,
                exercise.id,
                CourseOrExamId::Exam(exam_id),
                fetch_service_info,
                file_store,
                app_conf,
            )
            .await?;
            info!("selecting exam task {:#?}", tasks);
            Ok((tasks, Some(CourseOrExamId::Exam(exam_id))))
        }
        (Some(_), ..) => Err(ModelError::new(
            ModelErrorType::Generic,
            "The selected exercise is not attached to any course or exam".to_string(),
            None,
        )),
    }
}

pub async fn delete_exercises_by_page_id(
    conn: &mut PgConnection,
    page_id: Uuid,
) -> ModelResult<Vec<Uuid>> {
    let deleted_ids = sqlx::query!(
        "
UPDATE exercises
SET deleted_at = now()
WHERE page_id = $1
AND deleted_at IS NULL
RETURNING *;
        ",
        page_id
    )
    .fetch_all(conn)
    .await?
    .into_iter()
    .map(|x| x.id)
    .collect();
    Ok(deleted_ids)
}

pub async fn update_teacher_reviews_answer_after_locking(
    conn: &mut PgConnection,
    exercise_id: Uuid,
    teacher_reviews_answer_after_locking: bool,
) -> ModelResult<Exercise> {
    let exercise = sqlx::query_as!(
        Exercise,
        r#"
UPDATE exercises
SET teacher_reviews_answer_after_locking = $2
WHERE id = $1
  AND deleted_at IS NULL
RETURNING *
        "#,
        exercise_id,
        teacher_reviews_answer_after_locking
    )
    .fetch_one(conn)
    .await?;

    Ok(exercise)
}

pub async fn set_exercise_to_use_exercise_specific_peer_or_self_review_config(
    conn: &mut PgConnection,
    exercise_id: Uuid,
    needs_peer_review: bool,
    needs_self_review: bool,
    use_course_default_peer_or_self_review_config: bool,
) -> ModelResult<Uuid> {
    let id = sqlx::query!(
        "
UPDATE exercises
SET use_course_default_peer_or_self_review_config = $1,
  needs_peer_review = $2,
  needs_self_review = $3
WHERE id = $4
RETURNING *;
        ",
        use_course_default_peer_or_self_review_config,
        needs_peer_review,
        needs_self_review,
        exercise_id
    )
    .fetch_one(conn)
    .await?;

    Ok(id.id)
}

pub async fn get_all_exercise_statuses_by_user_id_and_course_id(
    conn: &mut PgConnection,
    course_id: Uuid,
    user_id: Uuid,
) -> ModelResult<Vec<ExerciseStatusSummaryForUser>> {
    let course_or_exam_id = CourseOrExamId::Course(course_id);
    // Load all the data for this user from all the exercises to memory, and group most of them to HashMaps by exercise id
    let exercises = crate::exercises::get_exercises_by_course_id(&mut *conn, course_id).await?;
    let mut user_exercise_states =
        crate::user_exercise_states::get_all_for_user_and_course_or_exam(
            &mut *conn,
            user_id,
            course_or_exam_id,
        )
        .await?
        .into_iter()
        .map(|ues| (ues.exercise_id, ues))
        .collect::<HashMap<_, _>>();
    let mut exercise_slide_submissions =
        crate::exercise_slide_submissions::get_users_all_submissions_for_course_or_exam(
            &mut *conn,
            user_id,
            course_or_exam_id,
        )
        .await?
        .into_iter()
        .into_group_map_by(|o| o.exercise_id);
    let mut given_peer_or_self_review_submissions = crate::peer_or_self_review_submissions::get_all_given_peer_or_self_review_submissions_for_user_and_course(&mut *conn, user_id, course_id).await?.into_iter()
        .into_group_map_by(|o| o.exercise_id);
    let given_submission_ids: Vec<Uuid> = given_peer_or_self_review_submissions
        .values()
        .flatten()
        .map(|prs| prs.exercise_slide_submission_id)
        .collect();
    let submission_owner_user_ids =
        crate::exercise_slide_submissions::get_user_ids_by_submission_ids(
            &mut *conn,
            &given_submission_ids,
        )
        .await?;
    let mut received_peer_or_self_review_submissions = crate::peer_or_self_review_submissions::get_all_received_peer_or_self_review_submissions_for_user_and_course(&mut *conn, user_id, course_id).await?.into_iter()
        .into_group_map_by(|o| o.exercise_id);
    let given_peer_or_self_review_submission_ids = given_peer_or_self_review_submissions
        .values()
        .flatten()
        .map(|x| x.id)
        .collect::<Vec<_>>();
    let mut given_peer_or_self_review_question_submissions = crate::peer_or_self_review_question_submissions::get_question_submissions_from_from_peer_or_self_review_submission_ids(&mut *conn, &given_peer_or_self_review_submission_ids).await?
        .into_iter()
        .into_group_map_by(|o| {
            let peer_review_submission = given_peer_or_self_review_submissions.clone().into_iter()
                .find(|(_exercise_id, prs)| prs.iter().any(|p| p.id == o.peer_or_self_review_submission_id))
                .unwrap_or_else(|| (Uuid::nil(), vec![]));
            peer_review_submission.0
    });
    let received_peer_or_self_review_submission_ids = received_peer_or_self_review_submissions
        .values()
        .flatten()
        .map(|x| x.id)
        .collect::<Vec<_>>();
    let mut received_peer_or_self_review_question_submissions = crate::peer_or_self_review_question_submissions::get_question_submissions_from_from_peer_or_self_review_submission_ids(&mut *conn, &received_peer_or_self_review_submission_ids).await?.into_iter()
    .into_group_map_by(|o| {
        let peer_review_submission = received_peer_or_self_review_submissions.clone().into_iter()
            .find(|(_exercise_id, prs)| prs.iter().any(|p| p.id == o.peer_or_self_review_submission_id))
            .unwrap_or_else(|| (Uuid::nil(), vec![]));
        peer_review_submission.0
    });
    let mut peer_review_queue_entries =
        crate::peer_review_queue_entries::get_all_by_user_and_course_id(
            &mut *conn, user_id, course_id,
        )
        .await?
        .into_iter()
        .map(|x| (x.exercise_id, x))
        .collect::<HashMap<_, _>>();
    let mut teacher_grading_decisions = crate::teacher_grading_decisions::get_all_latest_grading_decisions_by_user_id_and_course_id(&mut *conn, user_id, course_id).await?.into_iter()
    .filter_map(|tgd| {
        let user_exercise_state = user_exercise_states.clone().into_iter()
            .find(|(_exercise_id, ues)|  ues.id == tgd.user_exercise_state_id)?;
        Some((user_exercise_state.0, tgd))
    }).collect::<HashMap<_, _>>();
    let all_peer_or_self_review_question_ids = given_peer_or_self_review_question_submissions
        .iter()
        .chain(received_peer_or_self_review_question_submissions.iter())
        .flat_map(|(_exercise_id, prqs)| prqs.iter().map(|p| p.peer_or_self_review_question_id))
        .collect::<Vec<_>>();
    let all_peer_or_self_review_questions = crate::peer_or_self_review_questions::get_by_ids(
        &mut *conn,
        &all_peer_or_self_review_question_ids,
    )
    .await?;

    // Map all the data for all the exercises to be summaries of the data for each exercise.
    //
    // Since all data is in hashmaps grouped by exercise id, and we iterate though every
    // exercise id exactly once, we can just remove the data for the exercise from the
    // hashmaps and avoid extra copying.
    let res = exercises
        .into_iter()
        .map(|exercise| {
            let user_exercise_state = user_exercise_states.remove(&exercise.id);
            let exercise_slide_submissions = exercise_slide_submissions
                .remove(&exercise.id)
                .unwrap_or_default();
            let given_peer_or_self_review_submissions = given_peer_or_self_review_submissions
                .remove(&exercise.id)
                .unwrap_or_default()
                .into_iter()
                .map(|prs| {
                    let submission_owner_user_id = submission_owner_user_ids
                        .get(&prs.exercise_slide_submission_id)
                        .copied();
                    PeerOrSelfReviewSubmissionWithSubmissionOwner {
                        submission: prs,
                        submission_owner_user_id,
                    }
                })
                .collect();
            let received_peer_or_self_review_submissions = received_peer_or_self_review_submissions
                .remove(&exercise.id)
                .unwrap_or_default()
                .into_iter()
                .map(|prs| PeerOrSelfReviewSubmissionWithSubmissionOwner {
                    submission: prs,
                    submission_owner_user_id: None,
                })
                .collect();
            let given_peer_or_self_review_question_submissions =
                given_peer_or_self_review_question_submissions
                    .remove(&exercise.id)
                    .unwrap_or_default();
            let received_peer_or_self_review_question_submissions =
                received_peer_or_self_review_question_submissions
                    .remove(&exercise.id)
                    .unwrap_or_default();
            let peer_review_queue_entry = peer_review_queue_entries.remove(&exercise.id);
            let teacher_grading_decision = teacher_grading_decisions.remove(&exercise.id);
            let peer_or_self_review_question_ids = given_peer_or_self_review_question_submissions
                .iter()
                .chain(received_peer_or_self_review_question_submissions.iter())
                .map(|prqs| prqs.peer_or_self_review_question_id)
                .unique()
                .collect::<Vec<_>>();
            let peer_or_self_review_questions = all_peer_or_self_review_questions
                .iter()
                .filter(|prq| peer_or_self_review_question_ids.contains(&prq.id))
                .cloned()
                .collect::<Vec<_>>();
            ExerciseStatusSummaryForUser {
                exercise,
                user_exercise_state,
                exercise_slide_submissions,
                given_peer_or_self_review_submissions,
                received_peer_or_self_review_submissions,
                given_peer_or_self_review_question_submissions,
                received_peer_or_self_review_question_submissions,
                peer_review_queue_entry,
                teacher_grading_decision,
                peer_or_self_review_questions,
            }
        })
        .collect::<Vec<_>>();
    Ok(res)
}

pub async fn get_exercises_by_module_containing_exercise_type(
    conn: &mut PgConnection,
    exercise_type: &str,
    course_module_id: Uuid,
) -> ModelResult<Vec<Exercise>> {
    let res: Vec<Exercise> = sqlx::query_as!(
        Exercise,
        r#"
SELECT DISTINCT(ex.*)
FROM exercises ex
  JOIN exercise_slides slides ON ex.id = slides.exercise_id
  JOIN exercise_tasks tasks ON slides.id = tasks.exercise_slide_id
  JOIN chapters c ON ex.chapter_id = c.id
where tasks.exercise_type = $1
  AND c.course_module_id = $2
  AND ex.deleted_at IS NULL
  AND tasks.deleted_at IS NULL
  and c.deleted_at IS NULL
  and slides.deleted_at IS NULL
        "#,
        exercise_type,
        course_module_id
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

/// Collects user_ids and related exercise_ids according to given filters
pub async fn collect_user_ids_and_exercise_ids_for_reset(
    conn: &mut PgConnection,
    user_ids: &[Uuid],
    exercise_ids: &[Uuid],
    threshold: Option<f64>,
    reset_all_below_max: bool,
    reset_only_locked_reviews: bool,
) -> ModelResult<Vec<(Uuid, Vec<Uuid>)>> {
    let results = sqlx::query!(
        r#"
SELECT DISTINCT ues.user_id,
  ues.exercise_id
FROM user_exercise_states ues
  LEFT JOIN exercises e ON ues.exercise_id = e.id
WHERE ues.user_id = ANY($1)
  AND ues.exercise_id = ANY($2)
  AND ues.deleted_at IS NULL
  AND (
    $3 = FALSE
    OR ues.score_given < e.score_maximum
  )
  AND (
    $4::FLOAT IS NULL
    OR ues.score_given < $4::FLOAT
  )
  AND (
    $5 = FALSE
    OR ues.reviewing_stage = 'reviewed_and_locked'
  )
            "#,
        user_ids,
        exercise_ids,
        reset_all_below_max,
        threshold,
        reset_only_locked_reviews
    )
    .fetch_all(&mut *conn)
    .await?;

    let mut user_exercise_map: HashMap<Uuid, Vec<Uuid>> = HashMap::new();
    for row in &results {
        user_exercise_map
            .entry(row.user_id)
            .or_default()
            .push(row.exercise_id);
    }

    Ok(user_exercise_map.into_iter().collect())
}

/// Resolves affected chapter ids for exercise resets in a course.
async fn get_chapter_ids_for_exercises_in_course(
    conn: &mut PgConnection,
    exercise_ids: &[Uuid],
    course_id: Uuid,
) -> ModelResult<Vec<Uuid>> {
    let mut chapter_ids = HashSet::new();
    for exercise_id in exercise_ids {
        let exercise = get_exercise_by_id(conn, *exercise_id).await?;
        if exercise.course_id == Some(course_id)
            && let Some(chapter_id) = exercise.chapter_id
        {
            chapter_ids.insert(chapter_id);
        }
    }
    Ok(chapter_ids.into_iter().collect())
}

/// Resets all related tables for selected users and related exercises.
pub async fn reset_exercises_for_selected_users(
    conn: &mut PgConnection,
    users_and_exercises: &[(Uuid, Vec<Uuid>)],
    reset_by: Option<Uuid>,
    course_id: Uuid,
    reason: Option<String>,
) -> ModelResult<Vec<(Uuid, Vec<Uuid>)>> {
    let mut successful_resets = Vec::new();
    let mut tx = conn.begin().await?;
    for (user_id, exercise_ids) in users_and_exercises {
        crate::exercise_answer_snapshots::delete_for_reset(
            &mut tx,
            *user_id,
            course_id,
            Some(exercise_ids),
        )
        .await?;
        sqlx::query!(
            r#"
UPDATE exercise_slide_submissions
SET deleted_at = NOW()
WHERE user_id = $1
  AND exercise_id = ANY($2)
  AND deleted_at IS NULL
            "#,
            user_id,
            exercise_ids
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
    WHERE user_id = $1
      AND exercise_id = ANY($2)
  )
  AND deleted_at IS NULL
            "#,
            user_id,
            exercise_ids
        )
        .execute(&mut *tx)
        .await?;

        sqlx::query!(
            r#"
UPDATE peer_review_queue_entries
SET deleted_at = NOW()
WHERE user_id = $1
  AND exercise_id = ANY($2)
  AND deleted_at IS NULL
            "#,
            user_id,
            exercise_ids
        )
        .execute(&mut *tx)
        .await?;

        sqlx::query!(
            r#"
UPDATE exercise_task_gradings
SET deleted_at = NOW()
WHERE exercise_task_submission_id IN (
    SELECT id
    FROM exercise_task_submissions
    WHERE exercise_slide_submission_id IN (
        SELECT id
        FROM exercise_slide_submissions
        WHERE user_id = $1
          AND exercise_id = ANY($2)
      )
  )
  AND deleted_at IS NULL
            "#,
            user_id,
            exercise_ids
        )
        .execute(&mut *tx)
        .await?;

        // Teacher grading decisions are left in place: they hang off the state deleted here, so
        // they cannot score the next attempt, and they carry what the teacher told the student.
        sqlx::query!(
            r#"
UPDATE user_exercise_states
SET deleted_at = NOW()
WHERE user_id = $1
  AND exercise_id = ANY($2)
  AND deleted_at IS NULL
            "#,
            user_id,
            exercise_ids
        )
        .execute(&mut *tx)
        .await?;

        sqlx::query!(
            r#"
UPDATE user_exercise_task_states
SET deleted_at = NOW()
WHERE user_exercise_slide_state_id IN (
    SELECT id
    FROM user_exercise_slide_states
    WHERE user_exercise_state_id IN (
        SELECT id
        FROM user_exercise_states
        WHERE user_id = $1
          AND exercise_id = ANY($2)
      )
  )
  AND deleted_at IS NULL
            "#,
            user_id,
            exercise_ids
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
    WHERE user_id = $1
      AND exercise_id = ANY($2)
  )
  AND deleted_at IS NULL
            "#,
            user_id,
            exercise_ids
        )
        .execute(&mut *tx)
        .await?;

        // Adds a log of a reset exercise for a user
        exercise_reset_logs::log_exercise_reset(
            &mut tx,
            reset_by,
            *user_id,
            exercise_ids,
            course_id,
            reason.clone(),
        )
        .await?;

        let chapter_ids =
            get_chapter_ids_for_exercises_in_course(&mut tx, exercise_ids, course_id).await?;
        // Keep chapters that are still in their initial `not_unlocked_yet` state untouched.
        user_chapter_locking_statuses::unlock_chapters_for_user(
            &mut tx,
            *user_id,
            course_id,
            &chapter_ids,
        )
        .await?;

        successful_resets.push((*user_id, exercise_ids.to_vec()));
    }
    tx.commit().await?;
    Ok(successful_resets)
}

/// A completion deleted alongside an exercise reset, with what the teacher should know about it.
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone, ToSchema)]
pub struct CompletionDeletedInReset {
    pub user_id: Uuid,
    pub course_module_id: Uuid,
    /// None for the default module.
    pub course_module_name: Option<String>,
    /// The user meets the module's automatic completion requirements even after the reset, so the
    /// completion will be granted again.
    pub still_eligible_for_automatic_completion: bool,
    /// The completion has reached a study registry, or may have because the student has started
    /// registering it. Deleting it here does not remove it from the registry.
    pub possibly_registered_to_study_registry: bool,
}

/// [`reset_exercises_for_selected_users`] that also deletes each user's automatic completions for
/// the course modules of their reset exercises.
pub async fn reset_exercises_and_delete_completions_for_selected_users(
    conn: &mut PgConnection,
    users_and_exercises: &[(Uuid, Vec<Uuid>)],
    reset_by: Uuid,
    course_id: Uuid,
    reason: Option<String>,
) -> ModelResult<(Vec<(Uuid, Vec<Uuid>)>, Vec<CompletionDeletedInReset>)> {
    let mut tx = conn.begin().await?;
    let successful_resets = reset_exercises_for_selected_users(
        &mut tx,
        users_and_exercises,
        Some(reset_by),
        course_id,
        reason.clone(),
    )
    .await?;

    let mut deleted_completions = Vec::new();
    for (user_id, exercise_ids) in &successful_resets {
        let deleted = course_module_completions::delete_automatic_completions_for_exercise_modules(
            &mut tx,
            *user_id,
            course_id,
            exercise_ids,
            reset_by,
            reason.as_deref(),
        )
        .await?;
        for completion in deleted {
            let course_module =
                course_modules::get_by_id(&mut tx, completion.course_module_id).await?;
            // Checked after the reset so that it reflects the points the user has left.
            let still_eligible_for_automatic_completion =
                progressing::user_is_eligible_for_automatic_completion(
                    &mut tx,
                    &course_module,
                    *user_id,
                )
                .await?;
            deleted_completions.push(CompletionDeletedInReset {
                user_id: *user_id,
                course_module_id: course_module.id,
                course_module_name: course_module.name,
                still_eligible_for_automatic_completion,
                possibly_registered_to_study_registry: completion
                    .possibly_registered_to_study_registry,
            });
        }
    }
    tx.commit().await?;
    Ok((successful_resets, deleted_completions))
}

pub async fn reset_progress_by_course_id_user_ids_and_exercise_ids(
    conn: &mut PgConnection,
    course_id: Uuid,
    user_ids: &[Uuid],
    exercise_ids: &[Uuid],
    reset_by: Option<Uuid>,
    reason: Option<String>,
) -> ModelResult<Vec<(Uuid, Vec<Uuid>)>> {
    let mut successful_resets = Vec::new();
    let mut tx = conn.begin().await?;
    let validated_exercise_ids = sqlx::query!(
        r#"
SELECT id
FROM exercises
WHERE id = ANY($1)
  AND course_id = $2
  AND deleted_at IS NULL
        "#,
        exercise_ids,
        course_id
    )
    .fetch_all(&mut *tx)
    .await?
    .into_iter()
    .map(|row| row.id)
    .collect::<Vec<_>>();

    if validated_exercise_ids.is_empty() {
        tx.commit().await?;
        return Ok(successful_resets);
    }

    for user_id in user_ids {
        sqlx::query!(
            r#"
UPDATE exercise_slide_submissions
SET deleted_at = NOW()
WHERE user_id = $1
  AND course_id = $2
  AND exercise_id = ANY($3)
  AND deleted_at IS NULL
            "#,
            user_id,
            course_id,
            &validated_exercise_ids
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
    WHERE user_id = $1
      AND course_id = $2
      AND exercise_id = ANY($3)
  )
  AND deleted_at IS NULL
            "#,
            user_id,
            course_id,
            &validated_exercise_ids
        )
        .execute(&mut *tx)
        .await?;

        sqlx::query!(
            r#"
UPDATE peer_review_queue_entries
SET deleted_at = NOW()
WHERE user_id = $1
  AND exercise_id = ANY($2)
  AND deleted_at IS NULL
            "#,
            user_id,
            &validated_exercise_ids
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
    WHERE ess.user_id = $1
      AND ess.course_id = $2
      AND ess.exercise_id = ANY($3)
  )
  AND deleted_at IS NULL
            "#,
            user_id,
            course_id,
            &validated_exercise_ids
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
    WHERE ues.user_id = $1
      AND ues.course_id = $2
      AND ues.exercise_id = ANY($3)
  )
  AND deleted_at IS NULL
            "#,
            user_id,
            course_id,
            &validated_exercise_ids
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
    WHERE user_id = $1
      AND course_id = $2
      AND exercise_id = ANY($3)
  )
  AND deleted_at IS NULL
            "#,
            user_id,
            course_id,
            &validated_exercise_ids
        )
        .execute(&mut *tx)
        .await?;

        // Teacher grading decisions are left in place: they hang off the state deleted here, so
        // they cannot score the next attempt, and they carry what the teacher told the student.
        sqlx::query!(
            r#"
UPDATE user_exercise_states
SET deleted_at = NOW()
WHERE user_id = $1
  AND course_id = $2
  AND exercise_id = ANY($3)
  AND deleted_at IS NULL
            "#,
            user_id,
            course_id,
            &validated_exercise_ids
        )
        .execute(&mut *tx)
        .await?;

        exercise_reset_logs::log_exercise_reset(
            &mut tx,
            reset_by,
            *user_id,
            &validated_exercise_ids,
            course_id,
            reason.clone(),
        )
        .await?;

        let chapter_ids =
            get_chapter_ids_for_exercises_in_course(&mut tx, &validated_exercise_ids, course_id)
                .await?;
        user_chapter_locking_statuses::unlock_chapters_for_user(
            &mut tx,
            *user_id,
            course_id,
            &chapter_ids,
        )
        .await?;

        successful_resets.push((*user_id, validated_exercise_ids.clone()));
    }
    tx.commit().await?;
    Ok(successful_resets)
}

/// Sets the exercise's own deadline, or clears it with `None`.
///
/// Clearing does not necessarily leave the exercise open: an exercise without a deadline inherits
/// its chapter's, which [`get_course_material_exercise`] resolves.
pub async fn set_deadline(
    conn: &mut PgConnection,
    id: Uuid,
    deadline: Option<DateTime<Utc>>,
) -> ModelResult<()> {
    sqlx::query!(
        "UPDATE exercises SET deadline = $2 WHERE id = $1",
        id,
        deadline
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// Sets how many tries an exercise allows per slide.
///
/// `max_tries_per_slide` is enforced only while `limit_number_of_tries` is set; otherwise it just
/// remembers what the teacher last typed, so clearing the flag does not discard the number.
pub async fn set_try_limit(
    conn: &mut PgConnection,
    id: Uuid,
    limit_number_of_tries: bool,
    max_tries_per_slide: Option<i32>,
) -> ModelResult<()> {
    sqlx::query!(
        "
UPDATE exercises
SET limit_number_of_tries = $2,
  max_tries_per_slide = $3
WHERE id = $1
",
        id,
        limit_number_of_tries,
        max_tries_per_slide
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// What the rules for opening chapters by points need to know of an exercise.
#[derive(Debug, Clone, PartialEq)]
pub struct ExerciseUnlockFacts {
    pub name: String,
    pub score_maximum: i32,
    pub teacher_reviews_answer_after_locking: bool,
}

impl From<&crate::pages::CmsPageExercise> for ExerciseUnlockFacts {
    fn from(exercise: &crate::pages::CmsPageExercise) -> Self {
        Self {
            name: exercise.name.clone(),
            score_maximum: exercise.score_maximum,
            teacher_reviews_answer_after_locking: exercise.teacher_reviews_answer_after_locking,
        }
    }
}

/// The [`ExerciseUnlockFacts`] of the course's saved exercises, by id.
pub async fn get_unlock_facts_by_course_id(
    conn: &mut PgConnection,
    course_id: Uuid,
) -> ModelResult<HashMap<Uuid, ExerciseUnlockFacts>> {
    let rows = sqlx::query!(
        "
SELECT id,
  name,
  score_maximum,
  teacher_reviews_answer_after_locking
FROM exercises
WHERE course_id = $1
  AND deleted_at IS NULL
        ",
        course_id
    )
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| {
            (
                row.id,
                ExerciseUnlockFacts {
                    name: row.name,
                    score_maximum: row.score_maximum,
                    teacher_reviews_answer_after_locking: row.teacher_reviews_answer_after_locking,
                },
            )
        })
        .collect())
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::{
        chapters,
        course_instance_enrollments::{self, NewCourseInstanceEnrollment},
        course_module_completions::{CourseModuleCompletionGranter, NewCourseModuleCompletion},
        course_modules::{CompletionPolicy, CompletionRequirements, ExamRequirement},
        courses,
        exercise_service_info::{self, PathInfo},
        exercise_services::{self, ExerciseServiceNewOrUpdate},
        test_helper::Conn,
        test_helper::*,
        user_chapter_locking_statuses::{self, ChapterLockingStatus},
        user_exercise_states,
    };
    use chrono::TimeZone;
    use sqlx::PgConnection;

    async fn insert_exercise_service_with_info(tx: &mut PgConnection) {
        let exercise_service = exercise_services::insert_exercise_service(
            tx,
            &ExerciseServiceNewOrUpdate {
                name: "text-exercise".to_string(),
                slug: TEST_HELPER_EXERCISE_SERVICE_NAME.to_string(),
                public_url: "https://example.com".to_string(),
                internal_url: None,
                max_reprocessing_submissions_at_once: 1,
                is_global_admin_only: false,
                is_experimental: false,
            },
        )
        .await
        .unwrap();
        exercise_service_info::insert(
            tx,
            &PathInfo {
                exercise_service_id: exercise_service.id,
                user_interface_iframe_path: "/iframe".to_string(),
                grade_endpoint_path: "/grade".to_string(),
                public_spec_endpoint_path: "/public-spec".to_string(),
                model_solution_spec_endpoint_path: "test-only-empty-path".to_string(),
                has_custom_view: false,
                supports_native_client: false,
                produces_file_answers: false,
                declares_spec_files: false,
            },
        )
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn selects_course_material_exercise_for_enrolled_student() {
        insert_data!(
            :tx,
            user: user_id,
            org: _organization_id,
            course: course_id,
            instance: course_instance,
            :course_module,
            chapter: chapter_id,
            page: _page_id,
            exercise: exercise_id,
            slide: exercise_slide_id,
            task: exercise_task_id
        );
        insert_exercise_service_with_info(tx.as_mut()).await;
        course_instance_enrollments::insert_enrollment_and_set_as_current(
            tx.as_mut(),
            NewCourseInstanceEnrollment {
                course_id,
                course_instance_id: course_instance.id,
                user_id,
            },
        )
        .await
        .unwrap();

        let user_exercise_state = user_exercise_states::get_user_exercise_state_if_exists(
            tx.as_mut(),
            user_id,
            exercise_id,
            CourseOrExamId::Course(course_id),
        )
        .await
        .unwrap();
        assert!(user_exercise_state.is_none());

        let exercise = get_course_material_exercise(
            tx.as_mut(),
            Some(user_id),
            exercise_id,
            |_| unimplemented!(),
            &init_file_store(),
            &init_app_conf().expect("Application Configuration initialization failed"),
        )
        .await
        .unwrap();
        assert_eq!(
            exercise
                .current_exercise_slide
                .exercise_tasks
                .first()
                .unwrap()
                .id,
            exercise_task_id
        );

        let user_exercise_state = user_exercise_states::get_user_exercise_state_if_exists(
            tx.as_mut(),
            user_id,
            exercise_id,
            CourseOrExamId::Course(course_id),
        )
        .await
        .unwrap();
        assert_eq!(
            user_exercise_state
                .unwrap()
                .selected_exercise_slide_id
                .unwrap(),
            exercise_slide_id
        );
    }

    #[tokio::test]
    async fn course_material_exercise_inherits_chapter_deadline() {
        insert_data!(
            :tx,
            user: user_id,
            org: organization_id,
            course: course_id,
            instance: course_instance,
            :course_module,
            chapter: chapter_id,
            page: page_id,
            exercise: exercise_id,
            slide: exercise_slide_id,
            task: _exercise_task_id
        );
        insert_exercise_service_with_info(tx.as_mut()).await;
        course_instance_enrollments::insert_enrollment_and_set_as_current(
            tx.as_mut(),
            NewCourseInstanceEnrollment {
                course_id,
                course_instance_id: course_instance.id,
                user_id,
            },
        )
        .await
        .unwrap();

        let chapter_deadline = Utc.with_ymd_and_hms(2125, 1, 1, 23, 59, 59).unwrap();
        let chapter = chapters::get_chapter(tx.as_mut(), chapter_id)
            .await
            .unwrap();
        chapters::update_chapter(
            tx.as_mut(),
            chapter_id,
            chapters::ChapterUpdate {
                name: chapter.name,
                color: chapter.color,
                front_page_id: chapter.front_page_id,
                deadline: Some(chapter_deadline),
                opens_at: chapter.opens_at,
                course_module_id: Some(chapter.course_module_id),
                unlock_points_percentage_override: None,
                completion_points_percentage_override: None,
            },
            user_id,
        )
        .await
        .unwrap();

        let exercise = get_course_material_exercise(
            tx.as_mut(),
            Some(user_id),
            exercise_id,
            |_| unimplemented!(),
            &init_file_store(),
            &init_app_conf().expect("Application Configuration initialization failed"),
        )
        .await
        .unwrap();

        assert_eq!(exercise.exercise.deadline, Some(chapter_deadline));
    }

    #[tokio::test]
    async fn resetting_exercise_unlocks_its_chapter_for_user() {
        insert_data!(
            :tx,
            user: user_id,
            org: _organization_id,
            course: course_id,
            instance: _course_instance,
            :course_module,
            chapter: chapter_id,
            page: _page_id,
            exercise: exercise_id,
            slide: _exercise_slide_id,
            task: _exercise_task_id
        );
        let app_config = init_app_conf().expect("Application Configuration initialization failed");

        let existing_course = courses::get_course(tx.as_mut(), course_id).await.unwrap();
        courses::update_course(
            tx.as_mut(),
            &app_config,
            course_id,
            courses::CourseUpdate {
                flagged_answers_threshold: existing_course.flagged_answers_threshold.unwrap_or(1),
                chapter_locking_enabled: true,
                ..courses::CourseUpdate::from(&existing_course)
            },
            user_id,
            false,
        )
        .await
        .unwrap();

        user_chapter_locking_statuses::complete_and_lock_chapter(
            tx.as_mut(),
            user_id,
            chapter_id,
            course_id,
        )
        .await
        .unwrap();

        reset_exercises_for_selected_users(
            tx.as_mut(),
            &[(user_id, vec![exercise_id])],
            Some(user_id),
            course_id,
            Some("test-reset".to_string()),
        )
        .await
        .unwrap();

        let status = user_chapter_locking_statuses::get_or_init_status(
            tx.as_mut(),
            user_id,
            chapter_id,
            Some(course_id),
            Some(true),
        )
        .await
        .unwrap();

        assert_eq!(status, Some(ChapterLockingStatus::Unlocked));
    }

    async fn insert_completion(
        conn: &mut PgConnection,
        course_id: Uuid,
        course_module_id: Uuid,
        user_id: Uuid,
        granter: CourseModuleCompletionGranter,
    ) -> Uuid {
        course_module_completions::insert(
            conn,
            PKeyPolicy::Generate,
            &NewCourseModuleCompletion {
                course_id,
                course_module_id,
                user_id,
                completion_date: Utc::now(),
                completion_registration_attempt_date: None,
                completion_language: "en-US".to_string(),
                eligible_for_ects: true,
                email: "student@example.com".to_string(),
                grade: None,
                passed: true,
            },
            granter,
        )
        .await
        .unwrap()
        .id
    }

    async fn set_points_threshold(
        conn: &mut PgConnection,
        course_module_id: Uuid,
        number_of_points_treshold: i32,
    ) {
        course_modules::update_completion_policy(
            conn,
            course_module_id,
            &CompletionPolicy::ByRequirements(CompletionRequirements {
                course_module_id,
                number_of_exercises_attempted_treshold: None,
                number_of_points_treshold: Some(number_of_points_treshold),
                per_chapter: None,
            }),
            ExamRequirement::None,
        )
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn resetting_with_completions_deletes_only_automatic_completions() {
        insert_data!(
            :tx,
            user: user_id,
            org: _organization_id,
            course: course_id,
            instance: _course_instance,
            :course_module,
            chapter: _chapter_id,
            page: _page_id,
            exercise: exercise_id,
            slide: _exercise_slide_id,
            task: _exercise_task_id
        );
        set_points_threshold(tx.as_mut(), course_module.id, 1).await;
        let automatic = insert_completion(
            tx.as_mut(),
            course_id,
            course_module.id,
            user_id,
            CourseModuleCompletionGranter::Automatic,
        )
        .await;
        let manual = insert_completion(
            tx.as_mut(),
            course_id,
            course_module.id,
            user_id,
            CourseModuleCompletionGranter::User(user_id),
        )
        .await;

        let (_resets, deleted) = reset_exercises_and_delete_completions_for_selected_users(
            tx.as_mut(),
            &[(user_id, vec![exercise_id])],
            user_id,
            course_id,
            Some("test-reset".to_string()),
        )
        .await
        .unwrap();

        assert_eq!(
            deleted,
            vec![CompletionDeletedInReset {
                user_id,
                course_module_id: course_module.id,
                course_module_name: course_module.name.clone(),
                still_eligible_for_automatic_completion: false,
                possibly_registered_to_study_registry: false,
            }]
        );
        let remaining = course_module_completions::get_all_by_course_id_and_user_id(
            tx.as_mut(),
            course_id,
            user_id,
        )
        .await
        .unwrap();
        assert_eq!(remaining.iter().map(|c| c.id).collect::<Vec<_>>(), [manual]);
        let logged: Vec<Uuid> = sqlx::query_scalar(
            "SELECT course_module_completion_id FROM course_module_completion_deletion_logs WHERE user_id = $1 AND deleted_by = $1",
        )
        .bind(user_id)
        .fetch_all(&mut **tx.as_mut())
        .await
        .unwrap();
        assert_eq!(logged, [automatic]);
    }

    #[tokio::test]
    async fn resetting_with_completions_leaves_completions_of_deleted_modules() {
        insert_data!(
            :tx,
            user: user_id,
            org: _organization_id,
            course: course_id,
            instance: _course_instance,
            :course_module,
            chapter: _chapter_id,
            page: _page_id,
            exercise: exercise_id,
            slide: _exercise_slide_id,
            task: _exercise_task_id
        );
        let completion = insert_completion(
            tx.as_mut(),
            course_id,
            course_module.id,
            user_id,
            CourseModuleCompletionGranter::Automatic,
        )
        .await;
        sqlx::query("UPDATE course_modules SET deleted_at = now() WHERE id = $1")
            .bind(course_module.id)
            .execute(&mut **tx.as_mut())
            .await
            .unwrap();

        let (_resets, deleted) = reset_exercises_and_delete_completions_for_selected_users(
            tx.as_mut(),
            &[(user_id, vec![exercise_id])],
            user_id,
            course_id,
            Some("test-reset".to_string()),
        )
        .await
        .unwrap();

        assert_eq!(deleted, []);
        let remaining = course_module_completions::get_all_by_course_id_and_user_id(
            tx.as_mut(),
            course_id,
            user_id,
        )
        .await
        .unwrap();
        assert_eq!(
            remaining.iter().map(|c| c.id).collect::<Vec<_>>(),
            [completion]
        );
    }

    #[tokio::test]
    async fn deleting_a_submodule_completion_clears_the_base_modules_prerequisite() {
        insert_data!(
            :tx,
            user: user_id,
            org: _organization_id,
            course: course_id,
            instance: _course_instance,
            :course_module,
            chapter: _chapter_id,
            page: _page_id,
            exercise: exercise_id,
            slide: _exercise_slide_id,
            task: _exercise_task_id
        );
        set_points_threshold(tx.as_mut(), course_module.id, 1).await;
        sqlx::query(
            "UPDATE courses SET base_module_completion_requires_n_submodule_completions = 1 WHERE id = $1",
        )
        .bind(course_id)
        .execute(&mut **tx.as_mut())
        .await
        .unwrap();
        let default_module = course_modules::get_default_by_course_id(tx.as_mut(), course_id)
            .await
            .unwrap();
        let base = insert_completion(
            tx.as_mut(),
            course_id,
            default_module.id,
            user_id,
            CourseModuleCompletionGranter::User(user_id),
        )
        .await;
        course_module_completions::update_prerequisite_modules_completed(tx.as_mut(), base, true)
            .await
            .unwrap();
        insert_completion(
            tx.as_mut(),
            course_id,
            course_module.id,
            user_id,
            CourseModuleCompletionGranter::Automatic,
        )
        .await;

        reset_exercises_and_delete_completions_for_selected_users(
            tx.as_mut(),
            &[(user_id, vec![exercise_id])],
            user_id,
            course_id,
            Some("test-reset".to_string()),
        )
        .await
        .unwrap();

        let base = course_module_completions::get_by_id(tx.as_mut(), base)
            .await
            .unwrap();
        assert!(!base.prerequisite_modules_completed);
    }

    #[tokio::test]
    async fn resetting_with_completions_tells_when_user_is_still_eligible() {
        insert_data!(
            :tx,
            user: user_id,
            org: _organization_id,
            course: course_id,
            instance: _course_instance,
            :course_module,
            chapter: _chapter_id,
            page: _page_id,
            exercise: exercise_id,
            slide: _exercise_slide_id,
            task: _exercise_task_id
        );
        set_points_threshold(tx.as_mut(), course_module.id, 0).await;
        insert_completion(
            tx.as_mut(),
            course_id,
            course_module.id,
            user_id,
            CourseModuleCompletionGranter::Automatic,
        )
        .await;

        let (_resets, deleted) = reset_exercises_and_delete_completions_for_selected_users(
            tx.as_mut(),
            &[(user_id, vec![exercise_id])],
            user_id,
            course_id,
            Some("test-reset".to_string()),
        )
        .await
        .unwrap();

        assert_eq!(deleted.len(), 1);
        assert!(deleted[0].still_eligible_for_automatic_completion);
    }

    #[tokio::test]
    async fn resetting_with_completions_flags_registration_started_by_student() {
        insert_data!(
            :tx,
            user: user_id,
            org: _organization_id,
            course: course_id,
            instance: _course_instance,
            :course_module,
            chapter: _chapter_id,
            page: _page_id,
            exercise: exercise_id,
            slide: _exercise_slide_id,
            task: _exercise_task_id
        );
        set_points_threshold(tx.as_mut(), course_module.id, 1).await;
        let completion_id = insert_completion(
            tx.as_mut(),
            course_id,
            course_module.id,
            user_id,
            CourseModuleCompletionGranter::Automatic,
        )
        .await;
        course_module_completions::update_completion_registration_attempt_date(
            tx.as_mut(),
            completion_id,
            Utc::now(),
        )
        .await
        .unwrap();

        let (_resets, deleted) = reset_exercises_and_delete_completions_for_selected_users(
            tx.as_mut(),
            &[(user_id, vec![exercise_id])],
            user_id,
            course_id,
            Some("test-reset".to_string()),
        )
        .await
        .unwrap();

        assert_eq!(deleted.len(), 1);
        assert!(deleted[0].possibly_registered_to_study_registry);
    }
}
