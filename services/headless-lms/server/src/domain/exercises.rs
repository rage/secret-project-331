use std::collections::HashMap;
use std::sync::Arc;

use crate::{
    domain::answer_proof::{AnswerOutcome, ProofGate, ProofTarget},
    domain::exercise_services::answer_uploads,
    domain::models_requests::{self, JwtKey},
    prelude::*,
};
use chrono::{DateTime, Utc};
use exercise_services_api::AnswerChallengeKind;
use headless_lms_models::errors::MessageKey;
use models::{
    exercises::Exercise,
    library::grading::{
        GradingPolicy, StudentExerciseSlideSubmission, StudentExerciseSlideSubmissionResult,
        SubmittedAnswer,
    },
    user_exercise_states::{ExerciseWithUserState, UserExerciseState},
};

/// Records and grades one slide submission, having established that its answers may claim the
/// uploads they name and that `gate` passes it.
///
/// Unlocked checks run first so a submit without a valid proof or upload ownership costs no grading
/// hop; the locked re-check runs in the recording transaction, which also spends the challenge.
#[allow(clippy::too_many_arguments)]
pub async fn process_submission(
    conn: &mut PgConnection,
    user_id: Uuid,
    exercise: Exercise,
    submission: &StudentExerciseSlideSubmission,
    gate: &ProofGate,
    jwt_key: Arc<JwtKey>,
    file_store: &dyn FileStore,
    app_conf: &ApplicationConfiguration,
) -> Result<StudentExerciseSlideSubmissionResult, ControllerError> {
    exercise.refuse_if_lti()?;
    enforce_chapter_locking(conn, user_id, &exercise).await?;
    verify_named_uploads(conn, exercise.id, user_id, submission).await?;
    let upload_ids = named_upload_ids(submission);
    let proof = gate
        .verify(
            conn,
            ProofTarget {
                user_id,
                exercise_id: exercise.id,
                is_exam: exercise.exam_id.is_some(),
                kind: AnswerChallengeKind::Answer,
            },
            &upload_ids,
        )
        .await?;

    let mut tx = conn.begin().await?;
    if let Err(error) =
        lock_and_verify_named_uploads(&mut tx, exercise.id, user_id, submission).await
    {
        tx.rollback().await?;
        return Err(error);
    }
    let graded = async {
        let admitted = admit_submission(&mut tx, user_id, exercise, submission).await?;
        proof.spend(&mut tx, &upload_ids).await?;
        grade_submission(&mut tx, admitted, submission, jwt_key, file_store, app_conf).await
    }
    .await;
    match graded {
        Ok(result) => {
            tx.commit().await?;
            proof.finish(conn, AnswerOutcome::Stored).await;
            Ok(result)
        }
        Err(failure) => {
            // A failed grading hop discards its own writes and records a rejected submission
            // instead; committing is what keeps that audit row rather than rolling it back too.
            match tx.commit().await {
                Ok(()) => {
                    proof
                        .finish(
                            conn,
                            AnswerOutcome::Failed {
                                is_server_side: failure.is_server_side,
                            },
                        )
                        .await;
                }
                // The spend rolled back with it, so the challenge is still the user's to send.
                Err(commit_error) => {
                    error!("Failed to commit after a failed submission: {commit_error}");
                }
            }
            Err(*failure.error)
        }
    }
}

/// Why [`process_submission`] could not grade a submission.
struct GradingFailure {
    error: Box<ControllerError>,
    /// The answer cannot have caused the failure.
    is_server_side: bool,
}

/// A failure before grading, which never earns a free answer: the proof was not spent.
impl From<ControllerError> for GradingFailure {
    fn from(error: ControllerError) -> Self {
        Self {
            error: Box::new(error),
            is_server_side: false,
        }
    }
}

impl GradingFailure {
    /// A failure once grading began. An exercise service's 4xx or plain 500, a timeout or an
    /// unreadable reply can come from the answer itself, so none is server-side, or a crafted
    /// answer would make every other one free. Only a service that could not be reached, or
    /// answered with a gateway status, could not have been hurt by the answer.
    fn of_grading(error: models::ModelError) -> Self {
        let may_be_caused_by_answer = matches!(
            error.error_type(),
            models::ModelErrorType::HttpRequest { status_code, .. }
                if (400..=500).contains(status_code)
        ) || matches!(
            error.error_type(),
            models::ModelErrorType::HttpError { error_type, .. }
                if *error_type != models::error::HttpErrorType::ConnectionFailed
        );
        let error = ControllerError::from(error);
        let is_server_side = matches!(error.error_type(), ControllerErrorType::InternalServerError)
            && !may_be_caused_by_answer;
        Self {
            error: Box::new(error),
            is_server_side,
        }
    }
}

/// Collects every uploaded file id named across all of a submission's file-typed answers.
///
/// One list for the whole submission, not one per task: a file named by two different task
/// submissions is still a duplicate, and the callers below run their checks against this list in a
/// single batched query rather than one query per task.
fn named_upload_ids(submission: &StudentExerciseSlideSubmission) -> Vec<Uuid> {
    submission
        .exercise_task_submissions
        .iter()
        .flat_map(|task_submission| task_submission.named_file_ids().iter().copied())
        .collect()
}

/// Rejects a file-typed answer naming uploads this user did not make for this exercise, naming none
/// at all, or naming the same upload as another task submission in the same slide submission. Also
/// rejects a JSON answer that names files, before anything is written.
///
/// Unlocked, so [`lock_and_verify_named_uploads`] must repeat it inside the submission transaction.
async fn verify_named_uploads(
    conn: &mut PgConnection,
    exercise_id: Uuid,
    user_id: Uuid,
    submission: &StudentExerciseSlideSubmission,
) -> Result<(), ControllerError> {
    for task_submission in &submission.exercise_task_submissions {
        if let SubmittedAnswer::File {
            file_upload_ids, ..
        } = task_submission.to_submitted_answer()?
        {
            answer_uploads::verify_answer_names_uploads(&file_upload_ids)?;
        }
    }
    let file_upload_ids = named_upload_ids(submission);
    if file_upload_ids.is_empty() {
        return Ok(());
    }
    answer_uploads::verify_uploads_belong_to_exercise(conn, exercise_id, user_id, &file_upload_ids)
        .await
}

/// Re-checks the named uploads under the reaper's row lock, inside the transaction that records the
/// submission and before anything is written to it.
async fn lock_and_verify_named_uploads(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    exercise_id: Uuid,
    user_id: Uuid,
    submission: &StudentExerciseSlideSubmission,
) -> Result<(), ControllerError> {
    let file_upload_ids = named_upload_ids(submission);
    if file_upload_ids.is_empty() {
        return Ok(());
    }
    answer_uploads::lock_and_verify_uploads_are_usable(tx, exercise_id, user_id, &file_upload_ids)
        .await
}

/// A submission the deadline and the tries allow, for [`grade_submission`].
struct AdmittedSubmission {
    exercise: Exercise,
    user_exercise_state: UserExerciseState,
    last_try: bool,
}

/// Checks the deadline and the tries inside [`process_submission`]'s transaction, before the proof
/// is spent.
async fn admit_submission(
    conn: &mut PgConnection,
    user_id: Uuid,
    exercise: Exercise,
    submission: &StudentExerciseSlideSubmission,
) -> Result<AdmittedSubmission, ControllerError> {
    enforce_deadline(conn, &exercise).await?;
    // Held to commit, so that a simultaneous submit counts this one's try.
    models::user_exercise_states::lock_by_user_and_exercise(conn, user_id, exercise.id).await?;

    let (user_exercise_state, last_try) =
        verify_that_user_can_submit(conn, user_id, &exercise, submission.exercise_slide_id).await?;

    // TODO: Should this be an upsert?
    let user_exercise_state = user_exercise_state.ok_or_else(|| {
        ControllerError::new(
            ControllerErrorType::Unauthorized,
            "Missing exercise state.".to_string(),
            None,
        )
    })?;
    Ok(AdmittedSubmission {
        exercise,
        user_exercise_state,
        last_try,
    })
}

/// Grades an admitted submission and trims the result down to what the submitter may see. Runs
/// inside [`process_submission`]'s transaction, after the proof is spent.
async fn grade_submission(
    conn: &mut PgConnection,
    admitted: AdmittedSubmission,
    submission: &StudentExerciseSlideSubmission,
    jwt_key: Arc<JwtKey>,
    file_store: &dyn FileStore,
    app_conf: &ApplicationConfiguration,
) -> Result<StudentExerciseSlideSubmissionResult, GradingFailure> {
    let AdmittedSubmission {
        exercise,
        user_exercise_state,
        last_try,
    } = admitted;
    let mut exercise_with_user_state = ExerciseWithUserState::new(exercise, user_exercise_state)
        .map_err(GradingFailure::of_grading)?;
    let mut result = models::library::grading::grade_user_submission(
        conn,
        &mut exercise_with_user_state,
        submission,
        GradingPolicy::Default,
        models_requests::fetch_service_info,
        models_requests::make_grading_request_sender(jwt_key, app_conf.base_url.clone()),
        file_store,
        app_conf,
    )
    .await
    .map_err(GradingFailure::of_grading)?;

    if exercise_with_user_state.is_exam_exercise() {
        // If exam, we don't want to expose model any grading details.
        result.clear_grading_information();
    }

    let score_given = if let Some(exercise_status) = &result.exercise_status {
        exercise_status.score_given.unwrap_or(0.0)
    } else {
        0.0
    };

    // Model solution spec should only be shown when this is the last try for the current slide or they have gotten full points from the current slide.
    // TODO: this uses points for the whole exercise, change this to slide points when slide grading finalized
    let has_received_full_points = models::exercises::is_full_points(
        score_given,
        exercise_with_user_state.exercise().score_maximum,
    );
    // A failed grading gives the try back, so the last try reveals nothing until it is graded.
    let grading_may_give_try_back = result.exercise_task_submission_results.iter().any(|task| {
        task.grading.as_ref().is_some_and(|grading| {
            matches!(
                grading.grading_progress,
                models::exercises::GradingProgress::Pending
                    | models::exercises::GradingProgress::Failed
            )
        })
    });
    if !has_received_full_points && (!last_try || grading_may_give_try_back) {
        result.clear_model_solution_specs();
    }
    Ok(result)
}

