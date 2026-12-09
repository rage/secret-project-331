use chrono::{DateTime, Duration, Utc};
use headless_lms_models::{CourseOrExamId, ModelError, ModelErrorType, exercises::Exercise};
use models::{
    exams::{self, ExamEnrollment},
    exercises,
    library::progressing::UnmetChapter,
    pages::{self, Page},
    teacher_grading_decisions::{self, TeacherGradingDecision},
    user_exercise_states,
};
use utoipa::{OpenApi, ToSchema};

use crate::{domain::authorization::AuthorizationToken, prelude::*};

/// Allows reading an exam's content: to its staff, or to a user who has enrolled, which is only
/// possible once the exam has started.
pub(crate) async fn authorize_exam_content_access(
    conn: &mut PgConnection,
    exam_id: Uuid,
    user_id: Uuid,
) -> Result<AuthorizationToken, ControllerError> {
    if exams::get_enrollment(conn, exam_id, user_id)
        .await?
        .is_some()
    {
        return Ok(skip_authorize());
    }
    Ok(authorize(conn, Act::Teach, Some(user_id), Res::Exam(exam_id)).await?)
}

#[derive(OpenApi)]
#[openapi(paths(
    enrollment,
    enroll,
    fetch_exam_for_user,
    fetch_exam_for_testing,
    update_show_exercise_answers,
    reset_exam_progress,
    end_exam_time
))]
pub(crate) struct CourseMaterialExamsApiDoc;

/**
GET /api/v0/course-material/exams/:id/enrollment
*/
#[utoipa::path(
    get,
    path = "/{id}/enrollment",
    operation_id = "fetchExamEnrollment",
    tag = "course-material-exams",
    params(
        ("id" = Uuid, Path, description = "Exam id")
    ),
    responses(
        (status = 200, description = "Exam enrollment", body = Option<ExamEnrollment>)
    )
)]
#[instrument(skip_all, fields(exam_id = ?exam_id))]
pub async fn enrollment(
    pool: web::Data<PgPool>,
    exam_id: web::Path<Uuid>,
    user: AuthUser,
) -> ControllerResult<web::Json<Option<ExamEnrollment>>> {
    let mut conn = pool.acquire().await?;
    let enrollment = exams::get_enrollment(&mut conn, *exam_id, user.id).await?;
    let token = authorize(&mut conn, Act::Teach, Some(user.id), Res::Exam(*exam_id)).await?;
    token.authorized_ok(web::Json(enrollment))
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, ToSchema)]

pub struct IsTeacherTesting {
    pub is_teacher_testing: bool,
}
/**
POST /api/v0/course-material/exams/:id/enroll
*/
#[utoipa::path(
    post,
    path = "/{id}/enroll",
    operation_id = "enrollInExam",
    tag = "course-material-exams",
    params(
        ("id" = Uuid, Path, description = "Exam id")
    ),
    request_body = IsTeacherTesting,
    responses(
        (status = 200, description = "Enrollment created", body = ())
    )
)]
#[instrument(skip_all, fields(exam_id = ?exam_id))]
pub async fn enroll(
    pool: web::Data<PgPool>,
    exam_id: web::Path<Uuid>,
    user: AuthUser,
    payload: web::Json<IsTeacherTesting>,
) -> ControllerResult<web::Json<()>> {
    let mut conn = pool.acquire().await?;
    let exam = exams::get(&mut conn, *exam_id).await?;

    // enroll if teacher is testing regardless of exams starting time
    if payload.is_teacher_testing {
        let token = authorize(&mut conn, Act::Edit, Some(user.id), Res::Exam(*exam_id)).await?;
        exams::enroll(&mut conn, *exam_id, user.id, payload.is_teacher_testing).await?;
        return token.authorized_ok(web::Json(()));
    }

    // check that the exam is not over
    let now = Utc::now();
    if exam.ended_at_or(now, false) {
        return Err(ControllerError::new(
            ControllerErrorType::Forbidden,
            "Exam is over".to_string(),
            None,
        ));
    }

    if exam.started_at_or(now, false) {
        // This check should probably be handled in the authorize function but I'm not sure of
        // the proper action type.
        let can_start =
            models::library::progressing::user_can_take_exam(&mut conn, *exam_id, user.id).await?;
        if !can_start {
            return Err(ControllerError::new(
                ControllerErrorType::Forbidden,
                "User is not allowed to enroll to the exam.".to_string(),
                None,
            ));
        }
        exams::enroll(&mut conn, *exam_id, user.id, payload.is_teacher_testing).await?;
        let token = skip_authorize();
        return token.authorized_ok(web::Json(()));
    }

    // no start time defined or it's still upcoming
    Err(ControllerError::new(
        ControllerErrorType::Forbidden,
        "Exam has not started yet".to_string(),
        None,
    ))
}

