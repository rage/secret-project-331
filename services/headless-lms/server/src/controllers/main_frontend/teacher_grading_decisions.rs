use crate::prelude::*;
use headless_lms_models::{
    teacher_grading_decisions::{NewTeacherGradingDecision, TeacherDecisionType},
    user_exercise_states::UserExerciseState,
};
use utoipa::OpenApi;

#[derive(OpenApi)]
#[openapi(paths(create_teacher_grading_decision))]
pub(crate) struct MainFrontendTeacherGradingDecisionsApiDoc;

/**
POST `/api/v0/main-frontend/teacher-grading-decisions` - Creates a new teacher grading decision, overriding the points a user has received from an exercise.
*/
#[utoipa::path(
    post,
    path = "",
    operation_id = "createTeacherGradingDecision",
    tag = "teacher_grading_decisions",
    request_body = NewTeacherGradingDecision,
    responses(
        (status = 200, description = "Teacher grading decision created", body = Option<UserExerciseState>)
    )
)]
#[instrument(skip_all)]
async fn create_teacher_grading_decision(
    payload: web::Json<NewTeacherGradingDecision>,
    pool: web::Data<PgPool>,
    user: AuthUser,
) -> ControllerResult<web::Json<Option<UserExerciseState>>> {
    let action = &payload.action;
    let exercise_id = payload.exercise_id;
    let user_exercise_state_id = payload.user_exercise_state_id;
    let manual_points = payload.manual_points;
    let justification = &payload.justification;
    let hidden = payload.hidden;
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
    // Nothing would ever reveal it, and the student would still get its points.
    if hidden && exercise.exam_id.is_none() {
        return Err(controller_err!(
            BadRequest,
            "Only a decision on an exam exercise can be hidden".to_string()
        ));
    }
    // A match rather than an if/else chain: a new decision type must be given points here
    // deliberately instead of silently falling through to "Invalid query".
    let points_given = match *action {
        TeacherDecisionType::FullPoints => exercise.score_maximum as f32,
        TeacherDecisionType::ZeroPoints
        | TeacherDecisionType::SuspectedPlagiarism
        | TeacherDecisionType::UnauthorizedAiUse
        | TeacherDecisionType::RejectAndReset
        | TeacherDecisionType::BadAnswer
        | TeacherDecisionType::Other => 0.0,
        TeacherDecisionType::CustomPoints => {
            let points = manual_points.unwrap_or(0.0);
            if points < 0.0 || points > exercise.score_maximum as f32 {
                return Err(controller_err!(
                    BadRequest,
                    "manual_points must be between 0 and the exercise's maximum points".to_string()
                ));
            }
            points
        }
    };

    info!(
        "Teacher took the following action: {:?}. Points given: {:?}.",
        &action, points_given
    );

    // RejectAndReset is the older single-action spelling of the same request.
    if payload.reset_exercise || *action == TeacherDecisionType::RejectAndReset {
        let course_id = student_state.course_id.ok_or_else(|| {
            ControllerError::new(
                ControllerErrorType::BadRequest,
                "Resetting the exercise requires it to belong to a course".to_string(),
                None,
            )
        })?;

        let _reset = models::exercises::reset_progress_by_course_id_user_ids_and_exercise_ids(
            &mut conn,
            course_id,
            &[student_state.user_id],
            &[student_state.exercise_id],
            Some(user.id),
            Some("reset-by-staff".to_string()),
        )
        .await?;

        // Recorded after the reset, with the plain insert since the reset soft-deleted the state
        // the upsert validates against. A decision predating its own reset reads as superseded.
        let _res = models::teacher_grading_decisions::add_teacher_grading_decision(
            &mut conn,
            user_exercise_state_id,
            *action,
            points_given,
            Some(user.id),
            justification.clone(),
            hidden,
        )
        .await?;

        return token.authorized_ok(web::Json(None));
    }

    let _res = models::teacher_grading_decisions::upsert_by_state_id_and_exercise_id(
        &mut conn,
        user_exercise_state_id,
        student_state.exercise_id,
        *action,
        points_given,
        Some(user.id),
        justification.clone(),
        hidden,
    )
    .await?;

    let new_user_exercise_state = models::user_exercise_states::recalculate_by_id_and_exercise_id(
        &mut conn,
        user_exercise_state_id,
        student_state.exercise_id,
    )
    .await?;

    if let Some(course_id) = new_user_exercise_state.course_id {
        // Since the teacher just reviewed the submission we should mark possible peer review queue entries so that they won't be given to others to review. Receiving peer reviews for this answer now would not make much sense.
        models::peer_review_queue_entries::remove_queue_entries_for_unusual_reason(
            &mut conn,
            new_user_exercise_state.user_id,
            new_user_exercise_state.exercise_id,
            course_id,
        )
        .await?;
    }

    token.authorized_ok(web::Json(Some(new_user_exercise_state)))
}

