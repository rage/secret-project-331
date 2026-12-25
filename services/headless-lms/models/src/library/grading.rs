//! Collection of functions used for processing and evaluating user submissions for exercises.

use futures::future::BoxFuture;
use std::collections::HashMap;
use url::Url;
use utoipa::ToSchema;

use crate::{
    exercise_service_info::ExerciseServiceInfoApi,
    exercise_slide_submissions::{self, ExerciseSlideSubmission, NewExerciseSlideSubmission},
    exercise_slides,
    exercise_task_gradings::{
        self, ExerciseTaskGrading, ExerciseTaskGradingResult, TaskToGrade, UserPointsUpdateStrategy,
    },
    exercise_task_regrading_submissions::ExerciseTaskRegradingSubmission,
    exercise_task_submissions::{
        self, AnswerFields, AnswerFile, AnswerKind, ExerciseTaskSubmission,
    },
    exercise_tasks::{self, CourseMaterialExerciseTask, ExerciseTask},
    exercises::{self, Exercise, ExerciseStatus, GradingProgress},
    flagged_answers::{self, FlaggedAnswer},
    peer_or_self_review_configs::PeerReviewProcessingStrategy,
    peer_or_self_review_question_submissions::{
        self, PeerOrSelfReviewQuestionSubmission, PeerReviewWithQuestionsAndAnswers,
    },
    prelude::*,
    regradings,
    user_course_exercise_service_variables::UserCourseExerciseServiceVariable,
    user_exercise_slide_states::{self, UserExerciseSlideState},
    user_exercise_states::{self, ExerciseWithUserState, UserExerciseState},
    user_exercise_task_states,
};

use super::user_exercise_state_updater;

/// Contains data sent by the student when they make a submission for an exercise slide.
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]

pub struct StudentExerciseSlideSubmission {
    pub exercise_slide_id: Uuid,
    pub exercise_task_submissions: Vec<StudentExerciseTaskSubmission>,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]

pub struct StudentExerciseSlideSubmissionResult {
    pub exercise_status: Option<ExerciseStatus>,
    pub exercise_task_submission_results: Vec<StudentExerciseTaskSubmissionResult>,
    pub user_course_instance_exercise_service_variables: Vec<UserCourseExerciseServiceVariable>,
}

impl StudentExerciseSlideSubmissionResult {
    pub fn clear_grading_information(&mut self) {
        self.exercise_status = None;
        self.exercise_task_submission_results
            .iter_mut()
            .for_each(|result| {
                result.grading = None;
                result.model_solution_spec = None;
            });
    }

    pub fn clear_model_solution_specs(&mut self) {
        self.exercise_task_submission_results
            .iter_mut()
            .for_each(|result| {
                result.model_solution_spec = None;
            })
    }
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]

pub struct StudentExerciseTaskSubmission {
    pub exercise_task_id: Uuid,
    /// Absent means `json`, so a client that only ever answers with JSON never sends it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answer_kind: Option<AnswerKind>,
    /// The plugin's own JSON: the whole answer for a `json` answer, the plugin's metadata about the
    /// files for a `file` one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data_json: Option<serde_json::Value>,
    /// The uploads that are the answer, in the order they are to be graded and displayed. Every id
    /// must be an upload this user made for this exercise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data_files: Option<Vec<Uuid>>,
}

impl StudentExerciseTaskSubmission {
    /// A JSON answer, the shape a submit takes when no files are involved.
    pub fn json(exercise_task_id: Uuid, data: serde_json::Value) -> Self {
        Self {
            exercise_task_id,
            answer_kind: Some(AnswerKind::Json),
            data_json: Some(data),
            data_files: None,
        }
    }

    /// A file answer naming host-stored uploads, in the order they are to be graded and displayed.
    pub fn files(
        exercise_task_id: Uuid,
        data_files: Vec<Uuid>,
        data_json: Option<serde_json::Value>,
    ) -> Self {
        Self {
            exercise_task_id,
            answer_kind: Some(AnswerKind::File),
            data_json,
            data_files: Some(data_files),
        }
    }

    /// The uploads this answer names, empty unless it is a file answer.
    pub fn named_file_ids(&self) -> &[Uuid] {
        match self.answer_kind {
            Some(AnswerKind::File) => self.data_files.as_deref().unwrap_or_default(),
            _ => &[],
        }
    }

    /// The internal form of the answer, rejecting the one combination the flat fields allow but the
    /// answer model does not: a JSON answer that also names files, which would silently drop them.
    pub fn to_submitted_answer(&self) -> ModelResult<SubmittedAnswer> {
        match self.answer_kind.unwrap_or(AnswerKind::Json) {
            AnswerKind::Json => {
                if self.data_files.as_ref().is_some_and(|ids| !ids.is_empty()) {
                    return Err(model_err!(
                        InvalidRequest,
                        "A json answer cannot name uploaded files. Send answer_kind 'file' to submit files.".to_string()
                    ));
                }
                Ok(SubmittedAnswer::Json {
                    data: self.data_json.clone().unwrap_or(serde_json::Value::Null),
                })
            }
            AnswerKind::File => Ok(SubmittedAnswer::File {
                file_upload_ids: self.data_files.clone().unwrap_or_default(),
                metadata: self.data_json.clone(),
            }),
        }
    }
}

/// The answer a student submits for one exercise task, as either JSON or a set of host-stored
/// files.
///
/// Internal: [`StudentExerciseTaskSubmission`] is what a client sends, and converting it here is
/// what validates the combination of its flat fields.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SubmittedAnswer {
    Json {
        data: serde_json::Value,
    },
    File {
        /// Ordered; the order is part of the answer (exercise-file-submission grades by position).
        /// Every id must be an upload this user made for this exercise.
        file_upload_ids: Vec<Uuid>,
        /// The plugin's own JSON about the files. `None` for a plugin whose answer is the files.
        metadata: Option<serde_json::Value>,
    },
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]

pub struct StudentExerciseTaskSubmissionResult {
    pub submission: ExerciseTaskSubmission,
    pub grading: Option<ExerciseTaskGrading>,
    pub model_solution_spec: Option<serde_json::Value>,
    pub exercise_task_exercise_service_slug: String,
}

#[derive(Debug)]
pub struct ExerciseSlideSubmissionWithTasks {
    pub exercise_slide_submission: ExerciseSlideSubmission,
    pub exercise_slide_submission_tasks: Vec<ExerciseTaskSubmission>,
}

/// If passed to to an exercise state update, it will update the peer review status with the given information
#[derive(Debug)]
pub struct ExerciseStateUpdateNeedToUpdatePeerReviewStatusWithThis {
    pub given_enough_peer_reviews: bool,
    pub received_enough_peer_reviews: bool,
    pub peer_review_processing_strategy: PeerReviewProcessingStrategy,
    pub peer_review_accepting_threshold: f32,
    /// Used to for calculating averages when acting on PeerReviewProcessingStrategy
    pub received_peer_or_self_review_question_submissions: Vec<PeerOrSelfReviewQuestionSubmission>,
}

/// Inserts user submission to database. Tasks within submission are validated to make sure that
/// they belong to the correct exercise slide.
pub async fn create_user_exercise_slide_submission(
    conn: &mut PgConnection,
    exercise_with_user_state: &ExerciseWithUserState,
    user_exercise_slide_submission: &StudentExerciseSlideSubmission,
    file_store: &dyn FileStore,
    app_conf: &ApplicationConfiguration,
) -> ModelResult<ExerciseSlideSubmissionWithTasks> {
    let selected_exercise_slide_id = exercise_with_user_state
        .user_exercise_state()
        .selected_exercise_slide_id
        .ok_or_else(|| {
            ModelError::new(
                ModelErrorType::PreconditionFailed,
                "Exercise slide not selected for the student.".to_string(),
                None,
            )
        })?;
    let exercise_tasks: HashMap<Uuid, ExerciseTask> =
        exercise_tasks::get_exercise_tasks_by_exercise_slide_id(conn, &selected_exercise_slide_id)
            .await?;
    let user_points_update_strategy = if exercise_with_user_state.is_exam_exercise() {
        UserPointsUpdateStrategy::CanAddPointsAndCanRemovePoints
    } else {
        UserPointsUpdateStrategy::CanAddPointsButCannotRemovePoints
    };

    let mut tx = conn.begin().await?;

    let exercise_slide_submission = exercise_slide_submissions::insert_exercise_slide_submission(
        &mut tx,
        NewExerciseSlideSubmission {
            exercise_slide_id: selected_exercise_slide_id,
            course_id: exercise_with_user_state.exercise().course_id,
            exam_id: exercise_with_user_state.exercise().exam_id,
            exercise_id: exercise_with_user_state.exercise().id,
            user_id: exercise_with_user_state.user_exercise_state().user_id,
            user_points_update_strategy,
        },
    )
    .await?;
    let user_exercise_task_submissions = &user_exercise_slide_submission.exercise_task_submissions;
    let mut exercise_slide_submission_tasks =
        Vec::with_capacity(user_exercise_task_submissions.len());
    for task_submission in user_exercise_task_submissions {
        let exercise_task = exercise_tasks
            .get(&task_submission.exercise_task_id)
            .ok_or_else(|| {
                ModelError::new(
                    ModelErrorType::PreconditionFailed,
                    "Attempting to submit exercise for illegal exercise_task_id.".to_string(),
                    None,
                )
            })?;
        let submission_id = exercise_task_submissions::insert(
            &mut tx,
            PKeyPolicy::Generate,
            exercise_slide_submission.id,
            exercise_task.exercise_slide_id,
            exercise_task.id,
            &task_submission.to_submitted_answer()?,
        )
        .await?;
        let submission =
            exercise_task_submissions::get_by_id(&mut tx, submission_id, file_store, app_conf)
                .await?;
        exercise_slide_submission_tasks.push(submission)
    }

    tx.commit().await?;
    Ok(ExerciseSlideSubmissionWithTasks {
        exercise_slide_submission,
        exercise_slide_submission_tasks,
    })
}