#[derive(Debug, Serialize, ToSchema)]

pub struct ExamData {
    pub id: Uuid,
    pub name: String,
    pub instructions: serde_json::Value,
    pub starts_at: DateTime<Utc>,
    pub ends_at: DateTime<Utc>,
    pub ended: bool,
    pub time_minutes: i32,
    pub enrollment_data: ExamEnrollmentData,
    pub language: String,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(tag = "tag")]
pub enum ExamEnrollmentData {
    /// The student has enrolled to the exam and started it.
    EnrolledAndStarted {
        page_id: Uuid,
        page: Box<Page>,
        enrollment: ExamEnrollment,
    },
    /// The student has not enrolled to the exam yet. However, the the exam is open.
    NotEnrolled {
        can_enroll: bool,
        /// Chapters where the student hasn't met the per-chapter requirements for taking the exam.
        unmet_chapters: Vec<UnmetChapter>,
    },
    /// The exam's start time is in the future, no one can enroll yet.
    NotYetStarted,
    /// The exam is still open but the student has run out of time.
    StudentTimeUp,
    // Exam is still open but student can view published grading results
    StudentCanViewGrading {
        gradings: Vec<(TeacherGradingDecision, Exercise)>,
        enrollment: ExamEnrollment,
    },
}

/**
GET /api/v0/course-material/exams/:id
*/
#[utoipa::path(
    get,
    path = "/{id}",
    operation_id = "fetchExam",
    tag = "course-material-exams",
    params(
        ("id" = Uuid, Path, description = "Exam id")
    ),
    responses(
        (status = 200, description = "Exam data", body = ExamData)
    )
)]
#[instrument(skip_all, fields(exam_id = ?exam_id))]
pub async fn fetch_exam_for_user(
    pool: web::Data<PgPool>,
    exam_id: web::Path<Uuid>,
    user: AuthUser,
) -> ControllerResult<web::Json<ExamData>> {
    let mut conn = pool.acquire().await?;
    let exam = exams::get(&mut conn, *exam_id).await?;

    let starts_at = if let Some(starts_at) = exam.starts_at {
        starts_at
    } else {
        return Err(ControllerError::new(
            ControllerErrorType::Forbidden,
            "Cannot fetch exam that has no start time".to_string(),
            None,
        ));
    };
    let ends_at = if let Some(ends_at) = exam.ends_at {
        ends_at
    } else {
        return Err(ControllerError::new(
            ControllerErrorType::Forbidden,
            "Cannot fetch exam that has no end time".to_string(),
            None,
        ));
    };

    let ended = ends_at < Utc::now();

    if starts_at > Utc::now() {
        // exam has not started yet
        let token = authorize(&mut conn, Act::View, Some(user.id), Res::Exam(*exam_id)).await?;
        return token.authorized_ok(web::Json(ExamData {
            id: exam.id,
            name: exam.name,
            instructions: exam.instructions,
            starts_at,
            ends_at,
            ended,
            time_minutes: exam.time_minutes,
            enrollment_data: ExamEnrollmentData::NotYetStarted,
            language: exam.language,
        }));
    }

    let enrollment = match exams::get_enrollment(&mut conn, *exam_id, user.id).await? {
        Some(enrollment) => {
            if exam.grade_manually {
                // Get the grading results, if the student has any
                let teachers_grading_decisions_list =
                teacher_grading_decisions::get_all_latest_grading_decisions_by_user_id_and_exam_id(
                    &mut conn, user.id, *exam_id,
                )
                .await?;
                let teacher_grading_decisions: Vec<_> = teachers_grading_decisions_list
                    .iter()
                    .filter(|decision| decision.hidden == Some(false))
                    .cloned()
                    .collect();

                let exam_exercises =
                    exercises::get_exercises_by_exam_id(&mut conn, *exam_id).await?;

                let user_exercise_states =
                    user_exercise_states::get_all_for_user_and_course_or_exam(
                        &mut conn,
                        user.id,
                        CourseOrExamId::Exam(*exam_id),
                    )
                    .await?;

                let mut grading_decision_and_exercise_list: Vec<(
                    TeacherGradingDecision,
                    Exercise,
                )> = Vec::new();

                // Check if student has any published grading results they can view at the exam page
                for grading_decision in teachers_grading_decisions_list.into_iter() {
                    if let Some(hidden) = grading_decision.hidden
                        && !hidden
                    {
                        // Get the corresponding exercise for the grading result
                        for grading in teacher_grading_decisions.into_iter() {
                            let user_exercise_state = user_exercise_states
                                .iter()
                                .find(|state| state.id == grading.user_exercise_state_id)
                                .ok_or_else(|| {
                                    ModelError::new(
                                        ModelErrorType::Generic,
                                        "User_exercise_state not found",
                                        None,
                                    )
                                })?;

                            let exercise = exam_exercises
                                .iter()
                                .find(|exercise| exercise.id == user_exercise_state.exercise_id)
                                .ok_or_else(|| {
                                    ModelError::new(
                                        ModelErrorType::Generic,
                                        "Exercise not found",
                                        None,
                                    )
                                })?;

                            grading_decision_and_exercise_list.push((grading, exercise.clone()));
                        }

                        let token =
                            authorize(&mut conn, Act::View, Some(user.id), Res::Exam(*exam_id))
                                .await?;
                        return token.authorized_ok(web::Json(ExamData {
                            id: exam.id,
                            name: exam.name,
                            instructions: exam.instructions,
                            starts_at,
                            ends_at,
                            ended,
                            time_minutes: exam.time_minutes,
                            enrollment_data: ExamEnrollmentData::StudentCanViewGrading {
                                gradings: grading_decision_and_exercise_list,
                                enrollment,
                            },
                            language: exam.language,
                        }));
                    }
                }
                // user has ended the exam
                if enrollment.ended_at.is_some() {
                    let token: domain::authorization::AuthorizationToken =
                        authorize(&mut conn, Act::View, Some(user.id), Res::Exam(*exam_id)).await?;
                    return token.authorized_ok(web::Json(ExamData {
                        id: exam.id,
                        name: exam.name,
                        instructions: exam.instructions,
                        starts_at,
                        ends_at,
                        ended,
                        time_minutes: exam.time_minutes,
                        enrollment_data: ExamEnrollmentData::StudentTimeUp,
                        language: exam.language,
                    }));
                }
            }

            // user has started the exam
            if Utc::now() < ends_at
                && (Utc::now()
                    > enrollment.started_at + Duration::minutes(exam.time_minutes.into())
                    || enrollment.ended_at.is_some())
            {
                // exam is still open but the student's time has expired or student has ended their exam
                if enrollment.ended_at.is_none() {
                    exams::update_exam_ended_at(&mut conn, *exam_id, user.id, Utc::now()).await?;
                }
                let token: domain::authorization::AuthorizationToken =
                    authorize(&mut conn, Act::View, Some(user.id), Res::Exam(*exam_id)).await?;
                return token.authorized_ok(web::Json(ExamData {
                    id: exam.id,
                    name: exam.name,
                    instructions: exam.instructions,
                    starts_at,
                    ends_at,
                    ended,
                    time_minutes: exam.time_minutes,
                    enrollment_data: ExamEnrollmentData::StudentTimeUp,
                    language: exam.language,
                }));
            }
            enrollment
        }
        _ => {
            // user has not started the exam
            let token = authorize(&mut conn, Act::View, Some(user.id), Res::Exam(*exam_id)).await?;
            let eligibility =
                models::library::progressing::get_exam_eligibility(&mut conn, *exam_id, user.id)
                    .await?;
            return token.authorized_ok(web::Json(ExamData {
                id: exam.id,
                name: exam.name,
                instructions: exam.instructions,
                starts_at,
                ends_at,
                ended,
                time_minutes: exam.time_minutes,
                enrollment_data: ExamEnrollmentData::NotEnrolled {
                    can_enroll: eligibility.can_take_exam,
                    unmet_chapters: eligibility.unmet_chapters,
                },
                language: exam.language,
            }));
        }
    };

    let page = pages::get_page(&mut conn, exam.page_id).await?;

    let token = authorize(&mut conn, Act::View, Some(user.id), Res::Exam(*exam_id)).await?;
    token.authorized_ok(web::Json(ExamData {
        id: exam.id,
        name: exam.name,
        instructions: exam.instructions,
        starts_at,
        ends_at,
        ended,
        time_minutes: exam.time_minutes,
        enrollment_data: ExamEnrollmentData::EnrolledAndStarted {
            page_id: exam.page_id,
            page: Box::new(page),
            enrollment,
        },
        language: exam.language,
    }))
}

