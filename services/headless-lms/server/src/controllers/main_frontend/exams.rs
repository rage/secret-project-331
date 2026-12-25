use std::collections::HashMap;

use futures::future;

use chrono::Utc;
use headless_lms_models::user_exercise_states::UserExerciseState;
use models::{
    course_exams,
    exams::{self, Exam, NewExam},
    exercise_slide_submissions::{
        ExerciseSlideSubmissionAndUserExerciseState,
        ExerciseSlideSubmissionAndUserExerciseStateList,
    },
    exercises::Exercise,
    library::user_exercise_state_updater,
    teacher_grading_decisions,
};
use utoipa::{OpenApi, ToSchema};

use crate::{
    domain::csv_export::{
        general_export, points::ExamPointExportOperation,
        submissions::ExamSubmissionExportOperation,
    },
    prelude::*,
};

#[derive(OpenApi)]
#[openapi(paths(
    get_exam,
    set_course,
    unset_course,
    export_points,
    export_submissions,
    edit_exam,
    duplicate_exam,
    get_exercise_slide_submissions_and_user_exercise_states_with_exam_id,
    get_exercise_slide_submissions_and_user_exercise_states_with_exercise_id,
    release_grades,
    get_exercises_with_exam_id
))]
pub(crate) struct MainFrontendExamsApiDoc;

/**
GET `/api/v0/main-frontend/exams/:id
*/
#[utoipa::path(
    get,
    path = "/{id}",
    operation_id = "getExam",
    tag = "exams",
    params(
        ("id" = Uuid, Path, description = "Exam id")
    ),
    responses(
        (status = 200, description = "Exam", body = Exam)
    )
)]
#[instrument(skip_all, fields(exam_id = ?exam_id))]
pub async fn get_exam(
    pool: web::Data<PgPool>,
    exam_id: web::Path<Uuid>,
    user: AuthUser,
) -> ControllerResult<web::Json<Exam>> {
    let mut conn = pool.acquire().await?;
    let token = authorize(&mut conn, Act::Teach, Some(user.id), Res::Exam(*exam_id)).await?;

    let exam = exams::get(&mut conn, *exam_id).await?;

    token.authorized_ok(web::Json(exam))
}

#[derive(Debug, Deserialize, ToSchema)]

pub struct ExamCourseInfo {
    course_id: Uuid,
}

/**
POST `/api/v0/main-frontend/exams/:id/set`
*/
#[utoipa::path(
    post,
    path = "/{id}/set",
    operation_id = "setExamCourse",
    tag = "exams",
    params(
        ("id" = Uuid, Path, description = "Exam id")
    ),
    request_body = ExamCourseInfo,
    responses(
        (status = 200, description = "Course set for exam")
    )
)]
#[instrument(skip_all, fields(exam_id = ?exam_id))]
pub async fn set_course(
    pool: web::Data<PgPool>,
    exam_id: web::Path<Uuid>,
    exam: web::Json<ExamCourseInfo>,
    user: AuthUser,
) -> ControllerResult<web::Json<()>> {
    let mut conn = pool.acquire().await?;
    let token = authorize(&mut conn, Act::Edit, Some(user.id), Res::Exam(*exam_id)).await?;
    let exam_identity = exams::get_identity_by_id(&mut conn, *exam_id).await?;
    let course = models::courses::get_course(&mut conn, exam.course_id).await?;
    if exam_identity.organization_id != course.organization_id {
        return Err(controller_err!(
            Forbidden,
            "Course does not belong to the same organization as the exam".to_string()
        ));
    }
    authorize(
        &mut conn,
        Act::Edit,
        Some(user.id),
        Res::Course(exam.course_id),
    )
    .await?;

    course_exams::upsert(&mut conn, *exam_id, exam.course_id).await?;

    token.authorized_ok(web::Json(()))
}

/**
POST `/api/v0/main-frontend/exams/:id/unset`
*/
#[utoipa::path(
    post,
    path = "/{id}/unset",
    operation_id = "unsetExamCourse",
    tag = "exams",
    params(
        ("id" = Uuid, Path, description = "Exam id")
    ),
    request_body = ExamCourseInfo,
    responses(
        (status = 200, description = "Course unset from exam")
    )
)]
#[instrument(skip_all, fields(exam_id = ?exam_id))]
pub async fn unset_course(
    pool: web::Data<PgPool>,
    exam_id: web::Path<Uuid>,
    exam: web::Json<ExamCourseInfo>,
    user: AuthUser,
) -> ControllerResult<web::Json<()>> {
    let mut conn = pool.acquire().await?;
    let token = authorize(&mut conn, Act::Edit, Some(user.id), Res::Exam(*exam_id)).await?;
    let exam_identity = exams::get_identity_by_id(&mut conn, *exam_id).await?;
    let course = models::courses::get_course(&mut conn, exam.course_id).await?;
    if exam_identity.organization_id != course.organization_id {
        return Err(controller_err!(
            Forbidden,
            "Course does not belong to the same organization as the exam".to_string()
        ));
    }
    authorize(
        &mut conn,
        Act::Edit,
        Some(user.id),
        Res::Course(exam.course_id),
    )
    .await?;

    course_exams::delete(&mut conn, *exam_id, exam.course_id).await?;

    token.authorized_ok(web::Json(()))
}

