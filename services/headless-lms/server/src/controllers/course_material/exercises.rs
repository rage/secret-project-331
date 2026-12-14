//! Controllers for requests starting with `/api/v0/course-material/exercises`.

use crate::{
    domain::{
        answer_proof::{AnswerProofHeader, AnswerProofs},
        authorization::{AuthorizationToken, authorize_access_to_course_exercise, skip_authorize},
        exercise_services::{answer_snapshots, submission_sharing},
        exercises::process_submission,
        models_requests::{self, GivePeerReviewClaim, JwtKey},
    },
    prelude::*,
};
use headless_lms_models::{
    ModelError, ModelErrorType, errors::MessageKey, flagged_answers::FlaggedAnswer,
    peer_or_self_review_configs,
};
use models::{
    exercise_task_submissions::PeerOrSelfReviewsReceived,
    exercises::CourseMaterialExercise,
    flagged_answers::NewFlaggedAnswerWithToken,
    library::{
        grading::{StudentExerciseSlideSubmission, StudentExerciseSlideSubmissionResult},
        peer_or_self_reviewing::{
            CourseMaterialPeerOrSelfReviewData, CourseMaterialPeerOrSelfReviewSubmission,
        },
    },
    user_exercise_states,
};
use utoipa::OpenApi;

#[derive(OpenApi)]
#[openapi(paths(
    get_exercise,
    get_answer_challenge,
    get_peer_review_for_exercise,
    get_peer_reviews_received,
    post_submission,
    post_answer_paste,
    post_submission_share,
    start_peer_or_self_review,
    submit_peer_or_self_review,
    post_flag_answer_in_peer_review
))]
pub(crate) struct CourseMaterialExercisesApiDoc;

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, utoipa::ToSchema)]

pub struct CourseMaterialPeerOrSelfReviewDataWithToken {
    pub course_material_peer_or_self_review_data: CourseMaterialPeerOrSelfReviewData,
    pub token: Option<String>,
}

/**
GET `/api/v0/course-material/exercises/:exercise_id` - Get exercise by id. Includes
relevant context so that doing the exercise is possible based on the response.

This endpoint does not expose exercise's private spec because it would
expose the correct answers to the user.
*/
#[utoipa::path(
    get,
    path = "/{exercise_id}",
    operation_id = "getCourseMaterialExercise",
    tag = "course-material-exercises",
    params(
        ("exercise_id" = Uuid, Path, description = "Exercise id")
    ),
    responses(
        (status = 200, description = "Course material exercise", body = CourseMaterialExercise)
    )
)]
#[instrument(skip_all, fields(exercise_id = ?exercise_id))]
async fn get_exercise(
    pool: web::Data<PgPool>,
    exercise_id: web::Path<Uuid>,
    user: Option<AuthUser>,
    file_store: web::Data<dyn FileStore>,
    app_conf: web::Data<ApplicationConfiguration>,
) -> ControllerResult<web::Json<CourseMaterialExercise>> {
    let mut conn = pool.acquire().await?;
    let user_id = user.map(|u| u.id);
    // Checked before loading: loading picks a slide and records state for the user.
    let exercise = models::exercises::get_by_id(&mut conn, *exercise_id).await?;
    let token = authorize_exercise_access(&mut conn, user_id, &exercise).await?;
    let mut course_material_exercise = models::exercises::get_course_material_exercise(
        &mut conn,
        user_id,
        *exercise_id,
        models_requests::fetch_service_info,
        file_store.as_ref(),
        app_conf.as_ref(),
    )
    .await?;

    let mut should_clear_grading_information = true;
    // Check if teacher is testing an exam and wants to see the exercise answers
    if let Some(exam_id) = course_material_exercise.exercise.exam_id {
        let user_id_for_exam = user_id.ok_or_else(|| {
            controller_err!(
                Unauthorized,
                "User must be authenticated to view exam exercises".to_string()
            )
            .with_message_key(MessageKey::AuthenticationRequiredForExamExercise)
        })?;
        let user_enrollment =
            models::exams::get_enrollment(&mut conn, exam_id, user_id_for_exam).await?;

        if let Some(enrollment) = user_enrollment
            && let Some(show_answers) = enrollment.show_exercise_answers
            && enrollment.is_teacher_testing
            && show_answers
        {
            should_clear_grading_information = false;
        }
    }

    if course_material_exercise.can_post_submission
        && course_material_exercise.exercise.exam_id.is_some()
        && should_clear_grading_information
    {
        // Explicitely clear grading information from ongoing exam submissions.
        course_material_exercise.clear_grading_information();
    }

    let score_given: f32 = if let Some(status) = &course_material_exercise.exercise_status {
        status.score_given.unwrap_or(0.0)
    } else {
        0.0
    };

    let submission_count = course_material_exercise
        .exercise_slide_submission_counts
        .get(&course_material_exercise.current_exercise_slide.id)
        .unwrap_or(&0);

    if !crate::domain::exercises::reveals_model_solution(
        &mut conn,
        &course_material_exercise.exercise,
        course_material_exercise.exercise.deadline,
        score_given,
        *submission_count,
    )
    .await?
    {
        course_material_exercise.clear_model_solution_specs();
    }
    token.authorized_ok(web::Json(course_material_exercise))
}