/**
GET /api/v0/course-material/exams/:id/fetch-exam-for-testing

Fetches an exam for testing.
*/
#[utoipa::path(
    get,
    path = "/testexam/{id}/fetch-exam-for-testing",
    operation_id = "fetchExamForTesting",
    tag = "course-material-exams",
    params(
        ("id" = Uuid, Path, description = "Exam id")
    ),
    responses(
        (status = 200, description = "Exam data for testing", body = ExamData)
    )
)]
#[instrument(skip_all, fields(exam_id = ?exam_id))]
pub async fn fetch_exam_for_testing(
    pool: web::Data<PgPool>,
    exam_id: web::Path<Uuid>,
    user: AuthUser,
) -> ControllerResult<web::Json<ExamData>> {
    let mut conn = pool.acquire().await?;
    let exam = exams::get(&mut conn, *exam_id).await?;

    let starts_at = Utc::now();
    let ends_at = if let Some(ends_at) = exam.ends_at {
        ends_at
    } else {
        return Err(ControllerError::new(
            ControllerErrorType::Forbidden,
            "Cannot fetch exam that has no end time".to_string(),
            None,
        ));
    };
    let ended = ends_at < Utc::now();

    let enrollment = match exams::get_enrollment(&mut conn, *exam_id, user.id).await? {
        Some(enrollment) => enrollment,
        _ => {
            // user has not started the exam
            let token = authorize(&mut conn, Act::Edit, Some(user.id), Res::Exam(*exam_id)).await?;
            let eligibility =
                models::library::progressing::get_exam_eligibility(&mut conn, *exam_id, user.id)
                    .await?;
            return token.authorized_ok(web::Json(ExamData {
                id: exam.id,
                name: exam.name,
                instructions: exam.instructions,
                starts_at,
                ends_at,
                ended,
                time_minutes: exam.time_minutes,
                enrollment_data: ExamEnrollmentData::NotEnrolled {
                    can_enroll: eligibility.can_take_exam,
                    unmet_chapters: eligibility.unmet_chapters,
                },
                language: exam.language,
            }));
        }
    };

    let page = pages::get_page(&mut conn, exam.page_id).await?;

    let token = authorize(&mut conn, Act::Edit, Some(user.id), Res::Exam(*exam_id)).await?;
    token.authorized_ok(web::Json(ExamData {
        id: exam.id,
        name: exam.name,
        instructions: exam.instructions,
        starts_at,
        ends_at,
        ended,
        time_minutes: exam.time_minutes,
        enrollment_data: ExamEnrollmentData::EnrolledAndStarted {
            page_id: exam.page_id,
            page: Box::new(page),
            enrollment,
        },
        language: exam.language,
    }))
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, ToSchema)]