/// Rejects an attempt to answer an exercise that a submit would reject anyway: a passed deadline,
/// no enrolment on the course, a closed exam, a slide other than the user's, or no tries left on it.
///
/// Meant for work a student does *before* submitting, such as uploading an answer's files: those
/// objects occupy the store for days, so they must not be accepted from someone who could never
/// submit them. Submitting re-runs these checks, so this is a gate, not a guarantee.
pub async fn verify_user_can_answer_exercise_slide(
    conn: &mut PgConnection,
    user_id: Uuid,
    exercise: &Exercise,
    slide_id: Uuid,
) -> Result<(), ControllerError> {
    exercise.refuse_if_lti()?;
    enforce_deadline(conn, exercise).await?;
    enforce_chapter_locking(conn, user_id, exercise).await?;
    verify_that_user_can_submit(conn, user_id, exercise, slide_id).await?;
    Ok(())
}

/// The same gate as [`verify_user_can_answer_exercise_slide`] for a caller that has only an
/// exercise id, such as the native client's upload route.
///
/// The try limit is per slide, so without a slide id this can only reject a user who has exhausted
/// *every* slide of the exercise; one who is out of tries on the slide they actually mean to answer
/// still gets through here and is rejected on submit. Everything else is checked in full.
pub async fn verify_user_can_answer_exercise(
    conn: &mut PgConnection,
    user_id: Uuid,
    exercise: &Exercise,
) -> Result<(), ControllerError> {
    exercise.refuse_if_lti()?;
    enforce_deadline(conn, exercise).await?;
    enforce_chapter_locking(conn, user_id, exercise).await?;
    let (course_or_exam_id, _) =
        resolve_course_or_exam_id_for_submitting(conn, user_id, exercise).await?;
    verify_any_slide_has_tries_left(conn, user_id, exercise, course_or_exam_id).await
}

/// Rejects a user who has used up the try limit on every slide of the exercise.
async fn verify_any_slide_has_tries_left(
    conn: &mut PgConnection,
    user_id: Uuid,
    exercise: &Exercise,
    course_or_exam_id: CourseOrExamId,
) -> Result<(), ControllerError> {
    if !is_out_of_tries(conn, user_id, exercise, course_or_exam_id).await? {
        return Ok(());
    }
    tracing::error!(
        user_id = %user_id,
        exercise_id = %exercise.id,
        course_or_exam_id = ?course_or_exam_id,
        "User has run out of tries on every slide of the exercise"
    );
    Err(out_of_tries_error())
}

/// Whether the user has used up the try limit on every slide of the exercise, so no further
/// submission is accepted. Always `false` for an exercise without a try limit or without slides;
/// a slide nobody has submitted to has all its tries left.
pub async fn is_out_of_tries(
    conn: &mut PgConnection,
    user_id: Uuid,
    exercise: &Exercise,
    course_or_exam_id: CourseOrExamId,
) -> models::ModelResult<bool> {
    let Some(max_tries_per_slide) = exercise.try_limit() else {
        return Ok(false);
    };
    let submission_counts =
        models::exercise_slide_submissions::get_exercise_slide_submission_counts_for_exercise_user(
            conn,
            exercise.id,
            course_or_exam_id,
            user_id,
        )
        .await?;
    let slide_ids: Vec<Uuid> =
        models::exercise_slides::get_exercise_slides_by_exercise_id(conn, exercise.id)
            .await?
            .into_iter()
            .map(|slide| slide.id)
            .collect();
    Ok(is_out_of_tries_on_slides(
        &slide_ids,
        max_tries_per_slide,
        &submission_counts,
    ))
}

/// [`is_out_of_tries`] for a caller that already holds the exercise's slide ids and the user's
/// submission counts by slide id.
pub fn is_out_of_tries_on_slides(
    slide_ids: &[Uuid],
    max_tries_per_slide: i64,
    submission_counts: &HashMap<Uuid, i64>,
) -> bool {
    !slide_ids.is_empty()
        && slide_ids
            .iter()
            .all(|slide_id| submission_counts.get(slide_id).unwrap_or(&0) >= &max_tries_per_slide)
}

/// The rejection both try-limit checks report, kept in one place because the message reaches the
/// student verbatim.
fn out_of_tries_error() -> ControllerError {
    controller_err!(BadRequest, "You've run out of tries.".to_string())
        .with_message_key(MessageKey::OutOfTries)
}

/// Whether a student may see the exercise's model solution: full points, the slide's try limit
/// used up, or the course's model-solution settings releasing it by `deadline`, the exercise's
/// effective deadline. Course staff see it regardless; checking that is the caller's.
pub async fn reveals_model_solution(
    conn: &mut PgConnection,
    exercise: &Exercise,
    deadline: Option<DateTime<Utc>>,
    score_given: f32,
    slide_submission_count: i64,
) -> models::ModelResult<bool> {
    if has_earned_model_solution(exercise, score_given, slide_submission_count) {
        return Ok(true);
    }
    let Some(course_id) = exercise.course_id else {
        return Ok(false);
    };
    let settings = models::course_model_solution_settings::get(conn, course_id).await?;
    Ok(reveals_model_solution_by(
        &settings,
        exercise,
        deadline,
        score_given,
        slide_submission_count,
    ))
}

/// [`reveals_model_solution`] with the course's settings already loaded, for deciding many
/// exercises of one course at once.
pub fn reveals_model_solution_by(
    settings: &models::course_model_solution_settings::CourseModelSolutionSettings,
    exercise: &Exercise,
    deadline: Option<DateTime<Utc>>,
    score_given: f32,
    slide_submission_count: i64,
) -> bool {
    has_earned_model_solution(exercise, score_given, slide_submission_count)
        || (exercise.course_id.is_some() && settings.reveals(deadline, Utc::now()))
}

// TODO: this uses points for the whole exercise, change this to slide points when slide grading
// is finalized.
fn has_earned_model_solution(
    exercise: &Exercise,
    score_given: f32,
    slide_submission_count: i64,
) -> bool {
    models::exercises::is_full_points(score_given, exercise.score_maximum)
        || exercise
            .try_limit()
            .is_some_and(|limit| slide_submission_count >= limit)
}

/// Rejects answering, or reviewing, in a chapter the user has not unlocked yet, or has already
/// locked, on courses that use chapter locking. Every submit, upload and peer or self review route
/// calls it. Decides from the derived statuses and stores nothing.
pub(crate) async fn enforce_chapter_locking(
    conn: &mut PgConnection,
    user_id: Uuid,
    exercise: &Exercise,
) -> Result<(), ControllerError> {
    use models::user_chapter_locking_statuses::{ChapterLockingStatus, ChapterStatusWithLock};
    let Some(chapter_id) = exercise.chapter_id else {
        return Ok(());
    };
    let course_id = match exercise.course_id {
        Some(course_id) => course_id,
        None => models::chapters::get_course_id(conn, chapter_id).await?,
    };
    let course = models::courses::get_course(conn, course_id).await?;
    if !course.chapter_locking_enabled {
        return Ok(());
    }
    let (status, lock) =
        match models::user_chapter_locking_statuses::get_or_derive_all_with_locks_for_course(
            conn, user_id, &course,
        )
        .await?
        .remove(&chapter_id)
        {
            Some(ChapterStatusWithLock { lock: None, .. }) => return Ok(()),
            Some(ChapterStatusWithLock { status, lock }) => (status, lock),
            None => (ChapterLockingStatus::NotUnlockedYet, None),
        };
    let key = match status {
        ChapterLockingStatus::CompletedAndLocked => MessageKey::ChapterCompletedAndLocked,
        ChapterLockingStatus::Unlocked | ChapterLockingStatus::NotUnlockedYet => {
            MessageKey::ChapterNotUnlockedYet
        }
    };
    Err(controller_err!(Forbidden, chapter_lock_message(lock.as_ref())).with_message_key(key))
}

/// The submit refusal's text for the chapter's `lock`, as the client API reports it; `None` for a
/// chapter missing from the course's derived statuses.
fn chapter_lock_message(
    lock: Option<&models::user_chapter_locking_statuses::ChapterLock>,
) -> String {
    use models::user_chapter_locking_statuses::ChapterLock;
    match lock {
        Some(ChapterLock::ClosedByTeacher) => {
            "Your teacher has closed this chapter for you.".to_string()
        }
        Some(ChapterLock::RequiresPreviousCompleted {
            chapter: Some(chapter),
        }) => format!(
            "Complete and lock chapter {}: {} to unlock exercises in this chapter.",
            chapter.chapter_number, chapter.name
        ),
        Some(ChapterLock::RequiresPoints {
            chapter,
            points_required,
            points_given,
        }) => format!(
            "This chapter is not open yet. Get {points_required} points in chapter {}: {} to open it; you have {points_given}.",
            chapter.chapter_number, chapter.name
        ),
        Some(ChapterLock::RequiresPreviousCompleted { chapter: None }) => {
            "Complete and lock the previous chapters to unlock exercises in this chapter."
                .to_string()
        }
        Some(ChapterLock::LockedByStudent) => {
            "The current chapter is locked, and you can no longer submit exercises.".to_string()
        }
        None => "This chapter is not open yet.".to_string(),
    }
}

/// Returns an error if the chapter's or exercise's deadline has passed.
async fn enforce_deadline(
    conn: &mut PgConnection,
    exercise: &Exercise,
) -> Result<(), ControllerError> {
    if models::exercises::submission_deadline_has_passed(conn, exercise, Utc::now()).await? {
        return Err(
            controller_err!(BadRequest, "Exercise deadline passed.".to_string())
                .with_message_key(MessageKey::DeadlinePassed),
        );
    }

    Ok(())
}

/// Resolves the course instance or exam a submission would be recorded against, and rejects a
/// submission the user may not make at all: not enrolled on the course, past the exam's window, or
/// to an exercise locked for the user. Also returns the user's exercise state, if there is one.
///
/// Does not check the try limit, which is per slide; see the two callers for that.
async fn resolve_course_or_exam_id_for_submitting(
    conn: &mut PgConnection,
    user_id: Uuid,
    exercise: &Exercise,
) -> Result<(CourseOrExamId, Option<UserExerciseState>), ControllerError> {
    let course_id_or_exam_id: CourseOrExamId = if let Some(course_id) = exercise.course_id {
        // If submitting for a course, there should be existing course settings that dictate which
        // instance the user is on.
        let settings = models::user_course_settings::get_user_course_settings_by_course_id(
            conn, user_id, course_id,
        )
        .await?;
        if let Some(settings) = settings {
            let token = authorize(conn, Act::View, Some(user_id), Res::Course(course_id)).await?;
            token.authorized_ok(CourseOrExamId::Course(settings.current_course_id))
        } else {
            Err(ControllerError::new(
                ControllerErrorType::Unauthorized,
                "User is not enrolled on this course.".to_string(),
                None,
            ))
        }
    } else if let Some(exam_id) = exercise.exam_id {
        // If submitting for an exam, make sure that user's time is not up.
        if models::exams::verify_exam_submission_can_be_made(conn, exam_id, user_id).await? {
            let token = authorize(conn, Act::View, Some(user_id), Res::Exam(exam_id)).await?;
            token.authorized_ok(CourseOrExamId::Exam(exam_id))
        } else {
            Err(ControllerError::new(
                ControllerErrorType::Unauthorized,
                "Submissions for this exam are no longer accepted.".to_string(),
                None,
            ))
        }
    } else {
        // On database level this scenario is impossible.
        Err(ControllerError::new(
            ControllerErrorType::InternalServerError,
            "Exam doesn't belong to either a course nor exam.".to_string(),
            None,
        ))
    }?
    .data;
    let state =
        verify_exercise_accepts_submissions(conn, user_id, exercise.id, course_id_or_exam_id)
            .await?;
    Ok((course_id_or_exam_id, state))
}