/// Authorizes viewing or answering an exercise from the course material: a course exercise needs
/// the material and its chapter open to the user, an exam exercise needs the exam started.
async fn authorize_exercise_access(
    conn: &mut PgConnection,
    user_id: Option<Uuid>,
    exercise: &models::exercises::Exercise,
) -> Result<AuthorizationToken, ControllerError> {
    match (exercise.course_id, exercise.exam_id) {
        (Some(course_id), _) => {
            Ok(
                authorize_access_to_course_exercise(conn, user_id, course_id, exercise.chapter_id)
                    .await?,
            )
        }
        (None, Some(exam_id)) => {
            let user_id = user_id.ok_or_else(|| {
                controller_err!(
                    Unauthorized,
                    "User must be authenticated to view exam exercises".to_string()
                )
                .with_message_key(MessageKey::AuthenticationRequiredForExamExercise)
            })?;
            super::exams::authorize_exam_content_access(conn, exam_id, user_id).await
        }
        (None, None) => Err(controller_err!(
            NotFound,
            "The exercise belongs to neither a course nor an exam".to_string()
        )),
    }
}

/**
GET `/api/v0/course-material/exercises/:exercise_id/answer-challenge` - A proof-of-work challenge to
solve before submitting or pasting an answer to the exercise, and uploading its files. Send the
solution in the `X-Answer-Proof` header of those requests.
*/
#[utoipa::path(
    get,
    path = "/{exercise_id}/answer-challenge",
    operation_id = "getCourseMaterialAnswerChallenge",
    tag = "course-material-exercises",
    params(
        ("exercise_id" = Uuid, Path, description = "Exercise id")
    ),
    responses(
        (status = 200, description = "A challenge bound to the user and the exercise", body = exercise_services_api::AnswerChallenge),
        (status = 401, description = "No user is signed in", body = crate::domain::error::ApiErrorResponse),
        (status = 403, description = "The exercise is not open to the user", body = crate::domain::error::ApiErrorResponse),
        (status = 429, description = "The user has fetched too many challenges recently or holds too many unspent ones, with `Retry-After`", body = crate::domain::error::ApiErrorResponse)
    )
)]
#[instrument(skip_all, fields(exercise_id = ?exercise_id))]
async fn get_answer_challenge(
    pool: web::Data<PgPool>,
    proofs: web::Data<AnswerProofs>,
    exercise_id: web::Path<Uuid>,
    user: AuthUser,
) -> ControllerResult<HttpResponse> {
    let mut conn = pool.acquire().await?;
    let exercise = models::exercises::get_by_id(&mut conn, *exercise_id).await?;
    let token = authorize_exercise_access(&mut conn, Some(user.id), &exercise).await?;
    let challenge = proofs
        .issue(
            &mut conn,
            user.id,
            &exercise,
            exercise_services_api::AnswerChallengeKind::Answer,
        )
        .await?;
    token.authorized_ok(
        HttpResponse::Ok()
            .insert_header(actix_web::http::header::CacheControl(vec![
                actix_web::http::header::CacheDirective::NoStore,
            ]))
            .json(challenge),
    )
}

