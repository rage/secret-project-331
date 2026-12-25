use crate::{domain::models_requests, prelude::*};
use headless_lms_models::exercise_slide_submissions::ExerciseSlideSubmissionInfo;
use models::{
    teacher_grading_decisions::{
        NewTeacherGradingDecision, TeacherDecisionType, TeacherGradingDecision,
    },
    user_exercise_states::UserExerciseState,
};
use utoipa::{OpenApi, ToSchema};

#[derive(OpenApi)]
#[openapi(paths(get_submission_info, get_user_exercise_state_info, add_teacher_grading))]
pub(crate) struct MainFrontendExerciseSlideSubmissionsApiDoc;

/**
GET `/api/v0/main-frontend/exercise-slide-submissions/{submission_id}/info"`- Returns data necessary for rendering a submission.
*/
#[utoipa::path(
    get,
    path = "/{submission_id}/info",
    operation_id = "getExerciseSlideSubmissionInfo",
    tag = "exercise_slide_submissions",
    params(
        ("submission_id" = Uuid, Path, description = "Exercise slide submission id")
    ),
    responses(
        (status = 200, description = "Exercise slide submission info", body = ExerciseSlideSubmissionInfo)
    )
)]
#[instrument(skip_all, fields(submission_id = ?submission_id))]
async fn get_submission_info(
    submission_id: web::Path<Uuid>,
    pool: web::Data<PgPool>,
    user: AuthUser,
    file_store: web::Data<dyn FileStore>,
    app_conf: web::Data<ApplicationConfiguration>,
) -> ControllerResult<web::Json<ExerciseSlideSubmissionInfo>> {
    let mut conn = pool.acquire().await?;
    let token = authorize(
        &mut conn,
        Act::Teach,
        Some(user.id),
        Res::ExerciseSlideSubmission(*submission_id),
    )
    .await?;

    let submission_id_uuid = submission_id.into_inner();

    // First get the submission to find the correct user_id
    let submission =
        models::exercise_slide_submissions::get_by_id(&mut conn, submission_id_uuid).await?;

    let res = models::exercise_slide_submissions::get_exercise_slide_submission_info(
        &mut conn,
        submission_id_uuid,
        submission.user_id,
        models_requests::fetch_service_info,
        true,
        file_store.as_ref(),
        app_conf.as_ref(),
    )
    .await?;

    token.authorized_ok(web::Json(res))
}

#[derive(Debug, Deserialize, ToSchema)]

pub struct ExerciseStateIds {
    exercise_id: Uuid,
    user_id: Uuid,
}
/**
GET `/api/v0/main-frontend/exercise-slide-submissions/{exam_id}/{exercise_id}/{user_id}/user-exercise-state-info`-
*/
#[utoipa::path(
    get,
    path = "/{exam_id}/user-exercise-state-info",
    operation_id = "getExamUserExerciseStateInfo",
    tag = "exercise_slide_submissions",
    params(
        ("exam_id" = Uuid, Path, description = "Exam id"),
        ("exercise_id" = Uuid, Query, description = "Exercise id"),
        ("user_id" = Uuid, Query, description = "User id")
    ),
    responses(
        (status = 200, description = "User exercise state for the exam submission", body = UserExerciseState)
    )
)]
#[instrument(skip_all, fields(exam_id = ?exam_id))]
async fn get_user_exercise_state_info(
    exam_id: web::Path<Uuid>,
    pool: web::Data<PgPool>,
    query_ids: web::Query<ExerciseStateIds>,
    user: AuthUser,
) -> ControllerResult<web::Json<UserExerciseState>> {
    let mut conn = pool.acquire().await?;
    let token = authorize(&mut conn, Act::Teach, Some(user.id), Res::Exam(*exam_id)).await?;

    let res = models::user_exercise_states::get_or_create_user_exercise_state(
        &mut conn,
        query_ids.user_id,
        query_ids.exercise_id,
        None,
        Some(*exam_id),
    )
    .await?;
    token.authorized_ok(web::Json(res))
}

/**
PUT `/api/v0/main-frontend/exercise-slide-submissions/add_teacher_grading"` - Adds a new teacher grading decision, without updating user exercise state
*/
#[utoipa::path(
    put,
    path = "/add-teacher-grading-for-exam-submission",
    operation_id = "addTeacherGradingForExamSubmission",
    tag = "exercise_slide_submissions",
    request_body = NewTeacherGradingDecision,
    responses(
        (status = 200, description = "Created teacher grading decision", body = TeacherGradingDecision)
    )
)]
#[instrument(skip_all)]
async fn add_teacher_grading(
    payload: web::Json<NewTeacherGradingDecision>,
    pool: web::Data<PgPool>,
    user: AuthUser,
) -> ControllerResult<web::Json<TeacherGradingDecision>> {
    let action = &payload.action;
    let exercise_id = payload.exercise_id;
    let user_exercise_state_id = payload.user_exercise_state_id;
    let manual_points = payload.manual_points;
    let justification = &payload.justification;
    let mut conn = pool.acquire().await?;

    let student_state =
        models::user_exercise_states::get_by_id(&mut conn, user_exercise_state_id).await?;
    if student_state.exercise_id != exercise_id {
        return Err(controller_err!(
            Forbidden,
            "User exercise state does not belong to the requested exercise".to_string()
        ));
    }
    let exercise =
        models::exercises::get_non_deleted_by_id(&mut conn, student_state.exercise_id).await?;
    if exercise.course_id != student_state.course_id || exercise.exam_id != student_state.exam_id {
        return Err(controller_err!(
            Forbidden,
            "User exercise state does not match the requested exercise context".to_string()
        ));
    }

    let token = authorize(
        &mut conn,
        Act::Edit,
        Some(user.id),
        Res::Exercise(student_state.exercise_id),
    )
    .await?;

    // The points of a hidden decision wait for the exam's grades to be released.
    if exercise.exam_id.is_none() {
        return Err(controller_err!(
            BadRequest,
            "Only answers to exam exercises can be graded here".to_string()
        ));
    }

    let points_given;
    if *action == TeacherDecisionType::CustomPoints {
        let max_points = exercise.score_maximum as f32;

        points_given = manual_points.unwrap_or(0.0);

        if points_given < 0.0 {
            return Err(controller_err!(
                BadRequest,
                "Cannot give negative points".to_string()
            ));
        }
        if max_points < points_given {
            return Err(ControllerError::new(
                ControllerErrorType::BadRequest,
                "Cannot give more points than maximum score".to_string(),
                None,
            ));
        }
    } else {
        return Err(ControllerError::new(
            ControllerErrorType::BadRequest,
            "Invalid query".to_string(),
            None,
        ));
    }

    info!(
        "Teacher took the following action: {:?}. Points given: {:?}.",
        &action, points_given
    );

    let res = models::teacher_grading_decisions::upsert_by_state_id_and_exercise_id(
        &mut conn,
        user_exercise_state_id,
        student_state.exercise_id,
        *action,
        points_given,
        Some(user.id),
        justification.clone(),
        true,
    )
    .await?;

    token.authorized_ok(web::Json(res))
}

pub fn _add_routes(cfg: &mut ServiceConfig) {
    cfg.route("/{submission_id}/info", web::get().to(get_submission_info))
        .route(
            "/{exam_id}/user-exercise-state-info",
            web::get().to(get_user_exercise_state_info),
        )
        .route(
            "/add-teacher-grading-for-exam-submission",
            web::put().to(add_teacher_grading),
        );
}