pub struct ShowExerciseAnswers {
    pub show_exercise_answers: bool,
}
/**
POST /api/v0/course-material/exams/:id/update-show-exercise-answers

Used for testing an exam, updates wheter exercise answers are shown.
*/
#[utoipa::path(
    post,
    path = "/testexam/{id}/update-show-exercise-answers",
    operation_id = "updateShowExerciseAnswers",
    tag = "course-material-exams",
    params(
        ("id" = Uuid, Path, description = "Exam id")
    ),
    request_body = ShowExerciseAnswers,
    responses(
        (status = 200, description = "Show answers flag updated", body = ())
    )
)]
#[instrument(skip_all, fields(exam_id = ?exam_id))]
pub async fn update_show_exercise_answers(
    pool: web::Data<PgPool>,
    exam_id: web::Path<Uuid>,
    user: AuthUser,
    payload: web::Json<ShowExerciseAnswers>,
) -> ControllerResult<web::Json<()>> {
    let mut conn = pool.acquire().await?;
    let show_answers = payload.show_exercise_answers;
    let token = authorize(&mut conn, Act::Teach, Some(user.id), Res::Exam(*exam_id)).await?;
    exams::update_show_exercise_answers(&mut conn, *exam_id, user.id, show_answers).await?;
    token.authorized_ok(web::Json(()))
}