/**
GET `/api/v0/course-material/exercises/:exercise_id/peer-review` - Get peer review for an exercise. This includes the submission to peer review and the questions the user is supposed to answer.ALTER

This request will fail if the user is not in the peer review stage yet because the information included in the peer review often exposes the correct solution to the exercise.
*/
#[utoipa::path(
    get,
    path = "/{exercise_id}/peer-review",
    operation_id = "fetchPeerOrSelfReviewDataByExerciseId",
    tag = "course-material-exercises",
    params(
        ("exercise_id" = Uuid, Path, description = "Exercise id")
    ),
    responses(
        (
            status = 200,
            description = "Peer or self review data",
            body = CourseMaterialPeerOrSelfReviewDataWithToken
        )
    )
)]
#[instrument(skip_all, fields(exercise_id = ?exercise_id))]
async fn get_peer_review_for_exercise(
    pool: web::Data<PgPool>,
    exercise_id: web::Path<Uuid>,
    user: AuthUser,
    jwt_key: web::Data<JwtKey>,
    file_store: web::Data<dyn FileStore>,
    app_conf: web::Data<ApplicationConfiguration>,
) -> ControllerResult<web::Json<CourseMaterialPeerOrSelfReviewDataWithToken>> {
    let mut conn = pool.acquire().await?;
    let exercise = models::exercises::get_non_deleted_by_id(&mut conn, *exercise_id).await?;
    let token = authorize_exercise_access(&mut conn, Some(user.id), &exercise).await?;
    let course_material_peer_or_self_review_data =
        models::peer_or_self_review_configs::get_course_material_peer_or_self_review_data(
            &mut conn,
            user.id,
            *exercise_id,
            models_requests::fetch_service_info,
            file_store.as_ref(),
            app_conf.as_ref(),
        )
        .await?;
    let give_peer_review_claim =
        if let Some(to_review) = &course_material_peer_or_self_review_data.answer_to_review {
            Some(
                GivePeerReviewClaim::expiring_in_1_day(
                    to_review.exercise_slide_submission_id,
                    course_material_peer_or_self_review_data
                        .peer_or_self_review_config
                        .id,
                )
                .sign(&jwt_key)?,
            )
        } else {
            None
        };

    let res = CourseMaterialPeerOrSelfReviewDataWithToken {
        course_material_peer_or_self_review_data,
        token: give_peer_review_claim,
    };
    token.authorized_ok(web::Json(res))
}

/**
GET `/api/v0/course-material/exercises/:exercise_id/peer-review-received` - Get peer review recieved from other student for an exercise. This includes peer review submitted and the question asociated with it.
*/
#[utoipa::path(
    get,
    path = "/{exercise_id}/exercise-slide-submission/{exercise_slide_submission_id}/peer-or-self-reviews-received",
    operation_id = "fetchPeerReviewDataReceivedByExerciseId",
    tag = "course-material-exercises",
    params(
        ("exercise_id" = Uuid, Path, description = "Exercise id"),
        ("exercise_slide_submission_id" = Uuid, Path, description = "Exercise slide submission id")
    ),
    responses(
        (status = 200, description = "Peer reviews received", body = PeerOrSelfReviewsReceived)
    )
)]
#[instrument(skip_all, fields(params = ?params))]
async fn get_peer_reviews_received(
    pool: web::Data<PgPool>,
    params: web::Path<(Uuid, Uuid)>,
    user: AuthUser,
) -> ControllerResult<web::Json<PeerOrSelfReviewsReceived>> {
    let mut conn = pool.acquire().await?;
    let (exercise_id, exercise_slide_submission_id) = params.into_inner();
    let peer_review_data = models::exercise_task_submissions::get_peer_reviews_received(
        &mut conn,
        exercise_id,
        exercise_slide_submission_id,
        user.id,
    )
    .await?;
    let token = skip_authorize();
    token.authorized_ok(web::Json(peer_review_data))
}