pub fn _add_routes(cfg: &mut ServiceConfig) {
    cfg.route("", web::post().to(create_teacher_grading_decision));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controllers::main_frontend::exercise_slide_submissions;
    use crate::test_helper::*;
    use actix_session::{Session, SessionMiddleware, storage::CookieSessionStore};
    use actix_web::cookie::Key;
    use actix_web::http::StatusCode;
    use actix_web::{App, test};
    use models::roles::{RoleDomain, UserRole};
    use serde_json::json;

    /// Puts a user into the session without a login flow, so `AuthUser` resolves.
    async fn test_login(user_id: web::Path<Uuid>, session: Session) -> HttpResponse {
        let now = Utc::now();
        let user = models::users::User {
            id: *user_id,
            created_at: now,
            updated_at: now,
            deleted_at: None,
            upstream_id: None,
            email_domain: None,
        };
        crate::domain::authentication::remember(&session, user).expect("session");
        HttpResponse::Ok().finish()
    }

    #[derive(Clone, Copy)]
    enum Route {
        Decision,
        ExamGrading,
    }

    /// Gives `points` through `route` for a student's answer to a course or an exam exercise.
    /// Returns the response status and whether a decision was stored.
    async fn give_points(
        route: Route,
        in_exam: bool,
        points: f32,
        hidden: bool,
    ) -> (StatusCode, bool) {
        let mut conn = IsolatedConn::init().await;
        let mut tx = conn.begin().await;
        insert_data!(tx: tx; user: teacher, org: org, course: course, instance: _instance, :course_module, chapter: chapter, page: page, exercise: exercise, slide: _slide, task: _task);
        insert_data!(tx: tx; user: student);
        models::roles::insert(tx.as_mut(), teacher, UserRole::Admin, RoleDomain::Global)
            .await
            .expect("role");
        let exam = if in_exam {
            let exam = models::exams::insert(
                tx.as_mut(),
                PKeyPolicy::Generate,
                &models::exams::NewExam {
                    name: "Exam".to_string(),
                    starts_at: None,
                    ends_at: None,
                    time_minutes: 60,
                    organization_id: org,
                    minimum_points_treshold: 0,
                    grade_manually: true,
                },
            )
            .await
            .expect("exam");
            models::exercises::move_to_exam_for_tests(tx.as_mut(), exercise, exam)
                .await
                .expect("move the exercise into the exam");
            Some(exam)
        } else {
            None
        };
        let state = models::user_exercise_states::get_or_create_user_exercise_state(
            tx.as_mut(),
            student,
            exercise,
            (!in_exam).then_some(course),
            exam,
        )
        .await
        .expect("exercise state")
        .id;
        tx.commit().await;

        let pool = PgPool::connect(&isolated_database_url().await)
            .await
            .expect("pool");
        let app = test::init_service(
            App::new()
                .app_data(web::Data::new(pool.clone()))
                .app_data(web::Data::new(init_app_conf().expect("app conf")))
                .route("/test-login/{user_id}", web::post().to(test_login))
                .service(web::scope("/decisions").configure(_add_routes))
                .service(
                    web::scope("/submissions").configure(exercise_slide_submissions::_add_routes),
                )
                .wrap(
                    SessionMiddleware::builder(CookieSessionStore::default(), Key::generate())
                        .cookie_secure(false)
                        .build(),
                ),
        )
        .await;
        let login = test::TestRequest::post()
            .uri(&format!("/test-login/{teacher}"))
            .to_request();
        let login = test::call_service(&app, login).await;
        let session = login
            .response()
            .cookies()
            .next()
            .expect("session cookie")
            .into_owned();
        let request = match route {
            Route::Decision => test::TestRequest::post().uri("/decisions"),
            Route::ExamGrading => {
                test::TestRequest::put().uri("/submissions/add-teacher-grading-for-exam-submission")
            }
        }
        .cookie(session)
        .set_json(json!({
            "user_exercise_state_id": state,
            "exercise_id": exercise,
            "action": "CustomPoints",
            "manual_points": points,
            "justification": null,
            "hidden": hidden,
            "reset_exercise": false,
        }))
        .to_request();
        let status = test::call_service(&app, request).await.status();
        let mut conn = pool.acquire().await.expect("connection");
        let decision = models::teacher_grading_decisions::try_to_get_latest_grading_decision_by_user_exercise_state_id(&mut conn, state)
            .await
            .expect("decision");
        (status, decision.is_some())
    }

    #[actix_web::test]
    async fn exam_grading_refuses_a_course_exercise() {
        assert_eq!(
            give_points(Route::ExamGrading, false, 0.0, true).await,
            (StatusCode::UNPROCESSABLE_ENTITY, false)
        );
    }

    #[actix_web::test]
    async fn exam_grading_refuses_negative_points() {
        assert_eq!(
            give_points(Route::ExamGrading, true, -1.0, true).await,
            (StatusCode::UNPROCESSABLE_ENTITY, false)
        );
    }

    #[actix_web::test]
    async fn exam_grading_accepts_an_exam_exercise() {
        assert_eq!(
            give_points(Route::ExamGrading, true, 0.0, true).await,
            (StatusCode::OK, true)
        );
    }

    #[actix_web::test]
    async fn a_decision_on_a_course_exercise_cannot_be_hidden() {
        assert_eq!(
            give_points(Route::Decision, false, 0.0, true).await,
            (StatusCode::UNPROCESSABLE_ENTITY, false)
        );
    }

    #[actix_web::test]
    async fn a_visible_decision_on_a_course_exercise_is_accepted() {
        assert_eq!(
            give_points(Route::Decision, false, 0.0, false).await,
            (StatusCode::OK, true)
        );
    }
}
