use crate::domain::authorization::{AuthorizationToken, authorize_access_to_course_exercise};
use crate::domain::exercise_services::submission_sharing;
use crate::{domain::models_requests, prelude::*};
use headless_lms_models::ModelErrorType;
use headless_lms_models::exercise_slide_submission_shares::{
    OwnSubmissionShare, SharedSubmissionInfo,
};
use utoipa::OpenApi;

#[derive(OpenApi)]
#[openapi(paths(
    get_shared_submission_info,
    list_own_shares,
    revoke_share,
    revoke_shares_of_submission
))]
pub(crate) struct MainFrontendSharedSubmissionsApiDoc;

/**
GET `/api/v0/main-frontend/shared-submissions/{token}` - Returns the data needed to
render a shared submission or ungraded snapshot.

The `token` is the unguessable share id a share or paste endpoint minted. The student who shared
it and the course's staff may always open it. Anyone else needs the course material and the
exercise's chapter open to them, and, when the student had passed the exercise at the time the link
was created, to have passed it themselves.
*/
#[utoipa::path(
    get,
    path = "/{token}",
    operation_id = "getSharedSubmissionInfo",
    tag = "shared_submissions",
    params(
        ("token" = Uuid, Path, description = "Submission share token")
    ),
    responses(
        (status = 200, description = "Data needed to render the shared submission or snapshot", body = SharedSubmissionInfo),
        (status = 403, description = "The viewer may not see the course material or the exercise's chapter, or the shared answer passed the exercise and the viewer has not passed it themselves", body = crate::domain::error::ApiErrorResponse),
        (status = 404, description = "No live share has this token", body = crate::domain::error::ApiErrorResponse)
    )
)]
#[instrument(skip_all, fields(token = ?token))]
async fn get_shared_submission_info(
    token: web::Path<Uuid>,
    pool: web::Data<PgPool>,
    user: AuthUser,
    file_store: web::Data<dyn FileStore>,
    app_conf: web::Data<ApplicationConfiguration>,
) -> ControllerResult<web::Json<SharedSubmissionInfo>> {
    let mut conn = pool.acquire().await?;
    let share = models::exercise_slide_submission_shares::get_by_id(&mut conn, *token).await?;
    let auth_token = authorize_share_view(&mut conn, user.id, &share).await?;
    let mut res = match (
        share.exercise_slide_submission_id,
        share.exercise_answer_snapshot_id,
    ) {
        (Some(submission_id), _) => {
            let submission =
                models::exercise_slide_submissions::get_by_id(&mut conn, submission_id).await?;
            let mut info = models::exercise_slide_submissions::get_exercise_slide_submission_info(
                &mut conn,
                submission_id,
                submission.user_id,
                models_requests::fetch_service_info,
                true,
                file_store.as_ref(),
                app_conf.as_ref(),
            )
            .await?;
            // A forwardable share link must never leak the model solution or the submitter's
            // user id; see `strip_for_shared_view`.
            info.strip_for_shared_view();
            SharedSubmissionInfo {
                exercise_page_url: exercise_page_url(&mut conn, &info.exercise, &app_conf.base_url)
                    .await?,
                exercise: info.exercise,
                tasks: info.tasks,
                created_at: info.exercise_slide_submission.created_at,
                is_graded: true,
            }
        }
        (None, Some(snapshot_id)) => {
            let snapshot =
                models::exercise_answer_snapshots::get_by_id(&mut conn, snapshot_id).await?;
            let tasks = models::exercise_answer_snapshots::get_shared_view_tasks(
                &mut conn,
                &snapshot,
                models_requests::fetch_service_info,
                file_store.as_ref(),
                app_conf.as_ref(),
            )
            .await?;
            let exercise = models::exercises::get_by_id(&mut conn, snapshot.exercise_id).await?;
            SharedSubmissionInfo {
                exercise_page_url: exercise_page_url(&mut conn, &exercise, &app_conf.base_url)
                    .await?,
                exercise,
                tasks,
                created_at: snapshot.created_at,
                is_graded: false,
            }
        }
        (None, None) => {
            return Err(controller_err!(
                InternalServerError,
                "The share links to nothing".to_string()
            ));
        }
    };

    add_share_to_download_urls(&mut res.tasks, *token);
    auth_token.authorized_ok(web::Json(res))
}