/**
POST `/api/v0/course-material/exercises/:exercise_id/submissions` - Post new submission for an
exercise.

# Example
```http
POST /api/v0/course-material/exercises/:exercise_id/submissions HTTP/1.1
Content-Type: application/json

{
  "exercise_slide_id": "0125c21b-6afa-4652-89f7-56c48bd8ffe4",
  "exercise_task_answers": [
    {
      "exercise_task_id": "0125c21b-6afa-4652-89f7-56c48bd8ffe4",
      "answer": {
        "kind": "json",
        "data": { "selectedOptionId": "8f09e9a0-ac20-486a-ba29-704e7eeaf6af" }
      }
    }
  ]
}
```
*/
#[utoipa::path(
    post,
    path = "/{exercise_id}/submissions",
    operation_id = "postSubmission",
    tag = "course-material-exercises",
    params(
        ("exercise_id" = Uuid, Path, description = "Exercise id"),
        ("X-Answer-Proof" = Option<String>, Header, description = "The solved challenge from `answer-challenge`; required outside test mode")
    ),
    request_body = StudentExerciseSlideSubmission,
    responses(
        (
            status = 200,
            description = "Submission result",
            body = StudentExerciseSlideSubmissionResult
        ),
        (status = 409, description = "The challenge was issued at a lower difficulty than submitting now takes (`answer_proof_stale`); fetch a new one and submit again", body = crate::domain::error::ApiErrorResponse),
        (status = 422, description = "Among others: the challenge solution is missing (`answer_proof_missing`) or not accepted (`answer_proof_invalid`), or a named upload waits for another challenge to be spent (`upload_awaits_answer_proof`)", body = crate::domain::error::ApiErrorResponse)
    )
)]
#[allow(clippy::too_many_arguments)]
#[instrument(skip_all, fields(exercise_id = ?exercise_id))]
async fn post_submission(
    pool: web::Data<PgPool>,
    file_store: web::Data<dyn FileStore>,
    jwt_key: web::Data<JwtKey>,
    proofs: web::Data<AnswerProofs>,
    proof_header: AnswerProofHeader,
    exercise_id: web::Path<Uuid>,
    payload: web::Json<StudentExerciseSlideSubmission>,
    user: AuthUser,
    app_conf: web::Data<ApplicationConfiguration>,
) -> ControllerResult<web::Json<StudentExerciseSlideSubmissionResult>> {
    let submission = payload.0;
    let mut conn = pool.acquire().await?;
    let exercise = models::exercises::get_by_id(&mut conn, *exercise_id).await?;

    let token = authorize_exercise_access(&mut conn, Some(user.id), &exercise).await?;
    let result = process_submission(
        &mut conn,
        user.id,
        exercise,
        &submission,
        &proofs,
        proof_header.as_deref(),
        jwt_key.into_inner(),
        file_store.as_ref(),
        app_conf.as_ref(),
    )
    .await?;
    token.authorized_ok(web::Json(result))
}

/**
 * POST `/api/v0/course-material/exercises/:exercise_id/peer-or-self-reviews/start` - Post a signal indicating that
 * the user will start the peer or self reviewing process.
 *
 * This operation is only valid for exercises marked for peer reviews. No further submissions will be
 * accepted after posting to this endpoint.
 */