/// Rejects a user whose exercise state takes no more answers, the rule the course material's submit
/// button follows. A teacher unlocking the chapter does not lift it; resetting the exercise does.
async fn verify_exercise_accepts_submissions(
    conn: &mut PgConnection,
    user_id: Uuid,
    exercise_id: Uuid,
    course_or_exam_id: CourseOrExamId,
) -> Result<Option<UserExerciseState>, ControllerError> {
    let state = models::user_exercise_states::get_user_exercise_state_if_exists(
        conn,
        user_id,
        exercise_id,
        course_or_exam_id,
    )
    .await?;
    if state
        .as_ref()
        .is_some_and(|s| !s.reviewing_stage.accepts_submissions())
    {
        return Err(controller_err!(
            Forbidden,
            "This exercise is locked for you and takes no more submissions.".to_string()
        )
        .with_message_key(MessageKey::ExerciseLocked));
    }
    Ok(state)
}

/// The gate a submit runs: everything [`resolve_course_or_exam_id_for_submitting`] rejects, a
/// slide other than the one selected for the user, and the per-slide try limit.
///
/// Returns the state to store the submission with, and whether this would be the user's last try on
/// the slide, which decides whether the model solution may be revealed.
async fn verify_that_user_can_submit(
    conn: &mut PgConnection,
    user_id: Uuid,
    exercise: &Exercise,
    slide_id: Uuid,
) -> Result<(Option<UserExerciseState>, bool), ControllerError> {
    let mut last_try = false;
    let (course_id_or_exam_id, user_exercise_state) =
        resolve_course_or_exam_id_for_submitting(conn, user_id, exercise).await?;
    // The submission is stored on the selected slide, so the tries must be counted on it too.
    if user_exercise_state
        .as_ref()
        .and_then(|state| state.selected_exercise_slide_id)
        .is_some_and(|selected| selected != slide_id)
    {
        return Err(controller_err!(
            BadRequest,
            "The answer is for a slide you were not given".to_string()
        )
        .with_message_key(MessageKey::WrongExerciseSlide));
    }
    if let Some(max_tries_per_slide) = exercise.try_limit() {
        // check if the user has attempts remaining
        let slide_id_to_submissions_count =
                models::exercise_slide_submissions::get_exercise_slide_submission_counts_for_exercise_user(
                    conn,
                    exercise.id,
                    course_id_or_exam_id,
                    user_id,
                )
                .await?;

        let count = slide_id_to_submissions_count.get(&slide_id).unwrap_or(&0);
        if count >= &max_tries_per_slide {
            tracing::error!(
                user_id = %user_id,
                exercise_id = %exercise.id,
                slide_id = %slide_id,
                course_or_exam_id = ?course_id_or_exam_id,
                current_try_count = %count,
                max_tries_per_slide = %max_tries_per_slide,
                limit_number_of_tries = %exercise.limit_number_of_tries,
                "User has run out of tries for exercise slide submission"
            );
            return Err(out_of_tries_error());
        }
        if count + 1 >= max_tries_per_slide {
            last_try = true;
        }
    }
    Ok((user_exercise_state, last_try))
}

#[cfg(test)]
mod model_solution_tests {
    use super::*;

    fn exercise_with(
        score_maximum: i32,
        limit_number_of_tries: bool,
        max_tries_per_slide: Option<i32>,
    ) -> Exercise {
        let now = Utc::now();
        Exercise {
            id: Uuid::new_v4(),
            created_at: now,
            updated_at: now,
            name: "Test exercise".to_string(),
            course_id: Some(Uuid::new_v4()),
            exam_id: None,
            page_id: Uuid::new_v4(),
            chapter_id: None,
            deadline: None,
            deleted_at: None,
            score_maximum,
            order_number: 0,
            copied_from: None,
            max_tries_per_slide,
            limit_number_of_tries,
            needs_peer_review: false,
            needs_self_review: false,
            use_course_default_peer_or_self_review_config: false,
            exercise_language_group_id: None,
            teacher_reviews_answer_after_locking: false,
            uses_lti_tool: false,
        }
    }

    #[test]
    fn model_solution_hidden_until_full_points() {
        let ex = exercise_with(5, false, None);
        assert!(!has_earned_model_solution(&ex, 0.0, 3));
        assert!(!has_earned_model_solution(&ex, 4.0, 99));
        assert!(has_earned_model_solution(&ex, 5.0, 0));
        // Floating-point full points still count via the epsilon comparison.
        assert!(has_earned_model_solution(&ex, 4.99995, 0));
    }

    #[test]
    fn model_solution_revealed_when_out_of_tries() {
        let ex = exercise_with(5, true, Some(3));
        assert!(!has_earned_model_solution(&ex, 0.0, 2));
        assert!(has_earned_model_solution(&ex, 0.0, 3));
        assert!(has_earned_model_solution(&ex, 0.0, 4));
    }

    #[test]
    fn out_of_tries_ignored_when_limit_disabled() {
        let ex = exercise_with(5, false, Some(3));
        assert!(!has_earned_model_solution(&ex, 0.0, 100));
    }
}

#[cfg(test)]
mod free_retry_tests {
    use super::*;

    fn is_server_side(error_type: models::ModelErrorType) -> bool {
        GradingFailure::of_grading(models::ModelError::new(
            error_type,
            "Grading failed".to_string(),
            None,
        ))
        .is_server_side
    }

    fn grading_failure(status_code: u16) -> models::ModelErrorType {
        models::ModelErrorType::HttpRequest {
            status_code,
            response_body: String::new(),
        }
    }

    fn transport_failure(error_type: models::error::HttpErrorType) -> models::ModelErrorType {
        models::ModelErrorType::HttpError {
            error_type,
            reason: String::new(),
            status_code: None,
            response_body: None,
        }
    }

    #[test]
    fn only_failures_the_answer_cannot_cause_earn_a_free_retry() {
        use models::error::HttpErrorType;
        assert!(is_server_side(transport_failure(
            HttpErrorType::ConnectionFailed
        )));
        assert!(!is_server_side(transport_failure(HttpErrorType::Timeout)));
        assert!(!is_server_side(transport_failure(
            HttpErrorType::ResponseDecodeFailed
        )));
        assert!(is_server_side(grading_failure(502)));
        assert!(is_server_side(grading_failure(503)));
        assert!(!is_server_side(grading_failure(500)));
        assert!(!is_server_side(grading_failure(400)));
        assert!(!is_server_side(grading_failure(422)));
        assert!(!is_server_side(models::ModelErrorType::InvalidRequest));
        assert!(
            !GradingFailure::from(controller_err!(BadRequest, "Deadline passed".to_string()))
                .is_server_side
        );
    }
}