/// Lets a share-link viewer, who is neither the student nor staff, download the shared files.
fn add_share_to_download_urls(
    tasks: &mut [models::exercise_tasks::CourseMaterialExerciseTask],
    share: Uuid,
) {
    let files = tasks
        .iter_mut()
        .filter_map(|task| task.previous_submission.as_mut())
        .filter_map(|submission| submission.data_files.as_mut())
        .flatten();
    for file in files {
        file.download_url = format!("{}?share={share}", file.download_url);
    }
}

/// Lets the viewer open the share: its creator and the course's staff always, anyone else only with
/// the exercise open to them in the course material, and for an answer that had passed, only after
/// passing the exercise themselves.
pub(crate) async fn authorize_share_view(
    conn: &mut PgConnection,
    viewer_id: Uuid,
    share: &models::exercise_slide_submission_shares::ExerciseSlideSubmissionShare,
) -> Result<AuthorizationToken, ControllerError> {
    if share.created_by == viewer_id {
        return Ok(skip_authorize());
    }
    let exercise_id = match (
        share.exercise_slide_submission_id,
        share.exercise_answer_snapshot_id,
    ) {
        (Some(submission_id), _) => {
            models::exercise_slide_submissions::get_by_id(conn, submission_id)
                .await?
                .exercise_id
        }
        (None, Some(snapshot_id)) => {
            models::exercise_answer_snapshots::get_by_id(conn, snapshot_id)
                .await?
                .exercise_id
        }
        (None, None) => {
            return Err(controller_err!(
                InternalServerError,
                "The share links to nothing".to_string()
            ));
        }
    };
    if let Ok(token) = authorize(
        conn,
        Act::Teach,
        Some(viewer_id),
        Res::Exercise(exercise_id),
    )
    .await
    {
        return Ok(token);
    }
    let exercise = models::exercises::get_by_id(conn, exercise_id).await?;
    let Some(course_id) = exercise.course_id else {
        return Err(controller_err!(
            Forbidden,
            "Only course staff can see answers to exam exercises.".to_string()
        ));
    };
    let token =
        authorize_access_to_course_exercise(conn, Some(viewer_id), course_id, exercise.chapter_id)
            .await?;
    if share.shared_answer_passed
        && !submission_sharing::has_passed(conn, viewer_id, exercise.id).await?
    {
        return Err(controller_err!(
            Forbidden,
            "This answer passed the exercise, so only course staff and students who have passed the exercise themselves can see it.".to_string()
        ));
    }
    Ok(token)
}

/// The course material page the exercise is on, or `None` for an exam exercise or a deleted course.
async fn exercise_page_url(
    conn: &mut PgConnection,
    exercise: &models::exercises::Exercise,
    base_url: &str,
) -> ModelResult<Option<String>> {
    let Some(course_id) = exercise.course_id else {
        return Ok(None);
    };
    let course = match models::courses::get_course(conn, course_id).await {
        Ok(course) => course,
        Err(error)
            if matches!(
                error.error_type(),
                ModelErrorType::RecordNotFound | ModelErrorType::NotFound
            ) =>
        {
            return Ok(None);
        }
        Err(error) => return Err(error),
    };
    let organization =
        models::organizations::get_organization(conn, course.organization_id).await?;
    let page = models::pages::get_page(conn, exercise.page_id).await?;
    Ok(headless_lms_utils::course_url::course_page_url(
        base_url,
        &organization.slug,
        &course.slug,
        &page.url_path,
    ))
}

/**
GET `/api/v0/main-frontend/shared-submissions` - Lists the shares the current user has minted,
newest first, so they can be reviewed and withdrawn.
*/
#[utoipa::path(
    get,
    path = "",
    operation_id = "listOwnSubmissionShares",
    tag = "shared_submissions",
    responses(
        (status = 200, description = "The caller's live shares, newest first", body = Vec<OwnSubmissionShare>)
    )
)]
#[instrument(skip_all)]
async fn list_own_shares(
    pool: web::Data<PgPool>,
    user: AuthUser,
) -> ControllerResult<web::Json<Vec<OwnSubmissionShare>>> {
    let mut conn = pool.acquire().await?;
    // Scoped to the caller's own shares, so no further authorization is needed.
    let auth_token = skip_authorize();
    let shares =
        models::exercise_slide_submission_shares::list_by_creator(&mut conn, user.id).await?;
    auth_token.authorized_ok(web::Json(shares))
}