#[utoipa::path(
    post,
    path = "/{exercise_id}/peer-or-self-reviews/start",
    operation_id = "postStartPeerOrSelfReview",
    tag = "course-material-exercises",
    params(
        ("exercise_id" = Uuid, Path, description = "Exercise id")
    ),
    responses(
        (status = 200, description = "Peer or self review started", body = bool)
    )
)]
#[instrument(skip_all, fields(exercise_id = ?exercise_id))]
async fn start_peer_or_self_review(
    pool: web::Data<PgPool>,
    exercise_id: web::Path<Uuid>,
    user: AuthUser,
) -> ControllerResult<web::Json<bool>> {
    let mut conn = pool.acquire().await?;

    let exercise = models::exercises::get_by_id(&mut conn, *exercise_id).await?;

    crate::domain::exercises::enforce_chapter_locking(&mut conn, user.id, &exercise).await?;

    let user_exercise_state =
        user_exercise_states::get_users_current_by_exercise(&mut conn, user.id, &exercise).await?;
    let token = authorize_exercise_access(&mut conn, Some(user.id), &exercise).await?;
    models::library::peer_or_self_reviewing::start_peer_or_self_review_for_user(
        &mut conn,
        user_exercise_state,
        &exercise,
    )
    .await?;

    token.authorized_ok(web::Json(true))
}

/**
 * POST `/api/v0/course-material/exercises/:exercise_id/peer-or-self-reviews - Post a peer review or a self review for an
 * exercise submission.
 */
#[utoipa::path(
    post,
    path = "/{exercise_id}/peer-or-self-reviews",
    operation_id = "postPeerOrSelfReviewSubmission",
    tag = "course-material-exercises",
    params(
        ("exercise_id" = Uuid, Path, description = "Exercise id")
    ),
    request_body = CourseMaterialPeerOrSelfReviewSubmission,
    responses(
        (status = 200, description = "Peer or self review submitted", body = bool)
    )
)]
#[instrument(skip_all, fields(exercise_id = ?exercise_id))]
async fn submit_peer_or_self_review(
    pool: web::Data<PgPool>,
    exercise_id: web::Path<Uuid>,
    payload: web::Json<CourseMaterialPeerOrSelfReviewSubmission>,
    user: AuthUser,
    jwt_key: web::Data<JwtKey>,
) -> ControllerResult<web::Json<bool>> {
    let mut conn = pool.acquire().await?;
    let payload = payload.into_inner();
    let exercise = models::exercises::get_non_deleted_by_id(&mut conn, *exercise_id).await?;
    let token = authorize_exercise_access(&mut conn, Some(user.id), &exercise).await?;

    crate::domain::exercises::enforce_chapter_locking(&mut conn, user.id, &exercise).await?;

    // If the claim in the token validates, we can be sure that the user submitting this peer review got the peer review candidate from the backend.
    // The validation prevents users from chaging which answer they peer review.
    let claim = GivePeerReviewClaim::validate(&payload.token, &jwt_key)?;
    if claim.exercise_slide_submission_id != payload.exercise_slide_submission_id
        || claim.peer_or_self_review_config_id != payload.peer_or_self_review_config_id
    {
        return Err(ControllerError::new(
            ControllerErrorType::BadRequest,
            "You are not allowed to review this answer.".to_string(),
            None,
        ));
    }

    let giver_user_exercise_state =
        user_exercise_states::get_users_current_by_exercise(&mut conn, user.id, &exercise).await?;
    let exercise_slide_submission: models::exercise_slide_submissions::ExerciseSlideSubmission =
        models::exercise_slide_submissions::get_by_id(
            &mut conn,
            payload.exercise_slide_submission_id,
        )
        .await?;
    if exercise_slide_submission.exercise_id != exercise.id
        || exercise_slide_submission.course_id != exercise.course_id
    {
        return Err(controller_err!(
            Forbidden,
            "Reviewed submission does not belong to the requested exercise".to_string()
        ));
    }

    let peer_or_self_review_config = peer_or_self_review_configs::get_by_exercise_or_course_id(
        &mut conn,
        &exercise,
        exercise.get_course_id()?,
    )
    .await?;
    if peer_or_self_review_config.id != payload.peer_or_self_review_config_id {
        return Err(controller_err!(
            Forbidden,
            "Peer review configuration does not belong to the requested exercise".to_string()
        ));
    }

    if let Some(receiver_course_id) = exercise_slide_submission.course_id {
        let receiver_user_exercise_state = user_exercise_states::get_user_exercise_state_if_exists(
            &mut conn,
            exercise_slide_submission.user_id,
            exercise.id,
            CourseOrExamId::Course(receiver_course_id),
        )
        .await?;
        if let Some(receiver_user_exercise_state) = receiver_user_exercise_state {
            let mut tx = conn.begin().await?;

            models::library::peer_or_self_reviewing::create_peer_or_self_review_submission_for_user(
                &mut tx,
                &exercise,
                giver_user_exercise_state,
                receiver_user_exercise_state,
                payload,
            )
            .await?;

            // Get updater receiver state after possible update above
            let updated_receiver_state = user_exercise_states::get_user_exercise_state_if_exists(
                &mut tx,
                exercise_slide_submission.user_id,
                exercise.id,
                CourseOrExamId::Course(receiver_course_id),
            )
            .await?
            .ok_or_else(|| {
                ModelError::new(
                    ModelErrorType::Generic,
                    "Receiver exercise state not found".to_string(),
                    None,
                )
            })?;

            let _ = models::library::peer_or_self_reviewing::reset_exercise_if_needed_if_zero_points_from_review(
                &mut tx,
                &peer_or_self_review_config,
                &updated_receiver_state,
            ).await?;

            tx.commit().await?;
        } else {
            warn!(
                "No user exercise state found for receiver's exercise slide submission id: {}",
                exercise_slide_submission.id
            );
            return Err(ControllerError::new(
                ControllerErrorType::BadRequest,
                "No user exercise state found for receiver's exercise slide submission."
                    .to_string(),
                None,
            ));
        }
    } else {
        warn!(
            "No course instance id found for receiver's exercise slide submission id: {}",
            exercise_slide_submission.id
        );
        return Err(ControllerError::new(
            ControllerErrorType::BadRequest,
            "No course instance id found for receiver's exercise slide submission.".to_string(),
            None,
        ));
    }
    token.authorized_ok(web::Json(true))
}