/**
GET `/api/v0/main-frontend/exams/:id/export-points`
*/
#[utoipa::path(
    get,
    path = "/{id}/export-points",
    operation_id = "exportExamPointsCsv",
    tag = "exams",
    params(
        ("id" = Uuid, Path, description = "Exam id")
    ),
    responses(
        (status = 200, description = "Exam points CSV export", body = String, content_type = "text/csv")
    )
)]
#[instrument(skip_all, fields(exam_id = ?exam_id))]
pub async fn export_points(
    exam_id: web::Path<Uuid>,
    pool: web::Data<PgPool>,
    user: AuthUser,
) -> ControllerResult<HttpResponse> {
    let mut conn = pool.acquire().await?;
    let token = authorize(&mut conn, Act::Teach, Some(user.id), Res::Exam(*exam_id)).await?;

    let exam = exams::get(&mut conn, *exam_id).await?;

    general_export(
        pool,
        &format!(
            "attachment; filename=\"Exam: {} - Point export {}.csv\"",
            exam.name,
            Utc::now().format("%Y-%m-%d")
        ),
        ExamPointExportOperation { exam_id: *exam_id },
        token,
    )
    .await
}

/**
GET `/api/v0/main-frontend/exams/:id/export-submissions`
*/
#[utoipa::path(
    get,
    path = "/{id}/export-submissions",
    operation_id = "exportExamSubmissionsCsv",
    tag = "exams",
    params(
        ("id" = Uuid, Path, description = "Exam id")
    ),
    responses(
        (status = 200, description = "Exam submissions CSV export", body = String, content_type = "text/csv")
    )
)]
#[instrument(skip_all, fields(exam_id = ?exam_id))]
pub async fn export_submissions(
    exam_id: web::Path<Uuid>,
    pool: web::Data<PgPool>,
    user: AuthUser,
    file_store: web::Data<dyn FileStore>,
    app_conf: web::Data<ApplicationConfiguration>,
) -> ControllerResult<HttpResponse> {
    let mut conn = pool.acquire().await?;
    let token = authorize(&mut conn, Act::Teach, Some(user.id), Res::Exam(*exam_id)).await?;

    let exam = exams::get(&mut conn, *exam_id).await?;

    general_export(
        pool,
        &format!(
            "attachment; filename=\"Exam: {} - Submissions {}.csv\"",
            exam.name,
            Utc::now().format("%Y-%m-%d")
        ),
        ExamSubmissionExportOperation {
            exam_id: *exam_id,
            file_store,
            app_conf,
        },
        token,
    )
    .await
}

/**
 * POST `/api/v0/cms/exams/:exam_id/duplicate` - duplicates existing exam.
 */
#[utoipa::path(
    post,
    path = "/{id}/duplicate",
    operation_id = "duplicateExam",
    tag = "exams",
    params(
        ("id" = Uuid, Path, description = "Exam id")
    ),
    request_body = NewExam,
    responses(
        (status = 200, description = "Exam duplicated", body = bool)
    )
)]
#[instrument(skip_all, fields(exam_id = ?exam_id))]
async fn duplicate_exam(
    pool: web::Data<PgPool>,
    exam_id: web::Path<Uuid>,
    new_exam: web::Json<NewExam>,
    user: AuthUser,
) -> ControllerResult<web::Json<bool>> {
    let mut conn = pool.acquire().await?;
    let organization_id = models::exams::get_organization_id(&mut conn, *exam_id).await?;
    let token = authorize(
        &mut conn,
        Act::CreateCoursesOrExams,
        Some(user.id),
        Res::Organization(organization_id),
    )
    .await?;
    // The copy includes the source exam's questions and model solutions.
    authorize(
        &mut conn,
        Act::Duplicate,
        Some(user.id),
        Res::Exam(*exam_id),
    )
    .await?;

    let mut tx = conn.begin().await?;
    let new_exam =
        models::library::copying::copy_exam(&mut tx, &exam_id, &new_exam, user.id).await?;

    models::roles::insert(
        &mut tx,
        user.id,
        models::roles::UserRole::Teacher,
        models::roles::RoleDomain::Exam(new_exam.id),
    )
    .await?;
    tx.commit().await?;

    token.authorized_ok(web::Json(true))
}