/**
DELETE `/api/v0/main-frontend/shared-submissions/{token}` - Withdraws one share, after which the
link stops resolving.

Only the share's creator may revoke it: holding the token is authority to view, not to withdraw.
Revoking an unknown or already-revoked share is a no-op, reported as `false`.
*/
#[utoipa::path(
    delete,
    path = "/{token}",
    operation_id = "revokeSubmissionShare",
    tag = "shared_submissions",
    params(
        ("token" = Uuid, Path, description = "Submission share token")
    ),
    responses(
        (status = 200, description = "Whether a live share was withdrawn", body = bool)
    )
)]
#[instrument(skip_all, fields(token = ?token))]
async fn revoke_share(
    token: web::Path<Uuid>,
    pool: web::Data<PgPool>,
    user: AuthUser,
) -> ControllerResult<web::Json<bool>> {
    let mut conn = pool.acquire().await?;
    // The `created_by` filter in the query is the authorization check.
    let auth_token = skip_authorize();
    let revoked =
        models::exercise_slide_submission_shares::revoke(&mut conn, *token, user.id).await?;
    auth_token.authorized_ok(web::Json(revoked))
}

/**
DELETE `/api/v0/main-frontend/shared-submissions/of-submission/{submission_id}` - Withdraws every
share the current user has minted for one submission or snapshot.
*/
#[utoipa::path(
    delete,
    path = "/of-submission/{submission_id}",
    operation_id = "revokeSubmissionSharesOfSubmission",
    tag = "shared_submissions",
    params(
        ("submission_id" = Uuid, Path, description = "Exercise slide submission or snapshot id")
    ),
    responses(
        (status = 200, description = "How many shares were withdrawn", body = i64)
    )
)]
#[instrument(skip_all, fields(submission_id = ?submission_id))]
async fn revoke_shares_of_submission(
    submission_id: web::Path<Uuid>,
    pool: web::Data<PgPool>,
    user: AuthUser,
) -> ControllerResult<web::Json<i64>> {
    let mut conn = pool.acquire().await?;
    // The `created_by` filter in the query is the authorization check.
    let auth_token = skip_authorize();
    let revoked = models::exercise_slide_submission_shares::revoke_all_for_submission_or_snapshot(
        &mut conn,
        *submission_id,
        user.id,
    )
    .await?;
    auth_token.authorized_ok(web::Json(revoked as i64))
}

pub fn _add_routes(cfg: &mut ServiceConfig) {
    cfg.route("", web::get().to(list_own_shares))
        .route(
            "/of-submission/{submission_id}",
            web::delete().to(revoke_shares_of_submission),
        )
        .route("/{token}", web::get().to(get_shared_submission_info))
        .route("/{token}", web::delete().to(revoke_share));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_helper::*;

    #[actix_web::test]
    async fn the_page_url_names_the_exercises_material_page() {
        insert_data!(:tx, :user, org: org, course: course, instance: _instance, :course_module, :chapter, page: page, exercise: exercise);
        let exercise = models::exercises::get_by_id(tx.as_mut(), exercise)
            .await
            .unwrap();
        let organization = models::organizations::get_organization(tx.as_mut(), org)
            .await
            .unwrap();
        let course = models::courses::get_course(tx.as_mut(), course)
            .await
            .unwrap();
        let page = models::pages::get_page(tx.as_mut(), page).await.unwrap();
        let url = exercise_page_url(tx.as_mut(), &exercise, "http://project-331.local")
            .await
            .unwrap();
        assert_eq!(
            url,
            Some(format!(
                "http://project-331.local/org/{}/courses/{}{}",
                organization.slug, course.slug, page.url_path
            ))
        );
    }

    #[actix_web::test]
    async fn a_deleted_course_has_no_page_url() {
        insert_data!(:tx, :user, :org, course: course, instance: _instance, :course_module, :chapter, :page, exercise: exercise);
        let exercise = models::exercises::get_by_id(tx.as_mut(), exercise)
            .await
            .unwrap();
        models::courses::delete_course(tx.as_mut(), course)
            .await
            .unwrap();
        let url = exercise_page_url(tx.as_mut(), &exercise, "http://project-331.local")
            .await
            .unwrap();
        assert_eq!(url, None);
    }
}