/**
 * POST `/api/v0/course-material/exercises/:exercise_id/flag-peer-review-answer - Post a report of an answer in peer review made by a student
 */
#[utoipa::path(
    post,
    path = "/{exercise_id}/flag-peer-review-answer",
    operation_id = "postFlagAnswerInPeerReview",
    tag = "course-material-exercises",
    params(
        ("exercise_id" = Uuid, Path, description = "Exercise id")
    ),
    request_body = NewFlaggedAnswerWithToken,
    responses(
        (status = 200, description = "Created flagged answer", body = FlaggedAnswer)
    )
)]
#[instrument(skip_all)]
async fn post_flag_answer_in_peer_review(
    pool: web::Data<PgPool>,
    payload: web::Json<NewFlaggedAnswerWithToken>,
    user: AuthUser,
    jwt_key: web::Data<JwtKey>,
) -> ControllerResult<web::Json<FlaggedAnswer>> {
    let mut conn = pool.acquire().await?;

    let claim = GivePeerReviewClaim::validate(&payload.token, &jwt_key)?;
    if claim.exercise_slide_submission_id != payload.submission_id
        || claim.peer_or_self_review_config_id != payload.peer_or_self_review_config_id
    {
        return Err(ControllerError::new(
            ControllerErrorType::BadRequest,
            "You are not allowed to report this answer.".to_string(),
            None,
        ));
    }

    let insert_result =
        models::flagged_answers::insert_flagged_answer_and_move_to_manual_review_if_needed(
            &mut conn,
            payload.into_inner(),
            user.id,
        )
        .await?;

    let token = skip_authorize();
    token.authorized_ok(web::Json(insert_result))
}

/// A share link a student created, to a paste or to one of their submissions.
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, utoipa::ToSchema)]
pub struct AnswerShareLink {
    /// The URL to hand out.
    pub paste_url: String,
    /// The token in the URL, which `DELETE /api/v0/main-frontend/shared-submissions/{token}` takes
    /// to remove the link.
    pub share_id: Uuid,
}

impl AnswerShareLink {
    fn new(app_conf: &ApplicationConfiguration, share_id: Uuid) -> Self {
        Self {
            paste_url: submission_sharing::shared_submission_url(app_conf, share_id),
            share_id,
        }
    }
}