/**
POST `/api/v0/main-frontend/organizations/{organization_id}/edit-exam` - edits an exam.
*/
#[utoipa::path(
    post,
    path = "/{id}/edit-exam",
    operation_id = "editExam",
    tag = "exams",
    params(
        ("id" = Uuid, Path, description = "Exam id")
    ),
    request_body = NewExam,
    responses(
        (status = 200, description = "Exam edited")
    )
)]
#[instrument(skip_all, fields(exam_id = ?exam_id))]
async fn edit_exam(
    pool: web::Data<PgPool>,
    exam_id: web::Path<Uuid>,
    payload: web::Json<NewExam>,
    user: AuthUser,
) -> ControllerResult<web::Json<()>> {
    let mut conn = pool.acquire().await?;
    let mut tx = conn.begin().await?;

    let exam = payload.0;
    let token = authorize(&mut tx, Act::Edit, Some(user.id), Res::Exam(*exam_id)).await?;

    models::exams::edit(&mut tx, *exam_id, exam).await?;

    tx.commit().await?;

    token.authorized_ok(web::Json(()))
}

/**
GET `/api/v0/main-frontend/exam/:exercise_id/submissions-with-exercise_id` - Returns all the exercise submissions and user exercise states with exercise_id.
 */
#[utoipa::path(
    get,
    path = "/{exercise_id}/submissions-with-exercise-id",
    operation_id = "getExamSubmissionsWithExerciseId",
    tag = "exams",
    params(
        ("exercise_id" = Uuid, Path, description = "Exercise id"),
        ("page" = Option<u32>, Query, description = "Page number"),
        ("limit" = Option<u32>, Query, description = "Page size")
    ),
    responses(
        (status = 200, description = "Exercise submissions with exercise id", body = ExerciseSlideSubmissionAndUserExerciseStateList)
    )
)]
#[instrument(skip_all, fields(exercise_id = ?exercise_id))]
async fn get_exercise_slide_submissions_and_user_exercise_states_with_exercise_id(
    pool: web::Data<PgPool>,
    exercise_id: web::Path<Uuid>,
    pagination: web::Query<Pagination>,
    user: AuthUser,
) -> ControllerResult<web::Json<ExerciseSlideSubmissionAndUserExerciseStateList>> {
    let mut conn = pool.acquire().await?;

    let token = authorize(
        &mut conn,
        Act::Teach,
        Some(user.id),
        Res::Exercise(*exercise_id),
    )
    .await?;

    let submission_count =
        models::exercise_slide_submissions::exercise_slide_submission_count_with_exercise_id(
            &mut conn,
            *exercise_id,
        );
    let mut conn = pool.acquire().await?;
    let submissions = models::exercise_slide_submissions::get_latest_exercise_slide_submissions_and_user_exercise_state_list_with_exercise_id(
        &mut conn,
        *exercise_id,
        *pagination,
    );
    let (submission_count, submissions) = future::try_join(submission_count, submissions).await?;
    let total_pages = pagination.total_pages(submission_count);

    token.authorized_ok(web::Json(ExerciseSlideSubmissionAndUserExerciseStateList {
        data: submissions,
        total_pages,
    }))
}

/**
GET `/api/v0/main-frontend/exam/:exam_id/submissions-with-exam-id` - Returns all the exercise submissions and user exercise states with exam_id.
 */
#[utoipa::path(
    get,
    path = "/{exam_id}/submissions-with-exam-id",
    operation_id = "getExamSubmissionsWithExamId",
    tag = "exams",
    params(
        ("exam_id" = Uuid, Path, description = "Exam id"),
        ("page" = Option<u32>, Query, description = "Page number"),
        ("limit" = Option<u32>, Query, description = "Page size")
    ),
    responses(
        (status = 200, description = "Exercise submissions with exam id", body = Vec<Vec<ExerciseSlideSubmissionAndUserExerciseState>>)
    )
)]
#[instrument(skip_all, fields(exam_id = ?exam_id))]
async fn get_exercise_slide_submissions_and_user_exercise_states_with_exam_id(
    pool: web::Data<PgPool>,
    exam_id: web::Path<Uuid>,
    pagination: web::Query<Pagination>,
    user: AuthUser,
) -> ControllerResult<web::Json<Vec<Vec<ExerciseSlideSubmissionAndUserExerciseState>>>> {
    let mut conn = pool.acquire().await?;

    let token = authorize(&mut conn, Act::Teach, Some(user.id), Res::Exam(*exam_id)).await?;

    let mut submissions_and_user_exercise_states: Vec<
        Vec<ExerciseSlideSubmissionAndUserExerciseState>,
    > = Vec::new();

    let exercises = models::exercises::get_exercises_by_exam_id(&mut conn, *exam_id).await?;

    let mut conn = pool.acquire().await?;
    for exercise in exercises.iter() {
        let submissions = models::exercise_slide_submissions::get_latest_exercise_slide_submissions_and_user_exercise_state_list_with_exercise_id(
        &mut conn,
        exercise.id,
        *pagination,
    ).await?;
        submissions_and_user_exercise_states.push(submissions)
    }

    token.authorized_ok(web::Json(submissions_and_user_exercise_states))
}