// Relocated regrading logic to condensate score update logic in a single place.
// Needs better separation of concerns in the far future.
pub async fn update_grading_with_single_regrading_result(
    conn: &mut PgConnection,
    exercise: &Exercise,
    regrading_submission: &ExerciseTaskRegradingSubmission,
    exercise_task_grading: &ExerciseTaskGrading,
    exercise_task_grading_result: &ExerciseTaskGradingResult,
    file_store: &dyn FileStore,
    app_conf: &ApplicationConfiguration,
) -> ModelResult<()> {
    let task_submission = exercise_task_submissions::get_by_id(
        &mut *conn,
        regrading_submission.exercise_task_submission_id,
        file_store,
        app_conf,
    )
    .await?;
    let slide_submission = exercise_slide_submissions::get_by_id(
        &mut *conn,
        task_submission.exercise_slide_submission_id,
    )
    .await?;
    let regrading = regradings::get_by_id(&mut *conn, regrading_submission.regrading_id).await?;
    let mut tx = conn.begin().await?;
    lock_state_and_grading(&mut tx, &task_submission, exercise_task_grading.id).await?;
    apply_grading_result_to_user_state(
        &mut tx,
        exercise,
        &slide_submission,
        exercise_task_grading,
        exercise_task_grading_result,
        regrading.user_points_update_strategy,
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

/// Applies a grading result that an exercise service sent after answering the grading request, to
/// both the grading and the student's exercise state.
///
/// Points follow the submission's own [`UserPointsUpdateStrategy`], as they would have had the
/// service graded synchronously. For a regrading, use [`update_grading_with_single_regrading_result`].
pub async fn apply_grading_update(
    conn: &mut PgConnection,
    exercise: &Exercise,
    task_submission: &ExerciseTaskSubmission,
    exercise_task_grading: &ExerciseTaskGrading,
    exercise_task_grading_result: &ExerciseTaskGradingResult,
) -> ModelResult<UserExerciseState> {
    let slide_submission = exercise_slide_submissions::get_by_id(
        &mut *conn,
        task_submission.exercise_slide_submission_id,
    )
    .await?;
    apply_grading_result_to_user_state(
        conn,
        exercise,
        &slide_submission,
        exercise_task_grading,
        exercise_task_grading_result,
        slide_submission.user_points_update_strategy,
    )
    .await
}

/// The grading, locked together with the student's exercise state for [`apply_grading_update`]. The
/// state comes first, as in a submit, which would otherwise deadlock with this.
pub async fn lock_state_and_grading(
    conn: &mut PgConnection,
    task_submission: &ExerciseTaskSubmission,
    grading_id: Uuid,
) -> ModelResult<ExerciseTaskGrading> {
    let slide_submission = exercise_slide_submissions::get_by_id(
        &mut *conn,
        task_submission.exercise_slide_submission_id,
    )
    .await?;
    user_exercise_states::lock_by_user_and_exercise(
        &mut *conn,
        slide_submission.user_id,
        slide_submission.exercise_id,
    )
    .await?;
    exercise_task_gradings::get_by_id_for_update(conn, grading_id).await
}

/// What the student is told about a grading that never finished.
const LOST_GRADING_FEEDBACK: &str = "The grading of this submission did not finish, so it was stopped. It did not use a try; submit again.";

/// Fails the gradings that have waited for their exercise service's result for longer than
/// `stale_after`, such as one lost when the service restarted. A failed grading uses no try, so the
/// student can submit again. Returns how many were failed.
pub async fn fail_stale_pending_gradings(
    conn: &mut PgConnection,
    stale_after: chrono::Duration,
    file_store: &dyn FileStore,
    app_conf: &ApplicationConfiguration,
) -> ModelResult<usize> {
    let stale = sqlx::query!(
        r#"
SELECT ets.id AS task_submission_id,
  etg.id AS grading_id
FROM exercise_task_gradings AS etg
  JOIN exercise_task_submissions AS ets ON ets.exercise_task_grading_id = etg.id
  JOIN exercise_slides AS es ON es.id = ets.exercise_slide_id
  JOIN exercises AS e ON e.id = es.exercise_id
WHERE etg.grading_progress = 'pending'
  AND etg.deleted_at IS NULL
  AND ets.deleted_at IS NULL
  AND es.deleted_at IS NULL
  AND e.deleted_at IS NULL
  AND etg.updated_at < now() - make_interval(secs => $1)
  -- The regrader re-sends its own lost gradings.
  AND NOT EXISTS (
    SELECT 1
    FROM exercise_task_regrading_submissions AS etrs
    WHERE etrs.grading_after_regrading = etg.id
      AND etrs.deleted_at IS NULL
  )
ORDER BY etg.updated_at
"#,
        stale_after.num_seconds() as f64,
    )
    .fetch_all(&mut *conn)
    .await?;
    let failed = ExerciseTaskGradingResult {
        grading_progress: GradingProgress::Failed,
        score_given: 0.0,
        score_maximum: 0,
        feedback_text: Some(LOST_GRADING_FEEDBACK.to_string()),
        feedback_json: None,
        set_user_variables: None,
    };
    let mut failed_count = 0;
    for row in &stale {
        match fail_grading(
            conn,
            row.task_submission_id,
            row.grading_id,
            &failed,
            file_store,
            app_conf,
        )
        .await
        {
            Ok(false) => {}
            Ok(true) => {
                failed_count += 1;
                warn!(
                    grading_id = %row.grading_id,
                    "Failed a grading that waited for its exercise service for too long"
                );
            }
            Err(err) => error!(
                grading_id = %row.grading_id,
                "Could not fail a stale grading: {}", err
            ),
        }
    }
    Ok(failed_count)
}

/// Fails the grading unless its result arrived after it was found stale. Returns whether it did.
async fn fail_grading(
    conn: &mut PgConnection,
    task_submission_id: Uuid,
    grading_id: Uuid,
    failed: &ExerciseTaskGradingResult,
    file_store: &dyn FileStore,
    app_conf: &ApplicationConfiguration,
) -> ModelResult<bool> {
    let task_submission =
        exercise_task_submissions::get_submission(conn, task_submission_id, file_store, app_conf)
            .await?;
    let slide =
        crate::exercise_slides::get_exercise_slide(&mut *conn, task_submission.exercise_slide_id)
            .await?;
    let exercise = exercises::get_by_id(&mut *conn, slide.exercise_id).await?;
    let mut tx = conn.begin().await?;
    let grading = lock_state_and_grading(&mut tx, &task_submission, grading_id).await?;
    if grading.grading_progress != GradingProgress::Pending {
        return Ok(false);
    }
    apply_grading_update(&mut tx, &exercise, &task_submission, &grading, failed).await?;
    tx.commit().await?;
    Ok(true)
}

async fn apply_grading_result_to_user_state(
    conn: &mut PgConnection,
    exercise: &Exercise,
    slide_submission: &ExerciseSlideSubmission,
    exercise_task_grading: &ExerciseTaskGrading,
    exercise_task_grading_result: &ExerciseTaskGradingResult,
    user_points_update_strategy: UserPointsUpdateStrategy,
) -> ModelResult<UserExerciseState> {
    let user_exercise_state = user_exercise_states::get_or_create_user_exercise_state(
        conn,
        slide_submission.user_id,
        exercise.id,
        slide_submission.course_id,
        slide_submission.exam_id,
    )
    .await?;
    let user_exercise_slide_state = user_exercise_slide_states::get_or_insert_by_unique_index(
        &mut *conn,
        user_exercise_state.id,
        slide_submission.exercise_slide_id,
    )
    .await?;
    propagate_user_exercise_state_update_from_exercise_task_grading_result(
        conn,
        exercise,
        exercise_task_grading,
        exercise_task_grading_result,
        user_exercise_slide_state,
        user_points_update_strategy,
    )
    .await
}

pub enum GradingPolicy {
    /// Grades exercise tasks by sending a request to their respective services.
    Default,
    /// Intended for test purposes only.
    Fixed(HashMap<Uuid, ExerciseTaskGradingResult>),
}

#[allow(clippy::too_many_arguments)]
pub async fn grade_user_submission(
    conn: &mut PgConnection,
    exercise_with_user_state: &mut ExerciseWithUserState,
    user_exercise_slide_submission: &StudentExerciseSlideSubmission,
    grading_policy: GradingPolicy,
    fetch_service_info: impl Fn(Url) -> BoxFuture<'static, ModelResult<ExerciseServiceInfoApi>>,
    send_grading_request: impl Fn(
        Url,
        &TaskToGrade,
        &ExerciseTaskSubmission,
        Uuid,
    ) -> BoxFuture<'static, ModelResult<ExerciseTaskGradingResult>>,
    file_store: &dyn FileStore,
    app_conf: &ApplicationConfiguration,
) -> ModelResult<StudentExerciseSlideSubmissionResult> {
    let mut tx = conn.begin().await?;

    let ExerciseSlideSubmissionWithTasks {
        exercise_slide_submission,
        exercise_slide_submission_tasks,
    } = create_user_exercise_slide_submission(
        &mut tx,
        exercise_with_user_state,
        user_exercise_slide_submission,
        file_store,
        app_conf,
    )
    .await?;
    let user_exercise_state = exercise_with_user_state.user_exercise_state();
    let user_exercise_slide_state = user_exercise_slide_states::get_or_insert_by_unique_index(
        &mut tx,
        user_exercise_state.id,
        exercise_slide_submission.exercise_slide_id,
    )
    .await?;
    let results = match grading_policy {
        GradingPolicy::Default => {
            let mut results = Vec::with_capacity(exercise_slide_submission_tasks.len());
            for task_submission in exercise_slide_submission_tasks {
                let submission = grade_user_submission_task(
                    &mut tx,
                    &task_submission,
                    exercise_with_user_state.exercise(),
                    user_exercise_slide_state.id,
                    user_exercise_state,
                    &fetch_service_info,
                    &send_grading_request,
                    file_store,
                    app_conf,
                )
                .await;
                match submission {
                    Ok(submission) => results.push(submission),
                    Err(err) => {
                        // Store rejected submission when HTTP call fails
                        let (http_status_code, error_message, response_body) =
                            match err.error_type() {
                                crate::error::ModelErrorType::HttpRequest {
                                    status_code,
                                    response_body,
                                } => (
                                    Some(*status_code as i32),
                                    Some(response_body.clone()),
                                    Some(response_body.clone()),
                                ),
                                crate::error::ModelErrorType::HttpError {
                                    error_type: crate::error::HttpErrorType::ResponseDecodeFailed,
                                    response_body,
                                    status_code,
                                    ..
                                } => (
                                    status_code.map(|s| s as i32),
                                    Some(err.to_string()),
                                    response_body.clone(),
                                ),
                                _ => (None, Some(err.to_string()), None),
                            };

                        // We want to save the rejected submission to the database
                        // But don't want to keep the rest of the stuff we have inserted into the database
                        tx.rollback().await?;
                        let mut tx = conn.begin().await?;

                        let _ = crate::rejected_exercise_slide_submissions::insert_rejected_exercise_slide_submission(
                            &mut tx,
                            user_exercise_slide_submission,
                            user_exercise_state.user_id,
                            http_status_code,
                            error_message,
                            response_body,
                        ).await;

                        tx.commit().await?;

                        return Err(err);
                    }
                }
            }
            results
        }
        GradingPolicy::Fixed(fixed_results) => {
            let mut results = Vec::with_capacity(exercise_slide_submission_tasks.len());
            for task_submission in exercise_slide_submission_tasks {
                let fixed_result = fixed_results
                    .get(&task_submission.exercise_task_id)
                    .ok_or_else(|| {
                        ModelError::new(
                            ModelErrorType::Generic,
                            "Could not find fixed test result for testing".to_string(),
                            None,
                        )
                    })?
                    .clone();
                let submission = create_fixed_grading_for_submission_task(
                    &mut tx,
                    &task_submission,
                    exercise_with_user_state.exercise(),
                    user_exercise_slide_state.id,
                    &fixed_result,
                    file_store,
                    app_conf,
                )
                .await?;
                results.push(submission);
            }
            results
        }
    };
    let user_exercise_state = update_user_exercise_slide_state_and_user_exercise_state(
        &mut tx,
        user_exercise_slide_state,
        exercise_slide_submission.user_points_update_strategy,
    )
    .await?;

    let course_or_exam_id = CourseOrExamId::from_course_and_exam_ids(
        user_exercise_state.course_id,
        user_exercise_state.exam_id,
    )?;

    let user_course_instance_exercise_service_variables  = crate::user_course_exercise_service_variables::get_all_variables_for_user_and_course_or_exam(&mut tx, user_exercise_state.user_id, course_or_exam_id).await?;

    let result = StudentExerciseSlideSubmissionResult {
        exercise_status: Some(ExerciseStatus {
            score_given: user_exercise_state.score_given,
            activity_progress: user_exercise_state.activity_progress,
            grading_progress: user_exercise_state.grading_progress,
            reviewing_stage: user_exercise_state.reviewing_stage,
        }),
        exercise_task_submission_results: results,
        user_course_instance_exercise_service_variables,
    };
    exercise_with_user_state.set_user_exercise_state(user_exercise_state)?;
    tx.commit().await?;
    Ok(result)
}

#[allow(clippy::too_many_arguments)]
async fn grade_user_submission_task(
    conn: &mut PgConnection,
    submission: &ExerciseTaskSubmission,
    exercise: &Exercise,
    user_exercise_slide_state_id: Uuid,
    user_exercise_state: &UserExerciseState,
    fetch_service_info: impl Fn(Url) -> BoxFuture<'static, ModelResult<ExerciseServiceInfoApi>>,
    send_grading_request: impl Fn(
        Url,
        &TaskToGrade,
        &ExerciseTaskSubmission,
        Uuid,
    ) -> BoxFuture<'static, ModelResult<ExerciseTaskGradingResult>>,
    file_store: &dyn FileStore,
    app_conf: &ApplicationConfiguration,
) -> ModelResult<StudentExerciseTaskSubmissionResult> {
    let grading = exercise_task_gradings::new_grading(conn, exercise, submission).await?;
    exercise_task_submissions::set_grading_id(conn, grading.id, submission.id).await?;
    let updated_submission =
        exercise_task_submissions::get_by_id(conn, submission.id, file_store, app_conf).await?;
    let exercise_task =
        exercise_tasks::get_exercise_task_by_id(conn, submission.exercise_task_id).await?;
    let grading = exercise_task_gradings::grade_submission(
        conn,
        submission,
        &exercise_task,
        exercise,
        &grading,
        user_exercise_state,
        fetch_service_info,
        send_grading_request,
    )
    .await?;
    user_exercise_task_states::upsert_with_grading(conn, user_exercise_slide_state_id, &grading)
        .await?;
    let model_solution_spec = exercise_tasks::get_exercise_task_model_solution_spec_by_id(
        conn,
        submission.exercise_task_id,
    )
    .await?;

    Ok(StudentExerciseTaskSubmissionResult {
        submission: updated_submission,
        grading: Some(grading),
        model_solution_spec,
        exercise_task_exercise_service_slug: exercise_task.exercise_type,
    })
}

async fn create_fixed_grading_for_submission_task(
    conn: &mut PgConnection,
    submission: &ExerciseTaskSubmission,
    exercise: &Exercise,
    user_exercise_slide_state_id: Uuid,
    fixed_result: &ExerciseTaskGradingResult,
    file_store: &dyn FileStore,
    app_conf: &ApplicationConfiguration,
) -> ModelResult<StudentExerciseTaskSubmissionResult> {
    let grading = exercise_task_gradings::new_grading(conn, exercise, submission).await?;
    exercise_task_submissions::set_grading_id(conn, grading.id, submission.id).await?;
    let updated_submission =
        exercise_task_submissions::get_by_id(conn, submission.id, file_store, app_conf).await?;
    let updated_grading =
        exercise_task_gradings::update_grading(conn, &grading, fixed_result, exercise).await?;
    user_exercise_task_states::upsert_with_grading(
        conn,
        user_exercise_slide_state_id,
        &updated_grading,
    )
    .await?;
    let exercise_task =
        exercise_tasks::get_exercise_task_by_id(conn, submission.exercise_task_id).await?;
    let model_solution_spec = exercise_task.model_solution_spec;

    Ok(StudentExerciseTaskSubmissionResult {
        submission: updated_submission,
        grading: Some(grading),
        model_solution_spec,
        exercise_task_exercise_service_slug: exercise_task.exercise_type,
    })
}

/// Updates the user exercise state starting from a slide state, and propagates the update up to the
/// whole user exercise state.
async fn update_user_exercise_slide_state_and_user_exercise_state(
    conn: &mut PgConnection,
    user_exercise_slide_state: UserExerciseSlideState,
    user_points_update_strategy: UserPointsUpdateStrategy,
) -> ModelResult<UserExerciseState> {
    update_user_exercise_slide_state(
        conn,
        &user_exercise_slide_state,
        user_points_update_strategy,
    )
    .await?;
    let user_exercise_state = user_exercise_state_updater::update_user_exercise_state(
        conn,
        user_exercise_slide_state.user_exercise_state_id,
    )
    .await?;

    Ok(user_exercise_state)
}

async fn update_user_exercise_slide_state(
    conn: &mut PgConnection,
    user_exercise_slide_state: &UserExerciseSlideState,
    user_points_update_strategy: UserPointsUpdateStrategy,
) -> ModelResult<()> {
    let (points_from_tasks, grading_progress) =
        user_exercise_task_states::get_grading_summary_by_user_exercise_slide_state_id(
            conn,
            user_exercise_slide_state.id,
        )
        .await?;
    let new_score_given = user_exercise_task_states::figure_out_new_score_given(
        user_exercise_slide_state.score_given,
        points_from_tasks,
        user_points_update_strategy,
    );
    let changes = user_exercise_slide_states::update(
        conn,
        user_exercise_slide_state.id,
        new_score_given,
        grading_progress,
    )
    .await?;
    info!(
        "Updating user exercise slide state {} affected {} rows.",
        user_exercise_slide_state.id, changes
    );
    Ok(())
}

/// Updates the user exercise state starting from a single task, and propagates the update up to the
/// whole user exercise state.
pub async fn propagate_user_exercise_state_update_from_exercise_task_grading_result(
    conn: &mut PgConnection,
    exercise: &Exercise,
    exercise_task_grading: &ExerciseTaskGrading,
    exercise_task_grading_result: &ExerciseTaskGradingResult,
    user_exercise_slide_state: UserExerciseSlideState,
    user_points_update_strategy: UserPointsUpdateStrategy,
) -> ModelResult<UserExerciseState> {
    let updated_exercise_task_grading = exercise_task_gradings::update_grading(
        conn,
        exercise_task_grading,
        exercise_task_grading_result,
        exercise,
    )
    .await?;
    exercise_task_submissions::set_grading_id(
        conn,
        updated_exercise_task_grading.id,
        updated_exercise_task_grading.exercise_task_submission_id,
    )
    .await?;
    let user_exercise_task_state = user_exercise_task_states::upsert_with_grading(
        conn,
        user_exercise_slide_state.id,
        &updated_exercise_task_grading,
    )
    .await?;
    let user_exercise_slide_state = user_exercise_slide_states::get_by_id(
        conn,
        user_exercise_task_state.user_exercise_slide_state_id,
    )
    .await?;
    let user_exercise_state = update_user_exercise_slide_state_and_user_exercise_state(
        conn,
        user_exercise_slide_state,
        user_points_update_strategy,
    )
    .await?;
    Ok(user_exercise_state)
}

/// A final result that something other than an exercise service computed for a whole exercise.
#[derive(Debug, Clone, PartialEq)]
pub struct ExternalScore {
    /// The share of the exercise's points; more than all of them counts as all. `None` withdraws
    /// the earlier score.
    pub fraction: Option<f64>,
    /// Shown to the user as the grading's feedback.
    pub comment: Option<String>,
    /// What the source sent, stored as the answer.
    pub raw: serde_json::Value,
}

/// What [`apply_external_score`] did, with the state the updater derived.
#[derive(Debug, Clone)]
pub enum ExternalScoreOutcome {
    Recorded(UserExerciseState),
    Cleared(UserExerciseState),
    /// The latest score was the same, or there was none to withdraw.
    Unchanged,
}

/// The user's state in the exercise once the locks are held.
#[derive(Debug, Clone)]
pub enum ExternalScoreLock {
    /// The state, or `None` if the user has none yet.
    Held(Option<UserExerciseState>),
    /// The exercise was reset while the score waited. Writing it would bring the old points back.
    ResetMeanwhile,
}

/// Locks the user's state in the exercise until the end of the transaction, so that a teacher's
/// decision waits until the score is written. The creation lock is for a state that does not exist
/// yet.
pub async fn lock_state_for_external_score(
    tx: &mut PgConnection,
    exercise: &Exercise,
    user_id: Uuid,
) -> ModelResult<ExternalScoreLock> {
    let course_id = CourseOrExamId::Course(exercise.get_course_id()?);
    let before = user_exercise_states::get_user_exercise_state_if_exists(
        tx,
        user_id,
        exercise.id,
        course_id,
    )
    .await?;
    user_exercise_states::lock_creation(tx, user_id, exercise.id).await?;
    user_exercise_states::lock_by_user_and_exercise(tx, user_id, exercise.id).await?;
    let state = user_exercise_states::get_user_exercise_state_if_exists(
        tx,
        user_id,
        exercise.id,
        course_id,
    )
    .await?;
    let was_reset =
        before.is_some_and(|before| state.as_ref().is_none_or(|state| state.id != before.id));
    Ok(if was_reset {
        ExternalScoreLock::ResetMeanwhile
    } else {
        ExternalScoreLock::Held(state)
    })
}

/// Records the score as a submission and its grading, or withdraws the earlier ones, and lets the
/// user exercise state updater derive the points. The latest score wins, also when it is lower.
///
/// The caller got [`ExternalScoreLock::Held`] in the same transaction and has checked that the score
/// may count. The exercise must have one slide with one task.
pub async fn apply_external_score(
    tx: &mut PgConnection,
    exercise: &Exercise,
    user_id: Uuid,
    score: &ExternalScore,
) -> ModelResult<ExternalScoreOutcome> {
    let Some(fraction) = score.fraction else {
        return withdraw_external_scores(tx, exercise, user_id).await;
    };
    let course_id = exercise.get_course_id()?;
    let task = only_task_of_exercise(tx, exercise.id).await?;
    let result = ExerciseTaskGradingResult {
        grading_progress: GradingProgress::FullyGraded,
        // Clamped before narrowing, since an infinite f32 would count as no points.
        score_given: (fraction.clamp(0.0, 1.0) * f64::from(exercise.score_maximum)) as f32,
        score_maximum: exercise.score_maximum,
        feedback_text: score.comment.clone(),
        feedback_json: None,
        set_user_variables: None,
    };
    if is_latest_result(tx, exercise.id, task.id, user_id, &result).await? {
        return Ok(ExternalScoreOutcome::Unchanged);
    }

    // The slide the user was given earlier may no longer exist.
    user_exercise_states::upsert_selected_exercise_slide_id(
        tx,
        user_id,
        exercise.id,
        Some(course_id),
        None,
        Some(task.exercise_slide_id),
    )
    .await?;
    let state = user_exercise_states::get_or_create_user_exercise_state(
        tx,
        user_id,
        exercise.id,
        Some(course_id),
        None,
    )
    .await?;
    // Points are summed over the slides, so an earlier slide would add its own.
    delete_slide_states_except(tx, state.id, Some(task.exercise_slide_id)).await?;

    let slide_submission = exercise_slide_submissions::insert_exercise_slide_submission(
        tx,
        NewExerciseSlideSubmission {
            exercise_slide_id: task.exercise_slide_id,
            course_id: Some(course_id),
            exam_id: None,
            user_id,
            exercise_id: exercise.id,
            user_points_update_strategy: UserPointsUpdateStrategy::CanAddPointsAndCanRemovePoints,
        },
    )
    .await?;
    // `now()` is when the transaction started, but scores follow the order in which they got the lock.
    sqlx::query!(
        "UPDATE exercise_slide_submissions SET created_at = clock_timestamp() WHERE id = $1",
        slide_submission.id
    )
    .execute(&mut *tx)
    .await?;
    let task_submission_id = exercise_task_submissions::insert(
        tx,
        PKeyPolicy::Generate,
        slide_submission.id,
        task.exercise_slide_id,
        task.id,
        &SubmittedAnswer::Json {
            data: score.raw.clone(),
        },
    )
    .await?;
    let grading_id = exercise_task_gradings::insert(
        tx,
        PKeyPolicy::Generate,
        task_submission_id,
        course_id,
        exercise.id,
        task.id,
    )
    .await?;
    let grading = exercise_task_gradings::get_by_id(tx, grading_id).await?;
    let slide_state = user_exercise_slide_states::get_or_insert_by_unique_index(
        tx,
        state.id,
        task.exercise_slide_id,
    )
    .await?;
    let state = propagate_user_exercise_state_update_from_exercise_task_grading_result(
        tx,
        exercise,
        &grading,
        &result,
        slide_state,
        UserPointsUpdateStrategy::CanAddPointsAndCanRemovePoints,
    )
    .await?;
    Ok(ExternalScoreOutcome::Recorded(state))
}

async fn withdraw_external_scores(
    tx: &mut PgConnection,
    exercise: &Exercise,
    user_id: Uuid,
) -> ModelResult<ExternalScoreOutcome> {
    let course_id = exercise.get_course_id()?;
    let state = user_exercise_states::get_user_exercise_state_if_exists(
        tx,
        user_id,
        exercise.id,
        CourseOrExamId::Course(course_id),
    )
    .await?;
    let withdrawn = sqlx::query_scalar!(
        r#"
UPDATE exercise_slide_submissions
SET deleted_at = now()
WHERE user_id = $1
  AND exercise_id = $2
  AND deleted_at IS NULL
RETURNING id
        "#,
        user_id,
        exercise.id
    )
    .fetch_all(&mut *tx)
    .await?;
    let Some(state) = state.filter(|_| !withdrawn.is_empty()) else {
        return Ok(ExternalScoreOutcome::Unchanged);
    };
    sqlx::query!(
        r#"
WITH deleted_task_submissions AS (
  UPDATE exercise_task_submissions
  SET deleted_at = now()
  WHERE exercise_slide_submission_id = ANY($1)
    AND deleted_at IS NULL
  RETURNING id
)
UPDATE exercise_task_gradings
SET deleted_at = now()
WHERE exercise_task_submission_id IN (
    SELECT id
    FROM deleted_task_submissions
  )
  AND deleted_at IS NULL
        "#,
        &withdrawn
    )
    .execute(&mut *tx)
    .await?;
    delete_slide_states_except(tx, state.id, None).await?;
    let state = user_exercise_state_updater::update_user_exercise_state(tx, state.id).await?;
    Ok(ExternalScoreOutcome::Cleared(state))
}

async fn only_task_of_exercise(
    conn: &mut PgConnection,
    exercise_id: Uuid,
) -> ModelResult<ExerciseTask> {
    let slides = exercise_slides::get_exercise_slides_by_exercise_id(conn, exercise_id).await?;
    if let [slide] = slides.as_slice() {
        let mut tasks: Vec<ExerciseTask> =
            exercise_tasks::get_exercise_tasks_by_exercise_slide_id(conn, &slide.id).await?;
        if let (Some(task), true) = (tasks.pop(), tasks.is_empty()) {
            return Ok(task);
        }
    }
    Err(model_err!(
        Generic,
        format!(
            "Exercise {exercise_id} must have one slide with one task to be scored externally."
        )
    ))
}

/// Whether the user's latest answer to the task already has exactly this result.
async fn is_latest_result(
    conn: &mut PgConnection,
    exercise_id: Uuid,
    exercise_task_id: Uuid,
    user_id: Uuid,
    result: &ExerciseTaskGradingResult,
) -> ModelResult<bool> {
    let latest = sqlx::query!(
        r#"
SELECT ets.exercise_task_id,
  etg.grading_progress,
  etg.unscaled_score_given,
  etg.unscaled_score_maximum,
  etg.feedback_text
FROM exercise_slide_submissions ess
  JOIN exercise_task_submissions ets ON ets.exercise_slide_submission_id = ess.id
  JOIN exercise_task_gradings etg ON etg.id = ets.exercise_task_grading_id
WHERE ess.user_id = $1
  AND ess.exercise_id = $2
  AND ess.deleted_at IS NULL
  AND ets.deleted_at IS NULL
  AND etg.deleted_at IS NULL
ORDER BY ess.created_at DESC
LIMIT 1
        "#,
        user_id,
        exercise_id
    )
    .fetch_optional(conn)
    .await?;
    Ok(latest.is_some_and(|latest| {
        latest.exercise_task_id == exercise_task_id
            && latest.grading_progress == result.grading_progress
            && latest.unscaled_score_given == Some(result.score_given)
            && latest.unscaled_score_maximum == Some(result.score_maximum)
            && latest.feedback_text == result.feedback_text
    }))
}

async fn delete_slide_states_except(
    conn: &mut PgConnection,
    user_exercise_state_id: Uuid,
    kept_exercise_slide_id: Option<Uuid>,
) -> ModelResult<()> {
    sqlx::query!(
        r#"
WITH deleted_slide_states AS (
  UPDATE user_exercise_slide_states
  SET deleted_at = now()
  WHERE user_exercise_state_id = $1
    AND exercise_slide_id IS DISTINCT FROM $2
    AND deleted_at IS NULL
  RETURNING id
)
UPDATE user_exercise_task_states
SET deleted_at = now()
WHERE user_exercise_slide_state_id IN (
    SELECT id
    FROM deleted_slide_states
  )
  AND deleted_at IS NULL
        "#,
        user_exercise_state_id,
        kept_exercise_slide_id
    )
    .execute(conn)
    .await?;
    Ok(())
}

#[derive(Debug, Serialize, ToSchema)]

pub struct AnswersRequiringAttention {
    pub exercise_max_points: i32,
    pub data: Vec<AnswerRequiringAttentionWithTasks>,
    pub total_pages: u32,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]

pub struct AnswerRequiringAttentionWithTasks {
    pub id: Uuid,
    pub user_id: Uuid,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
    pub answer_kind: AnswerKind,
    /// The plugin's own JSON: the whole answer for a `json` answer, the plugin's metadata about the
    /// files for a `file` one.
    pub data_json: Option<serde_json::Value>,
    /// The files the answer consists of, in grading order. Omitted when it has none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data_files: Option<Vec<AnswerFile>>,
    pub grading_progress: GradingProgress,
    pub score_given: Option<f32>,
    pub submission_id: Uuid,
    pub exercise_id: Uuid,
    pub tasks: Vec<CourseMaterialExerciseTask>,
    pub given_peer_reviews: Vec<PeerReviewWithQuestionsAndAnswers>,
    pub received_peer_or_self_reviews: Vec<PeerReviewWithQuestionsAndAnswers>,
    pub received_peer_review_flagging_reports: Vec<FlaggedAnswer>,
}

/// Gets submissions that require input from the teacher to continue processing.
pub async fn get_paginated_answers_requiring_attention_for_exercise(
    conn: &mut PgConnection,
    exercise_id: Uuid,
    pagination: Pagination,
    viewer_user_id: Uuid,
    fetch_service_info: impl Fn(Url) -> BoxFuture<'static, ModelResult<ExerciseServiceInfoApi>>,
    file_store: &dyn FileStore,
    app_conf: &ApplicationConfiguration,
) -> ModelResult<AnswersRequiringAttention> {
    let exercise = exercises::get_exercise_by_id(conn, exercise_id).await?;
    let answer_requiring_attention_count =
        exercise_slide_submissions::answer_requiring_attention_count(conn, exercise_id).await?;
    let data = exercise_slide_submissions::get_all_answers_requiring_attention(
        conn,
        exercise.id,
        pagination,
        file_store,
        app_conf,
    )
    .await?;
    let mut answers = Vec::with_capacity(data.len());
    for answer in &data {
        let tasks = exercise_task_submissions::get_exercise_task_submission_info_by_exercise_slide_submission_id(
            conn,
            answer.submission_id,
            viewer_user_id,
            &fetch_service_info,
            false,
            file_store,
            app_conf,
        )
        .await?;
        let given_peer_reviews = peer_or_self_review_question_submissions::get_given_peer_reviews(
            conn,
            answer.user_id,
            answer.exercise_id,
        )
        .await?;

        let received_peer_or_self_reviews =
            peer_or_self_review_question_submissions::get_questions_and_answers_by_submission_id(
                conn,
                answer.submission_id,
            )
            .await?;
        let received_peer_review_flagging_reports: Vec<FlaggedAnswer> =
            flagged_answers::get_flagged_answers_by_submission_id(conn, answer.submission_id)
                .await?;
        let answer_fields = AnswerFields::from(answer.answer.to_owned());
        let new_answer = AnswerRequiringAttentionWithTasks {
            id: answer.id,
            user_id: answer.user_id,
            created_at: answer.created_at,
            updated_at: answer.updated_at,
            deleted_at: answer.deleted_at,
            answer_kind: answer_fields.answer_kind,
            data_json: answer_fields.data_json,
            data_files: answer_fields.data_files,
            grading_progress: answer.grading_progress,
            score_given: answer.score_given,
            submission_id: answer.submission_id,
            exercise_id: answer.exercise_id,
            tasks,
            given_peer_reviews,
            received_peer_or_self_reviews,
            received_peer_review_flagging_reports,
        };
        answers.push(new_answer);
    }
    Ok(AnswersRequiringAttention {
        exercise_max_points: exercise.score_maximum,
        data: answers,
        total_pages: pagination.total_pages(answer_requiring_attention_count),
    })
}

#[cfg(test)]
mod external_score_tests {
    use headless_lms_utils::numbers::f32_approx_eq;
    use sqlx::Connection;
    use tokio::sync::OnceCell;

    use super::*;
    use crate::{
        course_modules::{self, CompletionPolicy, CompletionRequirements, ExamRequirement},
        courses,
        exercises::ActivityProgress,
        library::entity_snapshots,
        teacher_grading_decisions::{self, TeacherDecisionType},
        test_helper::*,
        user_exercise_states::ReviewingStage,
    };

    fn score(fraction: f64) -> ExternalScore {
        ExternalScore {
            fraction: Some(fraction),
            comment: None,
            raw: serde_json::json!({ "fraction": fraction }),
        }
    }

    fn no_score() -> ExternalScore {
        ExternalScore {
            fraction: None,
            comment: None,
            raw: serde_json::Value::Null,
        }
    }

    async fn set_score_maximum(
        conn: &mut PgConnection,
        exercise_id: Uuid,
        maximum: i32,
    ) -> Exercise {
        exercises::edit_for_testing(conn, exercise_id, |it| it.score_maximum = maximum)
            .await
            .unwrap();
        exercises::get_by_id(conn, exercise_id).await.unwrap()
    }

    async fn apply(
        conn: &mut PgConnection,
        exercise: &Exercise,
        user_id: Uuid,
        score: &ExternalScore,
    ) -> ExternalScoreOutcome {
        lock_state_for_external_score(conn, exercise, user_id)
            .await
            .unwrap();
        apply_external_score(conn, exercise, user_id, score)
            .await
            .unwrap()
    }

    async fn state_of(
        conn: &mut PgConnection,
        exercise: &Exercise,
        user_id: Uuid,
    ) -> UserExerciseState {
        user_exercise_states::get_users_current_by_exercise(conn, user_id, exercise)
            .await
            .unwrap()
    }

    #[track_caller]
    fn assert_points(state: &UserExerciseState, expected: f32) {
        let points = state.score_given.expect("the state has points");
        assert!(f32_approx_eq(points, expected), "{points} != {expected}");
    }

    async fn live_submissions(conn: &mut PgConnection, exercise_id: Uuid) -> u32 {
        exercise_slide_submissions::exercise_slide_submission_count_with_exercise_id(
            conn,
            exercise_id,
        )
        .await
        .unwrap()
    }

    async fn hold_scores_for_teacher(conn: &mut PgConnection, course_id: Uuid, exercise_id: Uuid) {
        courses::edit_for_testing(conn, course_id, |it| it.chapter_locking_enabled = true)
            .await
            .unwrap();
        exercises::update_teacher_reviews_answer_after_locking(conn, exercise_id, true)
            .await
            .unwrap();
    }

    async fn decide(conn: &mut PgConnection, state: &UserExerciseState, points: f32) {
        teacher_grading_decisions::add_teacher_grading_decision(
            conn,
            state.id,
            TeacherDecisionType::CustomPoints,
            points,
            None,
            None,
            false,
        )
        .await
        .unwrap();
        user_exercise_states::recalculate_by_id_and_exercise_id(conn, state.id, state.exercise_id)
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn the_latest_score_wins_and_is_scaled_to_the_exercise() {
        insert_data!(:tx, :user, :org, :course, instance: _i, :course_module, :chapter, :page, :exercise, :slide, :task);
        let exercise = set_score_maximum(tx.as_mut(), exercise, 10).await;

        let first = ExternalScore {
            comment: Some("Well done".to_string()),
            ..score(0.75)
        };
        let ExternalScoreOutcome::Recorded(state) =
            apply(tx.as_mut(), &exercise, user, &first).await
        else {
            panic!("the score was not recorded");
        };
        assert_points(&state, 7.5);
        assert_eq!(state.activity_progress, ActivityProgress::Completed);
        assert_eq!(state.grading_progress, GradingProgress::FullyGraded);
        assert_eq!(state.selected_exercise_slide_id, Some(slide));
        assert_eq!(
            latest_feedback(tx.as_mut(), user, exercise.id)
                .await
                .as_deref(),
            Some("Well done")
        );
        let submissions =
            exercise_task_submissions::get_ids_by_exercise_id(tx.as_mut(), exercise.id)
                .await
                .unwrap();
        let [submission] = submissions[..] else {
            panic!("one answer is stored");
        };
        let answer = exercise_task_submissions::get_by_id(
            tx.as_mut(),
            submission,
            &init_file_store(),
            &init_app_conf().unwrap(),
        )
        .await
        .unwrap();
        assert_eq!(answer.exercise_task_id, task);
        assert_eq!(answer.data_json, Some(first.raw));

        apply(tx.as_mut(), &exercise, user, &score(0.2)).await;
        assert_points(&state_of(tx.as_mut(), &exercise, user).await, 2.0);
        assert_eq!(latest_feedback(tx.as_mut(), user, exercise.id).await, None);

        for more_than_full in [1.5, 1e300] {
            apply(tx.as_mut(), &exercise, user, &score(more_than_full)).await;
            assert_points(&state_of(tx.as_mut(), &exercise, user).await, 10.0);
        }

        let saved = state_of(tx.as_mut(), &exercise, user).await;
        let derived =
            user_exercise_state_updater::update_user_exercise_state(tx.as_mut(), saved.id)
                .await
                .unwrap();
        assert_eq!(derived, saved);
    }

    #[tokio::test]
    async fn a_repeated_score_adds_nothing() {
        insert_data!(:tx, :user, :org, :course, instance: _i, :course_module, :chapter, :page, :exercise, slide: _s, task: _t);
        let exercise = set_score_maximum(tx.as_mut(), exercise, 3).await;
        apply(tx.as_mut(), &exercise, user, &score(1.0 / 3.0)).await;
        assert!(matches!(
            apply(tx.as_mut(), &exercise, user, &score(1.0 / 3.0)).await,
            ExternalScoreOutcome::Unchanged
        ));
        assert_eq!(live_submissions(tx.as_mut(), exercise.id).await, 1);

        let exercise = set_score_maximum(tx.as_mut(), exercise.id, 6).await;
        apply(tx.as_mut(), &exercise, user, &score(1.0 / 3.0)).await;
        assert_points(&state_of(tx.as_mut(), &exercise, user).await, 2.0);
        assert_eq!(live_submissions(tx.as_mut(), exercise.id).await, 2);
    }

    #[tokio::test]
    async fn a_withdrawn_score_leaves_no_points_or_answers() {
        insert_data!(:tx, :user, :org, :course, instance: _i, :course_module, :chapter, :page, :exercise, slide: _s, task: _t);
        let exercise = exercises::get_by_id(tx.as_mut(), exercise).await.unwrap();
        assert!(matches!(
            apply(tx.as_mut(), &exercise, user, &no_score()).await,
            ExternalScoreOutcome::Unchanged
        ));

        apply(tx.as_mut(), &exercise, user, &score(0.5)).await;
        apply(tx.as_mut(), &exercise, user, &score(1.0)).await;
        let ExternalScoreOutcome::Cleared(state) =
            apply(tx.as_mut(), &exercise, user, &no_score()).await
        else {
            panic!("the score was not cleared");
        };
        assert_eq!(state.score_given, None);
        assert_eq!(state.activity_progress, ActivityProgress::Initialized);
        assert_eq!(state.grading_progress, GradingProgress::NotReady);
        assert_eq!(live_submissions(tx.as_mut(), exercise.id).await, 0);
        assert!(matches!(
            apply(tx.as_mut(), &exercise, user, &no_score()).await,
            ExternalScoreOutcome::Unchanged
        ));

        apply(tx.as_mut(), &exercise, user, &score(1.0)).await;
        assert_points(
            &state_of(tx.as_mut(), &exercise, user).await,
            exercise.score_maximum as f32,
        );
    }

    #[tokio::test]
    async fn an_earlier_slide_adds_no_points() {
        insert_data!(:tx, :user, :org, :course, instance: _i, :course_module, :chapter, :page, :exercise, slide: old_slide, task: _t);
        let exercise = set_score_maximum(tx.as_mut(), exercise, 10).await;
        apply(tx.as_mut(), &exercise, user, &score(0.5)).await;

        let deleted =
            exercise_slides::delete_exercise_slides_by_exercise_ids(tx.as_mut(), &[exercise.id])
                .await
                .unwrap();
        assert_eq!(deleted, [old_slide]);
        let exercise_id = exercise.id;
        insert_data!(tx: tx, user: user, org: org, course: course, instance: _i, course_module: course_module, chapter: chapter, page: page, exercise: exercise_id; slide: new_slide, task: _new_task);
        apply(tx.as_mut(), &exercise, user, &score(0.5)).await;

        let state = state_of(tx.as_mut(), &exercise, user).await;
        assert_points(&state, 5.0);
        assert_eq!(state.selected_exercise_slide_id, Some(new_slide));
    }

    #[tokio::test]
    async fn a_score_can_complete_the_module_and_a_later_one_does_not_undo_it() {
        insert_data!(:tx, :user, :org, :course, :instance, :course_module, :chapter, :page, :exercise, slide: _s, task: _t);
        crate::course_instance_enrollments::insert_enrollment_and_set_as_current(
            tx.as_mut(),
            crate::course_instance_enrollments::NewCourseInstanceEnrollment {
                user_id: user,
                course_id: course,
                course_instance_id: instance.id,
            },
        )
        .await
        .unwrap();
        course_modules::update_completion_policy(
            tx.as_mut(),
            course_module.id,
            &CompletionPolicy::ByRequirements(CompletionRequirements {
                course_module_id: course_module.id,
                number_of_exercises_attempted_treshold: None,
                number_of_points_treshold: Some(5),
                per_chapter: None,
            }),
            ExamRequirement::None,
        )
        .await
        .unwrap();
        let exercise = set_score_maximum(tx.as_mut(), exercise, 10).await;
        async fn completions(conn: &mut PgConnection, user_id: Uuid) -> usize {
            crate::course_module_completions::get_all_by_user_id(conn, user_id)
                .await
                .unwrap()
                .len()
        }

        apply(tx.as_mut(), &exercise, user, &score(0.4)).await;
        assert_eq!(completions(tx.as_mut(), user).await, 0);
        apply(tx.as_mut(), &exercise, user, &score(0.6)).await;
        assert_eq!(completions(tx.as_mut(), user).await, 1);
        let total = user_exercise_states::get_user_total_course_points(tx.as_mut(), user, course)
            .await
            .unwrap();
        assert!(f32_approx_eq(total.unwrap(), 6.0));
        apply(tx.as_mut(), &exercise, user, &score(0.1)).await;
        apply(tx.as_mut(), &exercise, user, &no_score()).await;
        assert_eq!(completions(tx.as_mut(), user).await, 1);
    }

    #[tokio::test]
    async fn points_wait_for_the_teacher_when_answers_are_reviewed_after_locking() {
        insert_data!(:tx, :user, :org, :course, instance: _i, :course_module, :chapter, :page, :exercise, slide: _s, task: _t);
        let exercise = set_score_maximum(tx.as_mut(), exercise, 10).await;
        hold_scores_for_teacher(tx.as_mut(), course, exercise.id).await;
        let exercise = exercises::get_by_id(tx.as_mut(), exercise.id)
            .await
            .unwrap();

        apply(tx.as_mut(), &exercise, user, &score(0.5)).await;
        let state = state_of(tx.as_mut(), &exercise, user).await;
        assert_eq!(state.score_given, None);
        decide(tx.as_mut(), &state, 8.0).await;
        assert_points(&state_of(tx.as_mut(), &exercise, user).await, 8.0);
    }

    #[tokio::test]
    async fn turning_chapter_locking_off_gives_the_points_that_waited_for_the_teacher() {
        insert_data!(:tx, :user, :org, :course, instance: _i, :course_module, :chapter, :page, :exercise, slide: _s, task: _t);
        let exercise = set_score_maximum(tx.as_mut(), exercise, 10).await;
        hold_scores_for_teacher(tx.as_mut(), course, exercise.id).await;
        apply(tx.as_mut(), &exercise, user, &score(0.5)).await;
        let held = state_of(tx.as_mut(), &exercise, user).await;
        assert_eq!(held.score_given, None);

        let course = courses::get_course(tx.as_mut(), course).await.unwrap();
        let live = entity_snapshots::course_settings_of(tx.as_mut(), &course)
            .await
            .unwrap();
        courses::write_settings(
            tx.as_mut(),
            &init_app_conf().unwrap(),
            &entity_snapshots::CourseSettingsSnapshot {
                chapter_locking_enabled: false,
                ..live.clone()
            },
            &live,
            false,
            &courses::TextEmbeddings::default(),
        )
        .await
        .unwrap();
        assert_points(&state_of(tx.as_mut(), &exercise, user).await, 5.0);
    }

    #[tokio::test]
    async fn points_from_before_teacher_review_was_turned_on_survive_a_withdrawal() {
        insert_data!(:tx, :user, :org, :course, instance: _i, :course_module, :chapter, :page, :exercise, slide: _s, task: _t);
        let exercise = set_score_maximum(tx.as_mut(), exercise, 10).await;
        apply(tx.as_mut(), &exercise, user, &score(0.5)).await;
        hold_scores_for_teacher(tx.as_mut(), course, exercise.id).await;
        let exercise = exercises::get_by_id(tx.as_mut(), exercise.id)
            .await
            .unwrap();

        let ExternalScoreOutcome::Cleared(state) =
            apply(tx.as_mut(), &exercise, user, &no_score()).await
        else {
            panic!("the score was not cleared");
        };
        assert_points(&state, 5.0);
        assert_eq!(live_submissions(tx.as_mut(), exercise.id).await, 0);
    }

    #[tokio::test]
    async fn lti_tasks_are_shown_without_an_exercise_service() {
        insert_data!(:tx, :user, :org, :course, instance: _i, :course_module, :chapter, :page, :exercise, :slide, :task);
        exercise_tasks::edit_for_testing(tx.as_mut(), task, |it| {
            it.exercise_type = exercises::LTI_TOOL_EXERCISE_TYPE.to_string();
        })
        .await
        .unwrap();
        let exercise = exercises::get_by_id(tx.as_mut(), exercise).await.unwrap();
        apply(tx.as_mut(), &exercise, user, &score(1.0)).await;
        let submission = exercise_slide_submissions::get_users_latest_exercise_slide_submission(
            tx.as_mut(),
            slide,
            user,
        )
        .await
        .unwrap();
        fn no_service(_: Url) -> BoxFuture<'static, ModelResult<ExerciseServiceInfoApi>> {
            panic!("no exercise service is asked");
        }
        let app_conf = init_app_conf().unwrap();

        let material = exercise_tasks::get_course_material_exercise_tasks(
            tx.as_mut(),
            slide,
            Some(user),
            no_service,
            &init_file_store(),
            &app_conf,
        )
        .await
        .unwrap();
        let teachers_view =
            exercise_task_submissions::get_exercise_task_submission_info_by_exercise_slide_submission_id(
                tx.as_mut(),
                submission.id,
                user,
                no_service,
                false,
                &init_file_store(),
                &app_conf,
            )
            .await
            .unwrap();
        for tasks in [material, teachers_view] {
            assert_eq!(tasks.len(), 1);
            assert_eq!(tasks[0].id, task);
            assert_eq!(tasks[0].exercise_iframe_url, None);
            assert!(tasks[0].previous_submission.is_some());
            let grading = tasks[0].previous_submission_grading.as_ref().unwrap();
            assert_eq!(grading.score_given, Some(exercise.score_maximum as f32));
        }
    }

    /// A positive decision that a later 0 replaces leaves the exercise unattempted.
    #[tokio::test]
    async fn the_latest_decision_decides_whether_an_unscored_lti_exercise_is_completed() {
        insert_data!(:tx, :user, :org, :course, instance: _i, :course_module, :chapter, :page, :exercise, slide: _s, task: _t);
        use_lti_tool_in_exercise(tx.as_mut(), exercise).await;
        let exercise = set_score_maximum(tx.as_mut(), exercise, 10).await;
        user_exercise_states::get_or_create_user_exercise_state(
            tx.as_mut(),
            user,
            exercise.id,
            Some(course),
            None,
        )
        .await
        .unwrap();
        for (points, expected) in [
            (4.0, ActivityProgress::Completed),
            (0.0, ActivityProgress::Initialized),
        ] {
            let state = state_of(tx.as_mut(), &exercise, user).await;
            decide(tx.as_mut(), &state, points).await;
            let state = state_of(tx.as_mut(), &exercise, user).await;
            assert_points(&state, points);
            assert_eq!(state.activity_progress, expected);
        }
    }

    static DATABASE: OnceCell<String> = OnceCell::const_new();

    async fn connect() -> PgConnection {
        let url = DATABASE
            .get_or_init(|| recreate_isolated_database("external_scores"))
            .await;
        PgConnection::connect(url).await.unwrap()
    }

    /// Runs `other` on a second connection while a score of 0.5 is being written, and returns the
    /// first connection once both are done.
    async fn score_while<F, Fut>(exercise: &Exercise, user: Uuid, other: F) -> PgConnection
    where
        F: FnOnce(PgConnection) -> Fut,
        Fut: Future<Output = ()> + Send + 'static,
    {
        let mut conn = connect().await;
        let mut tx = conn.begin().await.unwrap();
        lock_state_for_external_score(&mut tx, exercise, user)
            .await
            .unwrap();
        let holder = backend_pid(&mut tx).await;
        let mut other_conn = connect().await;
        let waiter = backend_pid(&mut other_conn).await;
        let mut other = tokio::spawn(other(other_conn));
        run_until_blocked(&mut connect().await, &mut other, waiter, holder).await;
        apply_external_score(&mut tx, exercise, user, &score(0.5))
            .await
            .unwrap();
        tx.commit().await.unwrap();
        other.await.unwrap();
        conn
    }

    #[tokio::test]
    async fn a_decision_made_during_a_score_wins() {
        let mut conn = connect().await;
        let mut tx = conn.begin().await.unwrap();
        insert_data!(tx: tx; user: user, org: org, course: course, instance: _i, course_module: course_module, chapter: chapter, page: page, exercise: exercise, slide: _s, task: _t);
        let exercise = set_score_maximum(&mut tx, exercise, 10).await;
        apply(&mut tx, &exercise, user, &score(0.1)).await;
        let state = state_of(&mut tx, &exercise, user).await;
        tx.commit().await.unwrap();

        let mut conn = score_while(&exercise, user, |mut other| async move {
            decide(&mut other, &state, 9.0).await;
        })
        .await;
        assert_points(&state_of(&mut conn, &exercise, user).await, 9.0);
    }

    #[tokio::test]
    async fn two_first_scores_share_one_state() {
        let mut conn = connect().await;
        let mut tx = conn.begin().await.unwrap();
        insert_data!(tx: tx; user: user, org: org, course: course, instance: _i, course_module: course_module, chapter: chapter, page: page, exercise: exercise, slide: _s, task: _t);
        let exercise = set_score_maximum(&mut tx, exercise, 10).await;
        tx.commit().await.unwrap();

        let other_exercise = exercise.clone();
        let mut conn = score_while(&exercise, user, |mut other| async move {
            let mut tx = other.begin().await.unwrap();
            lock_state_for_external_score(&mut tx, &other_exercise, user)
                .await
                .unwrap();
            apply_external_score(&mut tx, &other_exercise, user, &score(0.7))
                .await
                .unwrap();
            tx.commit().await.unwrap();
        })
        .await;
        let states =
            user_exercise_states::get_by_user_ids_and_exercise_id(&mut conn, &[user], exercise.id)
                .await
                .unwrap();
        assert_eq!(states.len(), 1);
        assert_points(&state_of(&mut conn, &exercise, user).await, 7.0);
    }

    #[tokio::test]
    async fn a_chapter_locked_during_a_score_ends_locked() {
        let mut conn = connect().await;
        let mut tx = conn.begin().await.unwrap();
        insert_data!(tx: tx; user: user, org: org, course: course, instance: _i, course_module: course_module, chapter: chapter, page: page, exercise: exercise, slide: slide, task: _t);
        let exercise = set_score_maximum(&mut tx, exercise, 10).await;
        user_exercise_states::upsert_selected_exercise_slide_id(
            &mut tx,
            user,
            exercise.id,
            Some(course),
            None,
            Some(slide),
        )
        .await
        .unwrap();
        tx.commit().await.unwrap();

        let mut conn = score_while(&exercise, user, |mut other| async move {
            crate::chapters::move_chapter_exercises_to_manual_review(
                &mut other, chapter, user, course,
            )
            .await
            .unwrap();
        })
        .await;
        let state = state_of(&mut conn, &exercise, user).await;
        // Locking reads the answers before it waits, so it may not have seen this one.
        assert!(matches!(
            state.reviewing_stage,
            ReviewingStage::Locked | ReviewingStage::NotAnsweredAndLocked
        ));
        assert_points(&state, 5.0);
    }

    /// The three resets that a learner's exercise in a course can get, by number.
    async fn run_reset(
        conn: &mut PgConnection,
        reset: usize,
        user: Uuid,
        course: Uuid,
        exercise: Uuid,
    ) {
        match reset {
            0 => exercises::reset_exercises_for_selected_users(
                conn,
                &[(user, vec![exercise])],
                None,
                course,
                None,
            )
            .await
            .map(|_| ()),
            1 => exercises::reset_progress_by_course_id_user_ids_and_exercise_ids(
                conn,
                course,
                &[user],
                &[exercise],
                None,
                None,
            )
            .await
            .map(|_| ()),
            _ => {
                crate::course_instances::reset_progress_on_course_instance_for_user(
                    conn, user, course,
                )
                .await
            }
        }
        .unwrap();
    }

    #[tokio::test]
    async fn a_score_that_waited_for_a_reset_is_not_applied() {
        // The learner may also have opened the exercise again before the score gets the lock.
        for (reset, reopened) in [(0, false), (1, false), (2, false), (0, true)] {
            let mut conn = connect().await;
            let mut tx = conn.begin().await.unwrap();
            insert_data!(tx: tx; user: user, org: org, course: course, instance: _i, course_module: course_module, chapter: chapter, page: page, exercise: exercise, slide: _s, task: _t);
            let exercise = set_score_maximum(&mut tx, exercise, 10).await;
            apply(&mut tx, &exercise, user, &score(0.1)).await;
            tx.commit().await.unwrap();

            let mut resetting = conn.begin().await.unwrap();
            run_reset(&mut resetting, reset, user, course, exercise.id).await;
            if reopened {
                user_exercise_states::get_or_create_user_exercise_state(
                    &mut resetting,
                    user,
                    exercise.id,
                    Some(course),
                    None,
                )
                .await
                .unwrap();
            }
            let mut other = connect().await;
            let mut scoring = other.begin().await.unwrap();
            let holder = backend_pid(&mut resetting).await;
            let waiter = backend_pid(&mut scoring).await;
            {
                let lock = lock_state_for_external_score(&mut scoring, &exercise, user);
                tokio::pin!(lock);
                run_until_blocked(&mut connect().await, &mut lock, waiter, holder).await;
                resetting.commit().await.unwrap();
                assert!(
                    matches!(lock.await.unwrap(), ExternalScoreLock::ResetMeanwhile),
                    "reset {reset}, reopened {reopened}"
                );
            }
            scoring.rollback().await.unwrap();

            // A score that comes after the reset counts.
            apply(&mut other, &exercise, user, &score(0.5)).await;
            assert_points(&state_of(&mut other, &exercise, user).await, 5.0);
        }
    }

    #[tokio::test]
    async fn the_latest_score_is_the_one_that_got_the_lock_last() {
        let mut conn = connect().await;
        let mut tx = conn.begin().await.unwrap();
        insert_data!(tx: tx; user: user, org: org, course: course, instance: _i, course_module: course_module, chapter: chapter, page: page, exercise: exercise, slide: _s, task: _t);
        let exercise = set_score_maximum(&mut tx, exercise, 10).await;
        tx.commit().await.unwrap();

        // Its `now()` is from here on earlier than that of the second one.
        let mut started_first = conn.begin().await.unwrap();
        let mut other = connect().await;
        let mut started_second = other.begin().await.unwrap();
        apply(&mut started_second, &exercise, user, &score(0.7)).await;
        started_second.commit().await.unwrap();
        apply(&mut started_first, &exercise, user, &score(0.5)).await;
        started_first.commit().await.unwrap();

        let mut tx = other.begin().await.unwrap();
        let outcome = apply(&mut tx, &exercise, user, &score(0.5)).await;
        assert!(matches!(outcome, ExternalScoreOutcome::Unchanged));
        let outcome = apply(&mut tx, &exercise, user, &score(0.7)).await;
        assert!(matches!(outcome, ExternalScoreOutcome::Recorded(_)));
        assert_points(&state_of(&mut tx, &exercise, user).await, 7.0);
    }

    #[tokio::test]
    async fn a_reset_during_a_score_leaves_no_answer_without_a_state() {
        for reset in 0..3 {
            let mut conn = connect().await;
            let mut tx = conn.begin().await.unwrap();
            insert_data!(tx: tx; user: user, org: org, course: course, instance: _i, course_module: course_module, chapter: chapter, page: page, exercise: exercise, slide: _s, task: _t);
            let exercise = set_score_maximum(&mut tx, exercise, 10).await;
            apply(&mut tx, &exercise, user, &score(0.1)).await;
            tx.commit().await.unwrap();

            let exercise_id = exercise.id;
            let mut conn = score_while(&exercise, user, |mut other| async move {
                run_reset(&mut other, reset, user, course, exercise_id).await;
            })
            .await;
            assert_eq!(live_submissions(&mut conn, exercise.id).await, 0);
            let state = user_exercise_states::get_user_exercise_state_if_exists(
                &mut conn,
                user,
                exercise.id,
                CourseOrExamId::Course(course),
            )
            .await
            .unwrap();
            assert!(state.is_none(), "reset {reset} left a state");
        }
    }
}