/**
POST `/api/v0/course-material/exercises/:exercise_id/pastes` - Stores the student's answer to a
slide as an ungraded paste and returns a link to share it.

Takes the same body as a submit, and checks its answers the same way, but uses no try, awards no
points and is accepted after the deadline. The paste and its link are created together. Opening
the link follows `GET /api/v0/main-frontend/shared-submissions/:token`.
*/
#[utoipa::path(
    post,
    path = "/{exercise_id}/pastes",
    operation_id = "postAnswerPaste",
    tag = "course-material-exercises",
    params(
        ("exercise_id" = Uuid, Path, description = "Exercise id"),
        ("X-Answer-Proof" = Option<String>, Header, description = "The solved challenge from `answer-challenge`; required outside test mode")
    ),
    request_body = StudentExerciseSlideSubmission,
    responses(
        (status = 200, description = "Link to the paste", body = AnswerShareLink),
        (status = 409, description = "The challenge was issued at a lower difficulty than pasting now takes (`answer_proof_stale`); fetch a new one and paste again", body = crate::domain::error::ApiErrorResponse),
        (status = 401, description = "No user is signed in", body = crate::domain::error::ApiErrorResponse),
        (status = 403, description = "The course material or the exercise's chapter is not open to the user", body = crate::domain::error::ApiErrorResponse),
        (status = 404, description = "No such exercise, or it belongs to an exam", body = crate::domain::error::ApiErrorResponse),
        (status = 422, description = "The user never enrolled on the course (message_key `not_enrolled`), the answer is for a slide other than the user's (`wrong_exercise_slide`), names a task not on the slide or one twice, a `file` answer names no files or a `json` one names files, a named upload was reaped (`upload_expired`), was never uploaded for this exercise by this user (`unknown_upload`), was named more than once (`duplicate_upload`) or waits for another challenge to be spent (`upload_awaits_answer_proof`), or the challenge solution is missing (`answer_proof_missing`) or not accepted (`answer_proof_invalid`)", body = crate::domain::error::ApiErrorResponse),
        (status = 429, description = "The user keeps the maximum number of pastes of this exercise (`paste_limit_reached`), has pasted it too often recently (`paste_rate_limited`) or has created too many share links recently (`share_rate_limited`); the latter two come with `Retry-After`", body = crate::domain::error::ApiErrorResponse)
    )
)]
#[instrument(skip_all, fields(exercise_id = ?exercise_id))]
async fn post_answer_paste(
    pool: web::Data<PgPool>,
    proofs: web::Data<AnswerProofs>,
    proof_header: AnswerProofHeader,
    exercise_id: web::Path<Uuid>,
    payload: web::Json<StudentExerciseSlideSubmission>,
    user: AuthUser,
    app_conf: web::Data<ApplicationConfiguration>,
) -> ControllerResult<web::Json<AnswerShareLink>> {
    let answer = payload.into_inner();
    let mut conn = pool.acquire().await?;
    let exercise = models::exercises::get_by_id(&mut conn, *exercise_id).await?;
    let (token, course_id) =
        answer_snapshots::authorize_snapshotting(&mut conn, user.id, &exercise).await?;
    let selected_slide_id = user_exercise_states::get_user_exercise_state_if_exists(
        &mut conn,
        user.id,
        exercise.id,
        models::CourseOrExamId::Course(course_id),
    )
    .await?
    .and_then(|state| state.selected_exercise_slide_id);
    if selected_slide_id != Some(answer.exercise_slide_id) {
        return Err(controller_err!(
            BadRequest,
            "The answer is for a slide you were not given".to_string()
        )
        .with_message_key(MessageKey::WrongExerciseSlide));
    }
    let verified = answer_snapshots::verify_slide_answer(
        &mut conn,
        exercise.id,
        answer.exercise_slide_id,
        &answer.exercise_task_submissions,
    )
    .await?;
    let share = answer_snapshots::create_paste(
        &mut conn,
        answer_snapshots::SnapshotOwner {
            user_id: user.id,
            course_id,
            exercise_id: exercise.id,
        },
        verified,
        &proofs,
        proof_header.as_deref(),
    )
    .await?;
    token.authorized_ok(web::Json(AnswerShareLink::new(&app_conf, share.id)))
}