/**
GET `/api/v0/main-frontend/exam/:exam_id/exam-exercises` - Returns all the exercises with exam_id.
 */
#[utoipa::path(
    get,
    path = "/{exam_id}/exam-exercises",
    operation_id = "getExamExercises",
    tag = "exams",
    params(
        ("exam_id" = Uuid, Path, description = "Exam id")
    ),
    responses(
        (status = 200, description = "Exam exercises", body = Vec<Exercise>)
    )
)]
#[instrument(skip_all, fields(exam_id = ?exam_id))]
async fn get_exercises_with_exam_id(
    pool: web::Data<PgPool>,
    exam_id: web::Path<Uuid>,
    user: AuthUser,
) -> ControllerResult<web::Json<Vec<Exercise>>> {
    let mut conn = pool.acquire().await?;
    let token = authorize(&mut conn, Act::Teach, Some(user.id), Res::Exam(*exam_id)).await?;

    let exercises = models::exercises::get_exercises_by_exam_id(&mut conn, *exam_id).await?;

    token.authorized_ok(web::Json(exercises))
}

/**
POST `/api/v0/main-frontend/exam/:exam_id/release-grades` - Publishes grading results of an exam by updating user_exercise_states according to teacher_grading_decisons and changes teacher_grading_decisions hidden field to false. Takes teacher grading decision ids as input.
 */
#[utoipa::path(
    post,
    path = "/{exam_id}/release-grades",
    operation_id = "releaseExamGrades",
    tag = "exams",
    params(
        ("exam_id" = Uuid, Path, description = "Exam id")
    ),
    request_body = Vec<Uuid>,
    responses(
        (status = 200, description = "Exam grades released")
    )
)]
#[instrument(skip_all, fields(exam_id = ?exam_id, payload = ?payload))]
async fn release_grades(
    pool: web::Data<PgPool>,
    exam_id: web::Path<Uuid>,
    user: AuthUser,
    payload: web::Json<Vec<Uuid>>,
) -> ControllerResult<web::Json<()>> {
    let mut conn = pool.acquire().await?;
    let token = authorize(&mut conn, Act::Teach, Some(user.id), Res::Exam(*exam_id)).await?;
    release_decisions(&mut conn, *exam_id, &payload).await?;
    token.authorized_ok(web::Json(()))
}

/// Publishes the exam's decisions, all or none.
async fn release_decisions(
    conn: &mut PgConnection,
    exam_id: Uuid,
    teacher_grading_decision_ids: &[Uuid],
) -> Result<(), ControllerError> {
    let teacher_grading_decisions =
        models::teacher_grading_decisions::get_by_ids(conn, teacher_grading_decision_ids).await?;

    let user_exercise_state_mapping = models::user_exercise_states::get_by_ids(
        conn,
        &teacher_grading_decisions
            .iter()
            .map(|x| x.user_exercise_state_id)
            .collect::<Vec<Uuid>>(),
    )
    .await?
    .into_iter()
    .map(|x| (x.id, x))
    .collect::<HashMap<Uuid, UserExerciseState>>();

    let mut tx = conn.begin().await?;
    // The states first, as in a reset, which deletes the decisions after them.
    let users_and_exercises: Vec<_> = user_exercise_state_mapping
        .values()
        .map(|state| (state.user_id, state.exercise_id))
        .collect();
    models::user_exercise_states::lock_by_users_and_exercises(&mut tx, &users_and_exercises)
        .await?;
    for teacher_grading_decision in teacher_grading_decisions.iter() {
        let user_exercise_state = user_exercise_state_mapping
            .get(&teacher_grading_decision.user_exercise_state_id)
            .ok_or_else(|| {
                ControllerError::new(
                    ControllerErrorType::InternalServerError,
                    "User exercise state not found for a teacher grading decision",
                    None,
                )
            })?;

        if user_exercise_state.exam_id != Some(exam_id) {
            return Err(ControllerError::new(
                ControllerErrorType::BadRequest,
                "Teacher grading decision does not belong to the specified exam.",
                None,
            ));
        }

        teacher_grading_decisions::update_teacher_grading_decision_hidden_field(
            &mut tx,
            teacher_grading_decision.id,
            false,
        )
        .await?;
        user_exercise_state_updater::update_user_exercise_state(&mut tx, user_exercise_state.id)
            .await?;
    }

    tx.commit().await?;
    Ok(())
}