/// A submit with a file-typed answer: the checks that decide whether a student may claim the
/// uploads they name, and the rows a claim that passes leaves behind.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_helper::*;
    use chrono::Duration;
    use models::exercise_answer_uploads::AnswerUploadOrigin;
    use models::exercise_task_gradings::ExerciseTaskGradingResult;
    use models::exercise_task_submissions::{AnswerFile, AnswerKind};
    use models::exercises::GradingProgress;
    use models::library::grading::{
        StudentExerciseTaskSubmission, StudentExerciseTaskSubmissionResult,
    };
    use sqlx::Connection;
    use std::sync::{Arc, Mutex};

    /// The ids one fixture course's submits are made against.
    #[derive(Clone, Copy)]
    struct Fixture {
        user: Uuid,
        course: Uuid,
        chapter: Uuid,
        page: Uuid,
        exercise: Uuid,
        slide: Uuid,
        task: Uuid,
    }

    /// Registers an exercise service under a slug of its own and a task of that type, so the
    /// grading hop lands on `internal_url` rather than on whatever another test registered.
    async fn insert_graded_task(
        conn: &mut PgConnection,
        slide: Uuid,
        internal_url: String,
        order_number: i32,
    ) -> Uuid {
        let slug = format!("submit-test-{}", Uuid::new_v4());
        let service = models::exercise_services::insert_exercise_service(
            conn,
            &models::exercise_services::ExerciseServiceNewOrUpdate {
                name: slug.clone(),
                slug: slug.clone(),
                public_url: "http://example.com/api/service".to_string(),
                internal_url: Some(internal_url),
                max_reprocessing_submissions_at_once: 1,
                is_global_admin_only: false,
                is_experimental: false,
            },
        )
        .await
        .expect("exercise service");
        models::exercise_service_info::insert(
            conn,
            &models::exercise_service_info::PathInfo {
                exercise_service_id: service.id,
                user_interface_iframe_path: "/iframe".to_string(),
                grade_endpoint_path: "/grade".to_string(),
                public_spec_endpoint_path: "/public-spec".to_string(),
                model_solution_spec_endpoint_path: "/model-solution".to_string(),
                has_custom_view: false,
                supports_native_client: false,
                produces_file_answers: false,
                declares_spec_files: false,
            },
        )
        .await
        .expect("service info");
        models::exercise_tasks::insert(
            conn,
            models::PKeyPolicy::Generate,
            models::exercise_tasks::NewExerciseTask {
                exercise_slide_id: slide,
                exercise_type: slug,
                assignment: vec![],
                public_spec: Some(serde_json::Value::Null),
                private_spec: Some(serde_json::Value::Null),
                model_solution_spec: Some(serde_json::Value::Null),
                order_number,
            },
        )
        .await
        .expect("exercise task")
    }

    /// Everything a submit needs beyond the ids: the enrollment and the `user_exercise_states` row
    /// with the answered slide selected, both written when a student opens the exercise.
    async fn enroll_and_open(
        conn: &mut PgConnection,
        user: Uuid,
        course: Uuid,
        instance: Uuid,
        exercise: Uuid,
        slide: Uuid,
    ) {
        models::course_instance_enrollments::insert_enrollment_and_set_as_current(
            conn,
            models::course_instance_enrollments::NewCourseInstanceEnrollment {
                course_id: course,
                user_id: user,
                course_instance_id: instance,
            },
        )
        .await
        .expect("enrollment");
        models::user_exercise_states::upsert_selected_exercise_slide_id(
            conn,
            user,
            exercise,
            Some(course),
            None,
            Some(slide),
        )
        .await
        .expect("exercise state");
    }

    /// A file the student uploaded for `exercise`, bound to them the way the IFrame upload route
    /// binds it.
    async fn bind_upload(conn: &mut PgConnection, exercise: Uuid, user: Uuid, name: &str) -> Uuid {
        let file_id = models::file_uploads::insert(
            conn,
            name,
            &format!("exercise-answer-uploads/{}", Uuid::new_v4()),
            "application/octet-stream",
            Some(user),
            Some(3),
        )
        .await
        .expect("file upload");
        models::exercise_answer_uploads::insert_many(
            conn,
            exercise,
            user,
            &[file_id],
            AnswerUploadOrigin::Iframe,
        )
        .await
        .expect("binding");
        file_id
    }

    fn file_answer(exercise_task_id: Uuid, data_files: Vec<Uuid>) -> StudentExerciseTaskSubmission {
        StudentExerciseTaskSubmission::files(
            exercise_task_id,
            data_files,
            Some(serde_json::json!({ "plugin": "said so" })),
        )
    }

    async fn submit(
        conn: &mut PgConnection,
        fixture: &Fixture,
        answer: StudentExerciseTaskSubmission,
        file_store: &dyn FileStore,
    ) -> Result<models::library::grading::StudentExerciseSlideSubmissionResult, ControllerError>
    {
        let exercise = models::exercises::get_by_id(conn, fixture.exercise)
            .await
            .expect("exercise");
        process_submission(
            conn,
            fixture.user,
            exercise,
            &StudentExerciseSlideSubmission {
                exercise_slide_id: fixture.slide,
                exercise_task_submissions: vec![answer],
            },
            &crate::domain::answer_proof::test_support::gate(),
            Arc::new(crate::domain::models_requests::JwtKey::test_key()),
            file_store,
            &init_app_conf().expect("app conf"),
        )
        .await
    }

    async fn slide_submission_count(conn: &mut PgConnection, exercise: Uuid, user: Uuid) -> u32 {
        models::exercise_slide_submissions::exercise_slide_submission_count_with_exercise_and_user_ids(conn, exercise, user)
            .await
            .expect("count")
    }

    async fn answer_kind_of(conn: &mut PgConnection, submission: Uuid) -> AnswerKind {
        models::exercise_task_submissions::get_answer_kind(conn, submission)
            .await
            .expect("answer kind")
    }

    async fn recorded_files(conn: &mut PgConnection, submission: Uuid) -> Vec<(Uuid, i32)> {
        models::exercise_task_submission_files::get_positions_by_task_submission_id(
            conn, submission,
        )
        .await
        .expect("submission files")
    }

    async fn binding_id_of(conn: &mut PgConnection, file_upload_id: Uuid) -> Uuid {
        models::exercise_answer_uploads::get_id_by_file_upload_id(conn, file_upload_id)
            .await
            .expect("binding id")
    }

    async fn reap(conn: &mut PgConnection, file_upload_id: Uuid) {
        models::exercise_answer_uploads::delete_by_file_upload_id(conn, file_upload_id)
            .await
            .expect("reap");
    }

    fn stub_grading() -> ExerciseTaskGradingResult {
        ExerciseTaskGradingResult {
            grading_progress: GradingProgress::FullyGraded,
            score_given: 1.0,
            score_maximum: 1,
            feedback_text: Some("graded by the stub".to_string()),
            feedback_json: None,
            set_user_variables: None,
        }
    }

    struct StubState {
        grade_requests: Mutex<Vec<serde_json::Value>>,
        /// When set, the grading hop waits for a permit before answering, holding the submission
        /// transaction — and therefore the upload's row lock — open for as long as the test wants.
        hold_grading: Option<Arc<tokio::sync::Semaphore>>,
        /// The points the stub gives, out of one.
        score_given: Mutex<f32>,
    }

    async fn stub_grade(
        state: web::Data<StubState>,
        body: web::Json<serde_json::Value>,
    ) -> HttpResponse {
        state
            .grade_requests
            .lock()
            .expect("stub lock")
            .push(body.into_inner());
        if let Some(hold) = &state.hold_grading {
            hold.acquire().await.expect("hold permit").forget();
        }
        HttpResponse::Ok().json(ExerciseTaskGradingResult {
            score_given: *state.score_given.lock().expect("stub lock"),
            ..stub_grading()
        })
    }

    /// Serves the grading endpoint on a real socket and returns its base URL. HTTP rather than an
    /// in-process shortcut because the hop happens inside the submission transaction, which is what
    /// the reap race turns on.
    fn start_exercise_service_stub(state: Arc<StubState>) -> String {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        let port = listener.local_addr().expect("local addr").port();
        let server = actix_web::HttpServer::new(move || {
            actix_web::App::new()
                .app_data(web::Data::from(state.clone()))
                .route("/grade", web::post().to(stub_grade))
        })
        .workers(1)
        .disable_signals()
        .listen(listener)
        .expect("listen")
        .run();
        actix_web::rt::spawn(server);
        format!("http://127.0.0.1:{port}")
    }

    /// A rejected submit must leave nothing behind: a check that ran after the insert would pass a
    /// status-only assertion while persisting the answer anyway.
    async fn assert_rejected_without_a_submission(
        conn: &mut PgConnection,
        fixture: &Fixture,
        answer: StudentExerciseTaskSubmission,
        expected_message_key: &str,
    ) {
        let store = temp_file_store();
        let error = submit(conn, fixture, answer, &store)
            .await
            .expect_err("the submit must be rejected");
        assert_eq!(message_key_of(&error), expected_message_key);
        assert_eq!(
            slide_submission_count(conn, fixture.exercise, fixture.user).await,
            0
        );
    }

    macro_rules! fixture {
        ($tx:ident, $fixture:ident) => {
            fixture!($tx, $fixture, _state);
        };
        ($tx:ident, $fixture:ident, $state:ident) => {
            let $state = Arc::new(StubState {
                grade_requests: Mutex::new(Vec::new()),
                hold_grading: None,
                score_given: Mutex::new(1.0),
            });
            let url = start_exercise_service_stub($state.clone());
            insert_data!(:$tx, user: user, :org, course: course, instance: instance, :course_module, chapter: chapter, page: page, exercise: exercise, slide: slide, task: _unservable);
            let task = insert_graded_task($tx.as_mut(), slide, url, 1).await;
            enroll_and_open($tx.as_mut(), user, course, instance.id, exercise, slide).await;
            let $fixture = Fixture {
                user,
                course,
                chapter,
                page,
                exercise,
                slide,
                task,
            };
        };
    }

    #[actix_web::test]
    async fn naming_another_users_upload_is_rejected_and_creates_no_submission() {
        fixture!(tx, fixture);
        let stranger = models::users::insert(
            tx.as_mut(),
            models::PKeyPolicy::Generate,
            &format!("{}@example.com", Uuid::new_v4()),
            None,
            None,
        )
        .await
        .expect("stranger");
        let theirs = bind_upload(tx.as_mut(), fixture.exercise, stranger, "theirs.txt").await;

        assert_rejected_without_a_submission(
            tx.as_mut(),
            &fixture,
            file_answer(fixture.task, vec![theirs]),
            "unknown_upload",
        )
        .await;
        tx.rollback().await;
    }

    #[actix_web::test]
    async fn naming_another_exercises_upload_is_rejected_and_creates_no_submission() {
        fixture!(tx, fixture);
        let other_exercise = models::exercises::insert(
            tx.as_mut(),
            models::PKeyPolicy::Generate,
            fixture.course,
            "other",
            fixture.page,
            fixture.chapter,
            1,
        )
        .await
        .expect("second exercise");
        let elsewhere =
            bind_upload(tx.as_mut(), other_exercise, fixture.user, "elsewhere.txt").await;

        assert_rejected_without_a_submission(
            tx.as_mut(),
            &fixture,
            file_answer(fixture.task, vec![elsewhere]),
            "unknown_upload",
        )
        .await;
        tx.rollback().await;
    }

    #[actix_web::test]
    async fn naming_the_same_upload_twice_is_rejected() {
        fixture!(tx, fixture);
        let file = bind_upload(tx.as_mut(), fixture.exercise, fixture.user, "once.txt").await;

        assert_rejected_without_a_submission(
            tx.as_mut(),
            &fixture,
            file_answer(fixture.task, vec![file, file]),
            "duplicate_upload",
        )
        .await;
        tx.rollback().await;
    }

    /// Distinctness is a property of the whole slide submission, not of one task's file list: two
    /// task submissions in the same slide submission naming the same upload must be rejected the
    /// same way as one task naming it twice.
    #[actix_web::test]
    async fn naming_the_same_upload_from_two_different_tasks_is_rejected() {
        fixture!(tx, fixture, state);
        let other_task = insert_graded_task(
            tx.as_mut(),
            fixture.slide,
            start_exercise_service_stub(state.clone()),
            2,
        )
        .await;
        let file = bind_upload(tx.as_mut(), fixture.exercise, fixture.user, "shared.txt").await;
        let store = temp_file_store();
        let exercise = models::exercises::get_by_id(tx.as_mut(), fixture.exercise)
            .await
            .expect("exercise");

        let error = process_submission(
            tx.as_mut(),
            fixture.user,
            exercise,
            &StudentExerciseSlideSubmission {
                exercise_slide_id: fixture.slide,
                exercise_task_submissions: vec![
                    file_answer(fixture.task, vec![file]),
                    file_answer(other_task, vec![file]),
                ],
            },
            &crate::domain::answer_proof::test_support::gate(),
            Arc::new(crate::domain::models_requests::JwtKey::test_key()),
            &store,
            &init_app_conf().expect("app conf"),
        )
        .await
        .expect_err("naming the same upload from two tasks must be rejected");
        assert_eq!(message_key_of(&error), "duplicate_upload");
        assert_eq!(
            slide_submission_count(tx.as_mut(), fixture.exercise, fixture.user).await,
            0
        );
        assert!(
            state.grade_requests.lock().expect("stub lock").is_empty(),
            "the answer must be refused at the edge, before the exercise service is asked anything"
        );
        tx.rollback().await;
    }

    /// A file answer naming nothing is malformed rather than empty: presence of the field is the
    /// discriminator, so the degenerate case has to be an error and not an ambiguity.
    #[actix_web::test]
    async fn a_file_answer_naming_no_files_is_refused() {
        use actix_web::ResponseError;
        use actix_web::http::StatusCode;
        fixture!(tx, fixture, state);
        let store = temp_file_store();

        let error = submit(
            tx.as_mut(),
            &fixture,
            file_answer(fixture.task, vec![]),
            &store,
        )
        .await
        .expect_err("a file answer naming nothing must be refused");
        assert_eq!(error.status_code(), StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            slide_submission_count(tx.as_mut(), fixture.exercise, fixture.user).await,
            0
        );
        assert!(
            state.grade_requests.lock().expect("stub lock").is_empty(),
            "the answer must be refused at the edge, before the exercise service is asked anything"
        );
        tx.rollback().await;
    }

    #[actix_web::test]
    async fn naming_a_reaped_upload_is_rejected_as_expired() {
        fixture!(tx, fixture);
        let file = bind_upload(tx.as_mut(), fixture.exercise, fixture.user, "gone.txt").await;
        reap(tx.as_mut(), file).await;

        assert_rejected_without_a_submission(
            tx.as_mut(),
            &fixture,
            file_answer(fixture.task, vec![file]),
            "upload_expired",
        )
        .await;
        tx.rollback().await;
    }

    /// The happy path: the answer lands file-typed, the files land in the order the plugin named
    /// them rather than the order they were uploaded in, the plugin's metadata lands in `data_json`,
    /// and the result hands all of it back as `AnswerData::File`.
    #[actix_web::test]
    async fn a_legitimate_file_answer_lands_ordered_with_its_metadata() {
        fixture!(tx, fixture);
        let first = bind_upload(tx.as_mut(), fixture.exercise, fixture.user, "first.txt").await;
        let second = bind_upload(tx.as_mut(), fixture.exercise, fixture.user, "second.txt").await;
        let named = vec![second, first];
        let store = temp_file_store();

        let result = submit(
            tx.as_mut(),
            &fixture,
            file_answer(fixture.task, named.clone()),
            &store,
        )
        .await
        .expect("the submit must be accepted");

        let submission = result
            .exercise_task_submission_results
            .into_iter()
            .next()
            .expect("one task submission")
            .submission;
        assert_eq!(
            answer_kind_of(tx.as_mut(), submission.id).await,
            AnswerKind::File
        );
        assert_eq!(
            recorded_files(tx.as_mut(), submission.id).await,
            vec![(second, 0), (first, 1)]
        );
        assert_eq!(submission.answer_kind, AnswerKind::File);
        let files = submission
            .data_files
            .expect("a file answer comes back with its files");
        assert_eq!(
            files.iter().map(|file| file.id).collect::<Vec<_>>(),
            named,
            "the plugin's order is the answer, not ours to sort"
        );
        assert_eq!(
            files
                .iter()
                .map(|file: &AnswerFile| file.name.as_str())
                .collect::<Vec<_>>(),
            vec!["second.txt", "first.txt"]
        );
        assert_eq!(
            submission.data_json,
            Some(serde_json::json!({ "plugin": "said so" }))
        );
        tx.rollback().await;
    }

    #[actix_web::test]
    async fn an_lti_exercise_takes_no_answers_uploads_or_snapshots() {
        use actix_web::ResponseError;
        use actix_web::http::StatusCode;
        fixture!(tx, fixture, state);
        models::test_helper::use_lti_tool_in_exercise(tx.as_mut(), fixture.exercise).await;
        let exercise = models::exercises::get_by_id(tx.as_mut(), fixture.exercise)
            .await
            .expect("exercise");

        let submitted = submit_for_slide(tx.as_mut(), &fixture, fixture.slide)
            .await
            .map(|_| ());
        let slide_upload = verify_user_can_answer_exercise_slide(
            tx.as_mut(),
            fixture.user,
            &exercise,
            fixture.slide,
        )
        .await;
        let upload = verify_user_can_answer_exercise(tx.as_mut(), fixture.user, &exercise).await;
        let snapshot = crate::domain::exercise_services::answer_snapshots::authorize_snapshotting(
            tx.as_mut(),
            fixture.user,
            &exercise,
        )
        .await
        .map(|_| ());
        for refused in [submitted, slide_upload, upload, snapshot] {
            let error = refused.expect_err("an LTI exercise must be refused");
            assert_eq!(error.status_code(), StatusCode::UNPROCESSABLE_ENTITY);
            assert!(error.to_string().contains("external tool"), "{error}");
        }
        assert_eq!(
            slide_submission_count(tx.as_mut(), fixture.exercise, fixture.user).await,
            0
        );
        assert!(state.grade_requests.lock().expect("stub lock").is_empty());
        tx.rollback().await;
    }

    async fn limit_tries(conn: &mut PgConnection, exercise: Uuid, max_tries: i32) {
        models::exercises::set_try_limit(conn, exercise, true, Some(max_tries))
            .await
            .expect("try limit");
    }

    /// Moves the fixture's exercise into a running exam the user has started and opened it in.
    async fn move_to_running_exam(conn: &mut PgConnection, fixture: &Fixture) -> Uuid {
        let organization_id = models::courses::get_course(conn, fixture.course)
            .await
            .expect("course")
            .organization_id;
        let exam = models::exams::insert(
            conn,
            models::PKeyPolicy::Generate,
            &models::exams::NewExam {
                name: "Exam".to_string(),
                starts_at: Some(Utc::now() - Duration::hours(1)),
                ends_at: Some(Utc::now() + Duration::hours(1)),
                time_minutes: 60,
                organization_id,
                minimum_points_treshold: 0,
                grade_manually: false,
            },
        )
        .await
        .expect("exam");
        models::pages::insert_exam_page(
            conn,
            exam,
            models::pages::NewPage {
                exercises: vec![],
                exercise_slides: vec![],
                exercise_tasks: vec![],
                content: vec![],
                url_path: String::new(),
                title: "Exam".to_string(),
                course_id: None,
                exam_id: Some(exam),
                chapter_id: None,
                front_page_of_chapter_id: None,
                content_search_language: None,
                hidden: false,
            },
            fixture.user,
        )
        .await
        .expect("exam page");
        models::exercises::move_to_exam_for_tests(conn, fixture.exercise, exam)
            .await
            .expect("move the exercise into the exam");
        models::exams::enroll(conn, exam, fixture.user, false)
            .await
            .expect("start the exam");
        models::user_exercise_states::upsert_selected_exercise_slide_id(
            conn,
            fixture.user,
            fixture.exercise,
            None,
            Some(exam),
            Some(fixture.slide),
        )
        .await
        .expect("exercise state");
        exam
    }

    /// Submits a JSON answer to the fixture's task, claiming it is for `slide`.
    async fn submit_for_slide(
        conn: &mut PgConnection,
        fixture: &Fixture,
        slide: Uuid,
    ) -> Result<models::library::grading::StudentExerciseSlideSubmissionResult, ControllerError>
    {
        let exercise = models::exercises::get_by_id(conn, fixture.exercise)
            .await
            .expect("exercise");
        process_submission(
            conn,
            fixture.user,
            exercise,
            &StudentExerciseSlideSubmission {
                exercise_slide_id: slide,
                exercise_task_submissions: vec![StudentExerciseTaskSubmission::json(
                    fixture.task,
                    serde_json::json!({}),
                )],
            },
            &crate::domain::answer_proof::test_support::gate(),
            Arc::new(crate::domain::models_requests::JwtKey::test_key()),
            &temp_file_store(),
            &init_app_conf().expect("app conf"),
        )
        .await
    }

    /// Uses the only try on the fixture's slide, then checks that no slide id gets another one.
    async fn assert_only_one_try(conn: &mut PgConnection, fixture: &Fixture) {
        let unselected_slide = models::exercise_slides::insert(
            conn,
            models::PKeyPolicy::Generate,
            fixture.exercise,
            1,
        )
        .await
        .expect("second slide");
        submit_for_slide(conn, fixture, fixture.slide)
            .await
            .expect("the first try must be accepted");

        for (slide, expected_message_key) in [
            (fixture.slide, "out_of_tries"),
            (unselected_slide, "wrong_exercise_slide"),
            (Uuid::new_v4(), "wrong_exercise_slide"),
        ] {
            let error = submit_for_slide(conn, fixture, slide)
                .await
                .expect_err("a submit past the try limit must be rejected");
            assert_eq!(message_key_of(&error), expected_message_key);
            assert_eq!(
                slide_submission_count(conn, fixture.exercise, fixture.user).await,
                1
            );
        }
    }

    #[actix_web::test]
    async fn naming_another_slide_does_not_bypass_the_try_limit() {
        fixture!(tx, fixture);
        limit_tries(tx.as_mut(), fixture.exercise, 1).await;
        assert_only_one_try(tx.as_mut(), &fixture).await;
        tx.rollback().await;
    }

    #[actix_web::test]
    async fn naming_another_slide_does_not_bypass_the_try_limit_of_an_exam() {
        fixture!(tx, fixture);
        move_to_running_exam(tx.as_mut(), &fixture).await;
        limit_tries(tx.as_mut(), fixture.exercise, 1).await;
        assert_only_one_try(tx.as_mut(), &fixture).await;
        tx.rollback().await;
    }

    /// The other slide's submissions must not count against the selected one.
    #[actix_web::test]
    async fn each_slide_of_an_exercise_has_its_own_tries() {
        fixture!(tx, fixture, state);
        limit_tries(tx.as_mut(), fixture.exercise, 1).await;
        submit_for_slide(tx.as_mut(), &fixture, fixture.slide)
            .await
            .expect("the try on the first slide");
        let slide = models::exercise_slides::insert(
            tx.as_mut(),
            models::PKeyPolicy::Generate,
            fixture.exercise,
            1,
        )
        .await
        .expect("second slide");
        let url = start_exercise_service_stub(state.clone());
        let task = insert_graded_task(tx.as_mut(), slide, url, 1).await;
        models::user_exercise_states::upsert_selected_exercise_slide_id(
            tx.as_mut(),
            fixture.user,
            fixture.exercise,
            Some(fixture.course),
            None,
            Some(slide),
        )
        .await
        .expect("select the second slide");
        let on_second_slide = Fixture {
            slide,
            task,
            ..fixture
        };

        submit_for_slide(tx.as_mut(), &on_second_slide, slide)
            .await
            .expect("the try on the second slide");
        let error = submit_for_slide(tx.as_mut(), &on_second_slide, slide)
            .await
            .expect_err("the second slide's only try is used");
        assert_eq!(message_key_of(&error), "out_of_tries");
        tx.rollback().await;
    }

    /// A committed [`Fixture`] whose grading waits for the returned permits.
    async fn committed_fixture() -> (Fixture, Arc<StubState>, Arc<tokio::sync::Semaphore>) {
        let hold = Arc::new(tokio::sync::Semaphore::new(0));
        let state = Arc::new(StubState {
            grade_requests: Mutex::new(Vec::new()),
            hold_grading: Some(hold.clone()),
            score_given: Mutex::new(1.0),
        });
        let url = start_exercise_service_stub(state.clone());
        let mut conn = IsolatedConn::init().await;
        let mut tx = conn.begin().await;
        insert_data!(tx: tx; user: user, :org, course: course, instance: instance, :course_module, chapter: chapter, page: page, exercise: exercise, slide: slide, task: _unservable);
        let task = insert_graded_task(tx.as_mut(), slide, url, 1).await;
        enroll_and_open(tx.as_mut(), user, course, instance.id, exercise, slide).await;
        tx.commit().await;
        let fixture = Fixture {
            user,
            course,
            chapter,
            page,
            exercise,
            slide,
            task,
        };
        (fixture, state, hold)
    }

    async fn isolated_connection() -> PgConnection {
        PgConnection::connect(&isolated_database_url().await)
            .await
            .expect("connection")
    }

    type SubmitResult =
        Result<models::library::grading::StudentExerciseSlideSubmissionResult, ControllerError>;

    /// Submits on a connection of its own.
    fn spawn_submit(fixture: Fixture) -> actix_web::rt::task::JoinHandle<SubmitResult> {
        actix_web::rt::spawn(async move {
            let mut conn = isolated_connection().await;
            submit_for_slide(&mut conn, &fixture, fixture.slide).await
        })
    }

    /// Waits up to a second for `count` answers to be sent for grading and returns how many were.
    async fn wait_for_grade_requests(state: &StubState, count: usize) -> usize {
        for _ in 0..20 {
            if state.grade_requests.lock().expect("stub lock").len() >= count {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        state.grade_requests.lock().expect("stub lock").len()
    }

    /// Uses `used_tries`, then sends two submits at once for the only try left. The grading hop keeps
    /// the first one's transaction open while the second is checked.
    async fn assert_simultaneous_submits_use_one_try(
        fixture: Fixture,
        state: &StubState,
        hold: &tokio::sync::Semaphore,
        used_tries: u8,
    ) {
        let mut conn = isolated_connection().await;
        let max_tries = used_tries + 1;
        limit_tries(&mut conn, fixture.exercise, max_tries.into()).await;
        hold.add_permits(used_tries.into());
        for _ in 0..used_tries {
            submit_for_slide(&mut conn, &fixture, fixture.slide)
                .await
                .expect("a submit within the try limit");
        }

        let first = spawn_submit(fixture);
        let second = spawn_submit(fixture);
        wait_for_grade_requests(state, usize::from(used_tries) + 2).await;
        hold.add_permits(2);
        let results = [
            first.await.expect("the first submit must not panic"),
            second.await.expect("the second submit must not panic"),
        ];

        assert_eq!(
            slide_submission_count(&mut conn, fixture.exercise, fixture.user).await,
            u32::from(max_tries)
        );
        let errors: Vec<_> = results.iter().filter_map(|r| r.as_ref().err()).collect();
        assert_eq!(errors.len(), 1);
        assert_eq!(message_key_of(errors[0]), "out_of_tries");
    }

    #[actix_web::test]
    async fn simultaneous_submits_do_not_bypass_the_try_limit() {
        let (fixture, state, hold) = committed_fixture().await;
        assert_simultaneous_submits_use_one_try(fixture, &state, &hold, 1).await;
    }

    #[actix_web::test]
    async fn simultaneous_first_submits_use_one_try() {
        let (fixture, state, hold) = committed_fixture().await;
        assert_simultaneous_submits_use_one_try(fixture, &state, &hold, 0).await;
    }

    #[actix_web::test]
    async fn simultaneous_submits_do_not_bypass_the_try_limit_of_an_exam() {
        let (fixture, state, hold) = committed_fixture().await;
        let mut conn = isolated_connection().await;
        move_to_running_exam(&mut conn, &fixture).await;
        assert_simultaneous_submits_use_one_try(fixture, &state, &hold, 1).await;
    }

    async fn submit_once(
        fixture: Fixture,
        hold: &tokio::sync::Semaphore,
    ) -> StudentExerciseTaskSubmissionResult {
        hold.add_permits(1);
        submit_for_slide(&mut isolated_connection().await, &fixture, fixture.slide)
            .await
            .expect("a submit")
            .exercise_task_submission_results
            .remove(0)
    }

    /// Submits once, then holds a second submit in its grading hop. Returns the first submission and
    /// the second submit.
    async fn submit_and_hold_the_next(
        fixture: Fixture,
        state: &StubState,
        hold: &tokio::sync::Semaphore,
    ) -> (
        StudentExerciseTaskSubmissionResult,
        actix_web::rt::task::JoinHandle<SubmitResult>,
    ) {
        let first = submit_once(fixture, hold).await;
        let held = spawn_submit(fixture);
        assert_eq!(wait_for_grade_requests(state, 2).await, 2);
        (first, held)
    }

    /// Lets `waiting` run into the held submit's locks, then releases that submit.
    async fn release_once_waiting(
        waiting: &actix_web::rt::task::JoinHandle<()>,
        hold: &tokio::sync::Semaphore,
    ) {
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        assert!(
            !waiting.is_finished(),
            "the submit's lock must be waited for"
        );
        hold.add_permits(1);
    }

    #[actix_web::test]
    async fn a_grading_result_arriving_during_a_submit_does_not_deadlock() {
        let (fixture, state, hold) = committed_fixture().await;
        let (earlier, held) = submit_and_hold_the_next(fixture, &state, &hold).await;
        // Differs from the first result, so that it has to update the slide state and the state.
        let result = ExerciseTaskGradingResult {
            grading_progress: GradingProgress::PendingManual,
            ..stub_grading()
        };
        let updating = actix_web::rt::spawn(async move {
            crate::controllers::exercise_services::grading::apply_grading_update(
                &mut isolated_connection().await,
                earlier.submission.id,
                &result,
                &temp_file_store(),
                &init_app_conf().expect("app conf"),
            )
            .await
            .expect("the grading result must be applied");
        });
        release_once_waiting(&updating, &hold).await;
        held.await
            .expect("the submit must not panic")
            .expect("the submit must be accepted");
        updating.await.expect("the grading update must not panic");
    }

    #[actix_web::test]
    async fn an_exam_reset_during_a_submit_also_removes_that_submission() {
        let (fixture, state, hold) = committed_fixture().await;
        let mut conn = isolated_connection().await;
        let exam = move_to_running_exam(&mut conn, &fixture).await;
        let (_, held) = submit_and_hold_the_next(fixture, &state, &hold).await;
        let resetting = actix_web::rt::spawn(async move {
            models::exams::reset_progress_by_exam_id_and_user_id(
                &mut isolated_connection().await,
                exam,
                fixture.user,
            )
            .await
            .expect("the reset must succeed");
        });
        release_once_waiting(&resetting, &hold).await;
        held.await
            .expect("the submit must not panic")
            .expect("the submit must be accepted");
        resetting.await.expect("the reset must not panic");
        assert_eq!(
            slide_submission_count(&mut conn, fixture.exercise, fixture.user).await,
            0
        );
    }

    /// The ways a student's submissions to a course exercise are reset.
    #[derive(Clone, Copy)]
    enum Reset {
        Staff,
        TeacherDecision,
        WholeCourse,
        Flag,
    }

    async fn insert_user(conn: &mut PgConnection) -> Uuid {
        models::users::insert(
            conn,
            models::PKeyPolicy::Generate,
            &format!("{}@example.com", Uuid::new_v4()),
            None,
            None,
        )
        .await
        .expect("user")
    }

    /// Makes the first flag on an answer reset the exercise.
    async fn reset_on_first_flag(conn: &mut PgConnection, course: Uuid) {
        models::courses::edit_for_testing(conn, course, |course| {
            course.flagged_answers_threshold = Some(1);
            course.flagged_answers_skip_manual_review_and_allow_retry = true;
        })
        .await
        .expect("flag settings");
    }

    async fn run_reset(reset: Reset, fixture: Fixture, slide_submission: Uuid) {
        let mut conn = isolated_connection().await;
        let Fixture {
            user,
            course,
            exercise,
            ..
        } = fixture;
        match reset {
            Reset::Staff => models::exercises::reset_exercises_for_selected_users(
                &mut conn,
                &[(user, vec![exercise])],
                None,
                course,
                None,
            )
            .await
            .map(|_| ()),
            Reset::TeacherDecision => {
                models::exercises::reset_progress_by_course_id_user_ids_and_exercise_ids(
                    &mut conn,
                    course,
                    &[user],
                    &[exercise],
                    None,
                    None,
                )
                .await
                .map(|_| ())
            }
            Reset::WholeCourse => {
                models::course_instances::reset_progress_on_course_instance_for_user(
                    &mut conn, user, course,
                )
                .await
            }
            Reset::Flag => {
                reset_on_first_flag(&mut conn, course).await;
                let flagger = insert_user(&mut conn).await;
                models::flagged_answers::insert_flagged_answer_and_move_to_manual_review_if_needed(
                    &mut conn,
                    models::flagged_answers::NewFlaggedAnswerWithToken {
                        submission_id: slide_submission,
                        flagged_user: None,
                        flagged_by: None,
                        reason: models::flagged_answers::ReportReason::Spam,
                        description: None,
                        peer_or_self_review_config_id: Uuid::nil(),
                        token: String::new(),
                    },
                    flagger,
                )
                .await
                .map(|_| ())
            }
        }
        .expect("the reset must succeed");
    }

    async fn assert_reset_removes_a_submit_in_progress(reset: Reset) {
        let (fixture, state, hold) = committed_fixture().await;
        let (earlier, held) = submit_and_hold_the_next(fixture, &state, &hold).await;
        let resetting = actix_web::rt::spawn(run_reset(
            reset,
            fixture,
            earlier.submission.exercise_slide_submission_id,
        ));
        release_once_waiting(&resetting, &hold).await;
        held.await
            .expect("the submit must not panic")
            .expect("the submit must be accepted");
        resetting.await.expect("the reset must not panic");
        assert_eq!(
            slide_submission_count(
                &mut isolated_connection().await,
                fixture.exercise,
                fixture.user
            )
            .await,
            0
        );
    }

    #[actix_web::test]
    async fn a_staff_reset_during_a_submit_also_removes_that_submission() {
        assert_reset_removes_a_submit_in_progress(Reset::Staff).await;
    }

    #[actix_web::test]
    async fn a_teacher_decision_reset_during_a_submit_also_removes_that_submission() {
        assert_reset_removes_a_submit_in_progress(Reset::TeacherDecision).await;
    }

    #[actix_web::test]
    async fn a_course_reset_during_a_submit_also_removes_that_submission() {
        assert_reset_removes_a_submit_in_progress(Reset::WholeCourse).await;
    }

    #[actix_web::test]
    async fn a_flag_reset_during_a_submit_also_removes_that_submission() {
        assert_reset_removes_a_submit_in_progress(Reset::Flag).await;
    }

    /// Holds the user's exercise state while `other` runs into it, then runs `rest` in the holding
    /// transaction. Deadlocks if `other` already holds a row that `rest` needs.
    async fn assert_takes_the_state_first(
        user: Uuid,
        exercise: Uuid,
        other: impl Future<Output = ()> + 'static,
        rest: impl AsyncFnOnce(&mut PgConnection) -> models::ModelResult<()>,
    ) {
        let mut conn = isolated_connection().await;
        let mut tx = conn.begin().await.expect("transaction");
        models::user_exercise_states::lock_by_user_and_exercise(&mut tx, user, exercise)
            .await
            .expect("state lock");
        let waiting = actix_web::rt::spawn(other);
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        assert!(!waiting.is_finished(), "the state must be waited for");
        rest(&mut tx).await.expect("the lock holder must go on");
        tx.commit().await.expect("commit");
        waiting.await.expect("the waiting one must not panic");
    }

    /// The lock holder goes on as a grading result does after locking the state.
    async fn assert_reset_does_not_deadlock_with_a_grading_result(reset: Reset) {
        let (fixture, _state, hold) = committed_fixture().await;
        let earlier = submit_once(fixture, &hold).await;
        let grading = earlier.grading.expect("grading").id;
        assert_takes_the_state_first(
            fixture.user,
            fixture.exercise,
            run_reset(
                reset,
                fixture,
                earlier.submission.exercise_slide_submission_id,
            ),
            async |tx| {
                models::exercise_task_gradings::get_by_id_for_update(tx, grading)
                    .await
                    .map(|_| ())
            },
        )
        .await;
    }

    #[actix_web::test]
    async fn a_staff_reset_does_not_deadlock_with_a_grading_result() {
        assert_reset_does_not_deadlock_with_a_grading_result(Reset::Staff).await;
    }

    #[actix_web::test]
    async fn a_teacher_decision_reset_does_not_deadlock_with_a_grading_result() {
        assert_reset_does_not_deadlock_with_a_grading_result(Reset::TeacherDecision).await;
    }

    #[actix_web::test]
    async fn a_course_reset_does_not_deadlock_with_a_grading_result() {
        assert_reset_does_not_deadlock_with_a_grading_result(Reset::WholeCourse).await;
    }

    #[actix_web::test]
    async fn a_flag_reset_does_not_deadlock_with_a_grading_result() {
        assert_reset_does_not_deadlock_with_a_grading_result(Reset::Flag).await;
    }

    #[actix_web::test]
    async fn a_flag_does_not_deadlock_with_a_staff_reset() {
        let (fixture, _state, hold) = committed_fixture().await;
        let earlier = submit_once(fixture, &hold).await;
        assert_takes_the_state_first(
            fixture.user,
            fixture.exercise,
            run_reset(
                Reset::Flag,
                fixture,
                earlier.submission.exercise_slide_submission_id,
            ),
            async |tx| {
                models::exercises::reset_exercises_for_selected_users(
                    tx,
                    &[(fixture.user, vec![fixture.exercise])],
                    None,
                    fixture.course,
                    None,
                )
                .await
                .map(|_| ())
            },
        )
        .await;
    }

    /// A student in the peer review stage whose answer waits in the peer review queue.
    #[derive(Clone)]
    struct Reviewer {
        state: models::user_exercise_states::UserExerciseState,
        slide_submission: Uuid,
        queue_entry: models::peer_review_queue_entries::PeerReviewQueueEntry,
    }

    /// Two [`Reviewer`]s of the fixture's exercise in the order of their user ids. Giving one review
    /// is enough.
    async fn reviewers(fixture: Fixture, hold: &tokio::sync::Semaphore) -> [Reviewer; 2] {
        let mut conn = isolated_connection().await;
        let instance =
            models::course_instances::get_course_instances_for_course(&mut conn, fixture.course)
                .await
                .expect("course instances")[0]
                .id;
        let second = insert_user(&mut conn).await;
        enroll_and_open(
            &mut conn,
            second,
            fixture.course,
            instance,
            fixture.exercise,
            fixture.slide,
        )
        .await;
        let mut reviewers = Vec::new();
        for user in [fixture.user, second] {
            let slide_submission = submit_once(Fixture { user, ..fixture }, hold)
                .await
                .submission
                .exercise_slide_submission_id;
            models::peer_review_queue_entries::insert(
                &mut conn,
                models::PKeyPolicy::Generate,
                user,
                fixture.exercise,
                fixture.course,
                slide_submission,
                0,
            )
            .await
            .expect("queue entry");
            let queue_entry = models::peer_review_queue_entries::get_by_receiving_peer_reviews_exercise_slide_submission_id(&mut conn, slide_submission)
                .await
                .expect("queue entry");
            let state = models::user_exercise_states::update_reviewing_stage(
                &mut conn,
                user,
                CourseOrExamId::Course(fixture.course),
                fixture.exercise,
                models::user_exercise_states::ReviewingStage::PeerReview,
            )
            .await
            .expect("reviewing stage");
            reviewers.push(Reviewer {
                state,
                slide_submission,
                queue_entry,
            });
        }
        let mut settings =
            models::peer_or_self_review_configs::get_course_default_cms_peer_review_configuration(
                &mut conn,
                fixture.course,
            )
            .await
            .expect("review settings")
            .expect("the course has review settings");
        settings.peer_or_self_review_config.peer_reviews_to_give = 1;
        settings.peer_or_self_review_config.peer_reviews_to_receive = 0;
        for question in &mut settings.peer_or_self_review_questions {
            question.answer_required = false;
        }
        models::peer_or_self_review_configs::upsert_course_default_cms_peer_review_and_questions(
            &mut conn, &settings,
        )
        .await
        .expect("review settings");
        models::exercises::edit_for_testing(&mut conn, fixture.exercise, |exercise| {
            exercise.needs_peer_review = true;
            exercise.use_course_default_peer_or_self_review_config = true;
        })
        .await
        .expect("review settings");
        reviewers.sort_by_key(|reviewer| reviewer.state.user_id);
        reviewers.try_into().ok().expect("two reviewers")
    }

    async fn review(giver: Reviewer, receiver: Reviewer) {
        let mut conn = isolated_connection().await;
        let exercise = models::exercises::get_by_id(&mut conn, giver.state.exercise_id)
            .await
            .expect("exercise");
        models::library::peer_or_self_reviewing::create_peer_or_self_review_submission_for_user(
            &mut conn,
            &exercise,
            giver.state,
            receiver.state,
            models::library::peer_or_self_reviewing::CourseMaterialPeerOrSelfReviewSubmission {
                exercise_slide_submission_id: receiver.slide_submission,
                peer_or_self_review_config_id: Uuid::nil(),
                peer_review_question_answers: vec![],
                token: String::new(),
            },
        )
        .await
        .expect("the review must be accepted");
    }

    /// The lock holder goes on as a flag that moves the answer to manual review does.
    async fn remove_from_queue(
        tx: &mut PgConnection,
        reviewer: &Reviewer,
    ) -> models::ModelResult<()> {
        models::peer_review_queue_entries::remove_queue_entries_for_unusual_reason(
            tx,
            reviewer.queue_entry.user_id,
            reviewer.queue_entry.exercise_id,
            reviewer.queue_entry.course_id,
        )
        .await
    }

    #[actix_web::test]
    async fn a_peer_review_does_not_deadlock_with_a_flag_on_the_givers_answer() {
        let (fixture, _state, hold) = committed_fixture().await;
        let [first, second] = reviewers(fixture, &hold).await;
        assert_takes_the_state_first(
            first.state.user_id,
            fixture.exercise,
            review(first.clone(), second),
            async |tx| remove_from_queue(tx, &first).await,
        )
        .await;
    }

    #[actix_web::test]
    async fn a_peer_review_does_not_deadlock_with_a_flag_on_the_receivers_answer() {
        let (fixture, _state, hold) = committed_fixture().await;
        let [first, second] = reviewers(fixture, &hold).await;
        assert_takes_the_state_first(
            second.state.user_id,
            fixture.exercise,
            review(first, second.clone()),
            async |tx| remove_from_queue(tx, &second).await,
        )
        .await;
    }

    /// The lock holder goes on as the opposite review does.
    #[actix_web::test]
    async fn students_reviewing_each_other_do_not_deadlock() {
        let (fixture, _state, hold) = committed_fixture().await;
        let [first, second] = reviewers(fixture, &hold).await;
        let giver = second.state.user_id;
        assert_takes_the_state_first(
            first.state.user_id,
            fixture.exercise,
            review(second, first.clone()),
            async |tx| {
                models::user_exercise_states::lock_by_user_and_exercise(tx, giver, fixture.exercise)
                    .await
            },
        )
        .await;
    }

    #[actix_web::test]
    async fn moving_an_answer_to_manual_review_does_not_deadlock_with_a_flag() {
        let (fixture, _state, hold) = committed_fixture().await;
        let [first, _] = reviewers(fixture, &hold).await;
        let entry = first.queue_entry.clone();
        assert_takes_the_state_first(
            first.state.user_id,
            fixture.exercise,
            async move {
                models::peer_review_queue_entries::remove_from_queue_and_add_to_manual_review(
                    &mut isolated_connection().await,
                    &entry,
                )
                .await
                .expect("the answer must move to manual review");
            },
            async |tx| remove_from_queue(tx, &first).await,
        )
        .await;
    }

    #[actix_web::test]
    async fn giving_full_points_from_the_queue_does_not_deadlock_with_a_flag() {
        let (fixture, _state, hold) = committed_fixture().await;
        let [first, _] = reviewers(fixture, &hold).await;
        let entry = first.queue_entry.clone();
        assert_takes_the_state_first(
            first.state.user_id,
            fixture.exercise,
            async move {
                models::peer_review_queue_entries::remove_from_queue_and_give_full_points(
                    &mut isolated_connection().await,
                    &entry,
                )
                .await
                .expect("the answer must get full points");
            },
            async |tx| remove_from_queue(tx, &first).await,
        )
        .await;
    }

    /// Submits after the decision's transaction has started but before it adds the decision.
    async fn assert_decision_after_a_submit_is_addressed(
        add: impl AsyncFnOnce(&mut PgConnection, Uuid, Fixture),
    ) {
        let (fixture, _state, hold) = committed_fixture().await;
        let mut conn = isolated_connection().await;
        let state = models::user_exercise_states::get_by_user_ids_and_exercise_id(
            &mut conn,
            &[fixture.user],
            fixture.exercise,
        )
        .await
        .expect("states")[0]
            .id;
        let mut tx = conn.begin().await.expect("transaction");
        submit_once(fixture, &hold).await;
        add(&mut tx, state, fixture).await;
        tx.commit().await.expect("commit");
        let addressed = models::teacher_grading_decisions::try_to_get_latest_grading_decision_still_addressed_to_student(&mut conn, fixture.user, fixture.exercise)
            .await
            .expect("decision");
        assert!(addressed.is_some());
    }

    #[actix_web::test]
    async fn an_added_decision_is_newer_than_a_submit_during_its_transaction() {
        assert_decision_after_a_submit_is_addressed(async |tx, state, _| {
            models::teacher_grading_decisions::add_teacher_grading_decision(
                tx,
                state,
                models::teacher_grading_decisions::TeacherDecisionType::CustomPoints,
                0.0,
                None,
                Some("Why".to_string()),
                false,
            )
            .await
            .expect("decision");
        })
        .await;
    }

    #[actix_web::test]
    async fn an_upserted_decision_is_newer_than_a_submit_during_its_transaction() {
        assert_decision_after_a_submit_is_addressed(async |tx, state, fixture| {
            models::teacher_grading_decisions::upsert_by_state_id_and_exercise_id(
                tx,
                state,
                fixture.exercise,
                models::teacher_grading_decisions::TeacherDecisionType::CustomPoints,
                0.0,
                None,
                Some("Why".to_string()),
                false,
            )
            .await
            .expect("decision");
        })
        .await;
    }

    #[actix_web::test]
    async fn a_reset_is_newer_than_a_submit_during_its_transaction() {
        let (fixture, _state, hold) = committed_fixture().await;
        let mut conn = isolated_connection().await;
        let mut tx = conn.begin().await.expect("transaction");
        submit_once(fixture, &hold).await;
        models::exercises::reset_exercises_for_selected_users(
            &mut tx,
            &[(fixture.user, vec![fixture.exercise])],
            None,
            fixture.course,
            Some("reset-by-staff".to_string()),
        )
        .await
        .expect("reset");
        tx.commit().await.expect("commit");
        let message = models::exercise_reset_logs::user_should_see_reset_message_for_exercise(
            &mut conn,
            fixture.user,
            fixture.exercise,
        )
        .await
        .expect("reset message");
        assert_eq!(message.as_deref(), Some("reset-by-staff"));
    }

    /// Both writes find no state for a new user, and the first commits while the second waits.
    async fn assert_two_first_writes_share_one_state(
        write: impl AsyncFn(&mut PgConnection, Uuid, Fixture),
    ) {
        let (fixture, _state, _hold) = committed_fixture().await;
        let mut first = isolated_connection().await;
        let mut second = isolated_connection().await;
        let user = insert_user(&mut first).await;
        let mut tx = first.begin().await.expect("transaction");
        write(&mut tx, user, fixture).await;
        let committing = async {
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
            tx.commit().await.expect("commit");
        };
        tokio::join!(write(&mut second, user, fixture), committing);
        let states = models::user_exercise_states::get_by_user_ids_and_exercise_id(
            &mut second,
            &[user],
            fixture.exercise,
        )
        .await
        .expect("states");
        assert_eq!(states.len(), 1);
    }

    #[actix_web::test]
    async fn two_first_get_or_creates_share_one_state() {
        assert_two_first_writes_share_one_state(async |conn, user, fixture| {
            models::user_exercise_states::get_or_create_user_exercise_state(
                conn,
                user,
                fixture.exercise,
                Some(fixture.course),
                None,
            )
            .await
            .expect("state");
        })
        .await;
    }

    #[actix_web::test]
    async fn two_first_get_or_creates_for_users_share_one_state() {
        assert_two_first_writes_share_one_state(async |conn, user, fixture| {
            models::user_exercise_states::get_or_create_user_exercise_state_for_users(
                conn,
                &[fixture.user, user],
                fixture.exercise,
                Some(fixture.course),
                None,
            )
            .await
            .expect("states");
        })
        .await;
    }

    #[actix_web::test]
    async fn two_first_slide_selections_share_one_state() {
        assert_two_first_writes_share_one_state(async |conn, user, fixture| {
            models::user_exercise_states::upsert_selected_exercise_slide_id(
                conn,
                user,
                fixture.exercise,
                Some(fixture.course),
                None,
                Some(fixture.slide),
            )
            .await
            .expect("state");
        })
        .await;
    }

    #[actix_web::test]
    async fn a_regrading_during_a_submit_keeps_its_points() {
        let (fixture, stub, hold) = committed_fixture().await;
        *stub.score_given.lock().expect("stub lock") = 0.0;
        let (earlier, held) = submit_and_hold_the_next(fixture, &stub, &hold).await;
        let grading = earlier.grading.expect("grading");
        let regrading = actix_web::rt::spawn(async move {
            let mut conn = isolated_connection().await;
            let regrading = models::regradings::insert(
                &mut conn,
                models::exercise_task_gradings::UserPointsUpdateStrategy::CanAddPointsButCannotRemovePoints,
            )
            .await
            .expect("regrading");
            let submission = models::exercise_task_regrading_submissions::insert(
                &mut conn,
                models::PKeyPolicy::Generate,
                regrading,
                earlier.submission.id,
                grading.id,
            )
            .await
            .expect("regrading submission");
            let submission = models::exercise_task_regrading_submissions::get_regrading_submission(
                &mut conn, submission,
            )
            .await
            .expect("regrading submission");
            let exercise = models::exercises::get_by_id(&mut conn, fixture.exercise)
                .await
                .expect("exercise");
            models::library::grading::update_grading_with_single_regrading_result(
                &mut conn,
                &exercise,
                &submission,
                &grading,
                &stub_grading(),
                &temp_file_store(),
                &init_app_conf().expect("app conf"),
            )
            .await
            .expect("the regrading must be applied");
        });
        release_once_waiting(&regrading, &hold).await;
        held.await
            .expect("the submit must not panic")
            .expect("the submit must be accepted");
        regrading.await.expect("the regrading must not panic");

        let mut conn = isolated_connection().await;
        let state = models::user_exercise_states::get_by_user_ids_and_exercise_id(
            &mut conn,
            &[fixture.user],
            fixture.exercise,
        )
        .await
        .expect("states")[0]
            .id;
        // From the slide states, which a lost score is missing from even if the state has it.
        let state = models::user_exercise_states::recalculate_by_id_and_exercise_id(
            &mut conn,
            state,
            fixture.exercise,
        )
        .await
        .expect("state");
        assert!(state.score_given.is_some_and(|score| score > 0.0));
    }

    /// The reap-vs-submit race through this path, with two real connections. The reaper must block
    /// on the row lock the submit takes rather than deciding without it, and must then observe the
    /// association the submit committed while it waited.
    ///
    /// The grading hop is what holds the transaction open here: it runs inside it, so a stub that
    /// answers only when told reproduces the window without any sleeping.
    #[actix_web::test]
    async fn a_concurrent_reaper_blocks_on_the_submit_lock_and_then_declines_to_reap() {
        let hold = Arc::new(tokio::sync::Semaphore::new(0));
        let state = Arc::new(StubState {
            grade_requests: Mutex::new(Vec::new()),
            hold_grading: Some(hold.clone()),
            score_given: Mutex::new(1.0),
        });
        let url = start_exercise_service_stub(state.clone());

        // Committed so the reaper's connection can see them. An IFrame upload's retention window is
        // seven days, so nothing this leaves behind is visible to `get_reapable`.
        let mut conn = IsolatedConn::init().await;
        let mut tx = conn.begin().await;
        insert_data!(tx: tx; user: user, :org, course: course, instance: instance, :course_module, chapter: chapter, page: page, exercise: exercise, slide: slide, task: _unservable);
        let task = insert_graded_task(tx.as_mut(), slide, url, 1).await;
        enroll_and_open(tx.as_mut(), user, course, instance.id, exercise, slide).await;
        let file = bind_upload(tx.as_mut(), exercise, user, "raced.txt").await;
        let binding = binding_id_of(tx.as_mut(), file).await;
        tx.commit().await;

        let fixture = Fixture {
            user,
            course,
            chapter,
            page,
            exercise,
            slide,
            task,
        };
        let submitting = actix_web::rt::spawn(async move {
            let mut conn = PgConnection::connect(&isolated_database_url().await)
                .await
                .expect("submit connection");
            let store = temp_file_store();
            submit(
                &mut conn,
                &fixture,
                file_answer(fixture.task, vec![file]),
                &store,
            )
            .await
            .map(|result| {
                result
                    .exercise_task_submission_results
                    .into_iter()
                    .next()
                    .expect("one task submission")
                    .submission
                    .id
            })
        });

        // The grading request proves the submit is inside its transaction, past the lock.
        for _ in 0..100 {
            if !state.grade_requests.lock().expect("stub lock").is_empty() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        assert_eq!(
            state.grade_requests.lock().expect("stub lock").len(),
            1,
            "the submit must reach the grading hop, which is what holds its transaction open"
        );

        let mut reaper_conn = PgConnection::connect(&isolated_database_url().await)
            .await
            .expect("reaper connection");
        // Scoped so the pinned future releases its borrow before the connection is dropped.
        let outcome = {
            let mut reaping = std::pin::pin!(models::exercise_answer_uploads::mark_reaped(
                &mut reaper_conn,
                binding
            ));
            assert!(
                tokio::time::timeout(std::time::Duration::from_millis(500), &mut reaping)
                    .await
                    .is_err(),
                "the reaper must block on the row lock the submit holds, not decide without it"
            );

            hold.add_permits(1);
            let submission = submitting
                .await
                .expect("the submit task must not panic")
                .expect("the submit must be accepted");

            let reaped = tokio::time::timeout(std::time::Duration::from_secs(10), &mut reaping)
                .await
                .expect("the reaper must unblock once the submit commits")
                .expect("mark_reaped");
            (reaped, submission)
        };
        let (reaped, submission) = outcome;
        assert!(
            !reaped,
            "the reaper must decline an upload the submit referenced while it waited"
        );

        let mut check_conn = IsolatedConn::init().await;
        let mut check_tx = check_conn.begin().await;
        assert_eq!(
            recorded_files(check_tx.as_mut(), submission).await,
            vec![(file, 0)],
            "the submission must keep the file the reaper tried to take"
        );
        assert_eq!(
            models::exercise_answer_uploads::get_for_exercise_and_user(
                check_tx.as_mut(),
                exercise,
                user,
                &[file]
            )
            .await
            .expect("binding lookup"),
            vec![models::exercise_answer_uploads::AnswerUpload {
                file_upload_id: file,
                deleted: false
            }],
            "the upload must stay usable, so a download can still serve it"
        );
        check_tx.rollback().await;
    }
}