/**
POST `/api/v0/course-material/exercises/:exercise_id/submissions/:exercise_slide_submission_id/share`
- Creates a link to share one of the student's graded submissions of the exercise.

The course-material counterpart of the exercise-services client's share endpoint: nothing is
copied, and the link shows the submission with its grading.
*/
#[utoipa::path(
    post,
    path = "/{exercise_id}/submissions/{exercise_slide_submission_id}/share",
    operation_id = "postSubmissionShare",
    tag = "course-material-exercises",
    params(
        ("exercise_id" = Uuid, Path, description = "Exercise id"),
        ("exercise_slide_submission_id" = Uuid, Path, description = "The student's slide submission")
    ),
    responses(
        (status = 200, description = "Link to the submission", body = AnswerShareLink),
        (status = 401, description = "No user is signed in", body = crate::domain::error::ApiErrorResponse),
        (status = 403, description = "The course material or the exercise's chapter is not open to the user", body = crate::domain::error::ApiErrorResponse),
        (status = 404, description = "No such exercise, it belongs to an exam, or the submission is not the user's submission of it", body = crate::domain::error::ApiErrorResponse),
        (status = 422, description = "The user never enrolled on the course (message_key `not_enrolled`)", body = crate::domain::error::ApiErrorResponse),
        (status = 429, description = "The user has created too many share links recently (`share_rate_limited`), with `Retry-After`", body = crate::domain::error::ApiErrorResponse)
    )
)]
#[instrument(skip_all, fields(exercise_id = ?path.0, exercise_slide_submission_id = ?path.1))]
async fn post_submission_share(
    pool: web::Data<PgPool>,
    path: web::Path<(Uuid, Uuid)>,
    user: AuthUser,
    app_conf: web::Data<ApplicationConfiguration>,
) -> ControllerResult<web::Json<AnswerShareLink>> {
    let (exercise_id, exercise_slide_submission_id) = path.into_inner();
    let mut conn = pool.acquire().await?;
    let exercise = models::exercises::get_by_id(&mut conn, exercise_id).await?;
    let (token, _) =
        answer_snapshots::authorize_snapshotting(&mut conn, user.id, &exercise).await?;
    let share = submission_sharing::share_submission(
        &mut conn,
        exercise_slide_submission_id,
        Some(exercise.id),
        user.id,
    )
    .await?;
    token.authorized_ok(web::Json(AnswerShareLink::new(&app_conf, share.id)))
}

/**
Add a route for each controller in this module.

The name starts with an underline in order to appear before other functions in the module documentation.

We add the routes by calling the route method instead of using the route annotations because this method preserves the function signatures for documentation.
*/
pub fn _add_routes(cfg: &mut ServiceConfig) {
    cfg.route("/{exercise_id}", web::get().to(get_exercise))
        .route(
            "/{exercise_id}/answer-challenge",
            web::get().to(get_answer_challenge),
        )
        .route(
            "/{exercise_id}/peer-or-self-reviews",
            web::post().to(submit_peer_or_self_review),
        )
        .route(
            "/{exercise_id}/peer-or-self-reviews/start",
            web::post().to(start_peer_or_self_review),
        )
        .route(
            "/{exercise_id}/peer-review",
            web::get().to(get_peer_review_for_exercise),
        )
        .route(
            "/{exercise_id}/exercise-slide-submission/{exercise_slide_submission_id}/peer-or-self-reviews-received",
            web::get().to(get_peer_reviews_received),
        )
        .route(
            "/{exercise_id}/submissions",
            web::post().to(post_submission),
        )
        .route("/{exercise_id}/pastes", web::post().to(post_answer_paste))
        .route(
            "/{exercise_id}/submissions/{exercise_slide_submission_id}/share",
            web::post().to(post_submission_share),
        )
        .route(
            "/{exercise_id}/flag-peer-review-answer",
            web::post().to(post_flag_answer_in_peer_review),
        );
}