/**
POST /api/v0/course-material/exams/:id/reset-exam-progress

Used for testing an exam, resets exercise submissions and restarts the exam time.
*/
#[utoipa::path(
    post,
    path = "/testexam/{id}/reset-exam-progress",
    operation_id = "resetExamProgress",
    tag = "course-material-exams",
    params(
        ("id" = Uuid, Path, description = "Exam id")
    ),
    responses(
        (status = 200, description = "Exam progress reset", body = ())
    )
)]
#[instrument(skip_all, fields(exam_id = ?exam_id))]
pub async fn reset_exam_progress(
    pool: web::Data<PgPool>,
    exam_id: web::Path<Uuid>,
    user: AuthUser,
) -> ControllerResult<web::Json<()>> {
    let mut conn = pool.acquire().await?;
    let mut tx = conn.begin().await?;

    let token = authorize(&mut tx, Act::Teach, Some(user.id), Res::Exam(*exam_id)).await?;
    exams::reset_progress_by_exam_id_and_user_id(&mut tx, *exam_id, user.id).await?;
    exams::update_exam_start_time(&mut tx, *exam_id, user.id, Utc::now()).await?;

    tx.commit().await?;

    token.authorized_ok(web::Json(()))
}

/**
POST /api/v0/course-material/exams/:id/end-exam-time

Used for marking the students exam as ended in the exam enrollment
*/
#[utoipa::path(
    post,
    path = "/{id}/end-exam-time",
    operation_id = "endExamTime",
    tag = "course-material-exams",
    params(
        ("id" = Uuid, Path, description = "Exam id")
    ),
    responses(
        (status = 200, description = "Exam end time updated", body = ())
    )
)]
#[instrument(skip_all, fields(exam_id = ?exam_id))]
pub async fn end_exam_time(
    pool: web::Data<PgPool>,
    exam_id: web::Path<Uuid>,
    user: AuthUser,
) -> ControllerResult<web::Json<()>> {
    let mut conn = pool.acquire().await?;

    let ended_at = Utc::now();
    models::exams::update_exam_ended_at(&mut conn, *exam_id, user.id, ended_at).await?;

    let token = authorize(&mut conn, Act::View, Some(user.id), Res::Exam(*exam_id)).await?;
    token.authorized_ok(web::Json(()))
}

/**
Add a route for each controller in this module.

The name starts with an underline in order to appear before other functions in the module documentation.

We add the routes by calling the route method instead of using the route annotations because this method preserves the function signatures for documentation.
*/
pub fn _add_routes(cfg: &mut ServiceConfig) {
    cfg.route("/{id}/enrollment", web::get().to(enrollment))
        .route("/{id}/enroll", web::post().to(enroll))
        .route("/{id}", web::get().to(fetch_exam_for_user))
        .route(
            "/testexam/{id}/fetch-exam-for-testing",
            web::get().to(fetch_exam_for_testing),
        )
        .route(
            "/testexam/{id}/update-show-exercise-answers",
            web::post().to(update_show_exercise_answers),
        )
        .route(
            "/testexam/{id}/reset-exam-progress",
            web::post().to(reset_exam_progress),
        )
        .route("/{id}/end-exam-time", web::post().to(end_exam_time));
}