/**
Add a route for each controller in this module.

The name starts with an underline in order to appear before other functions in the module documentation.

We add the routes by calling the route method instead of using the route annotations because this method preserves the function signatures for documentation.
*/
pub fn _add_routes(cfg: &mut ServiceConfig) {
    cfg.route("/{id}", web::get().to(get_exam))
        .route("/{id}/set", web::post().to(set_course))
        .route("/{id}/unset", web::post().to(unset_course))
        .route("/{id}/export-points", web::get().to(export_points))
        .route(
            "/{id}/export-submissions",
            web::get().to(export_submissions),
        )
        .route("/{id}/edit-exam", web::post().to(edit_exam))
        .route("/{id}/duplicate", web::post().to(duplicate_exam))
        .route(
            "/{exercise_id}/submissions-with-exercise-id",
            web::get().to(get_exercise_slide_submissions_and_user_exercise_states_with_exercise_id),
        )
        .route(
            "/{exam_id}/submissions-with-exam-id",
            web::get().to(get_exercise_slide_submissions_and_user_exercise_states_with_exam_id),
        )
        .route("/{exam_id}/release-grades", web::post().to(release_grades))
        .route(
            "/{exam_id}/exam-exercises",
            web::get().to(get_exercises_with_exam_id),
        );
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use models::lti::exam_scores::test_exam::TestExam;

    use super::*;
    use crate::test_helper::*;

    /// Returns once `count` sessions wait for a lock.
    async fn wait_for_blocked(conn: &mut PgConnection, count: i64) {
        for _ in 0..500 {
            let blocked = models::database_sessions::count_waiting_for_a_lock(conn)
                .await
                .unwrap();
            if blocked >= count {
                return;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("fewer than {count} sessions wait for a lock");
    }

    #[tokio::test]
    async fn a_grade_release_and_a_reset_of_the_same_learner_both_finish() {
        let url = models::test_helper::recreate_isolated_database("exam_grade_release").await;
        let pool = PgPool::connect(&url).await.unwrap();
        let mut tx = pool.begin().await.unwrap();
        insert_data!(tx: tx; :user, :org, :course, instance: _instance, course_module: _module, :chapter, :page);
        let exam = TestExam::insert(&mut tx, org, course, page, chapter).await;
        let first = exam.decide(&mut tx, user, 0, 1.0, true).await;
        let second = exam.decide(&mut tx, user, 1, 2.0, true).await;
        // Only the second release changes the points, so only it writes the state.
        user_exercise_state_updater::update_user_exercise_state(
            &mut tx,
            first.user_exercise_state_id,
        )
        .await
        .unwrap();
        tx.commit().await.unwrap();

        // Stops the release after its first decision.
        let mut watcher = pool.acquire().await.unwrap();
        let mut blocker = pool.begin().await.unwrap();
        teacher_grading_decisions::update_teacher_grading_decision_hidden_field(
            &mut blocker,
            second.id,
            true,
        )
        .await
        .unwrap();
        let mut conn = pool.acquire().await.unwrap();
        let release = tokio::spawn(async move {
            release_decisions(&mut conn, exam.id, &[first.id, second.id])
                .await
                .map_err(|err| err.to_string())
        });
        wait_for_blocked(&mut watcher, 1).await;
        let mut conn = pool.acquire().await.unwrap();
        let reset = tokio::spawn(async move {
            exams::reset_progress_by_exam_id_and_user_id(&mut conn, exam.id, user).await
        });
        wait_for_blocked(&mut watcher, 2).await;
        blocker.rollback().await.unwrap();

        release.await.unwrap().unwrap();
        reset.await.unwrap().unwrap();
        for exercise in exam.exercises {
            let states = models::user_exercise_states::get_by_user_ids_and_exercise_id(
                &mut watcher,
                &[user],
                exercise,
            )
            .await
            .unwrap();
            assert!(states.is_empty());
        }
    }
}
