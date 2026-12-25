/*!
Handlers for HTTP requests to `/api/v0/main-frontend/lti/exam-publications`.

Exams published to platforms.
*/

use headless_lms_lti::LtiTarget;
use headless_lms_lti::audit::LaunchLog;
use models::lti::LtiRole;
use models::lti::lti_exam_publications::{self, ExamPublicationPlatform, LtiExamPublication};
use models::lti::lti_score_changes::{self, ScoreChangeKind};
use models::lti::scored_content::ScoredContent;
use utoipa::{OpenApi, ToSchema};

use crate::prelude::*;

#[derive(OpenApi)]
#[openapi(paths(
    get_exam_lti_publications,
    publish_exam_to_lti_platform,
    unpublish_exam_from_lti_platform
))]
pub(crate) struct MainFrontendLtiExamPublicationsApiDoc;

/// Lets the platform open the exam, or changes the settings. Checks no permissions.
pub async fn publish(
    conn: &mut PgConnection,
    user_id: Uuid,
    exam_id: Uuid,
    registration_id: Uuid,
    grade_sync: bool,
) -> Result<LtiExamPublication, ControllerError> {
    let mut tx = conn.begin().await?;
    let before = lti_exam_publications::get_for_update(&mut tx, exam_id, registration_id).await?;
    let publication =
        lti_exam_publications::upsert(&mut tx, exam_id, registration_id, grade_sync).await?;
    if starts_sending_scores(before.as_ref(), &publication) {
        lti_score_changes::content_changed(
            &mut tx,
            ScoredContent::Exam(exam_id),
            Some(registration_id),
            ScoreChangeKind::Changed,
        )
        .await?;
    }
    let detail = if grade_sync {
        "exam published, scores are sent"
    } else {
        "exam published, scores are not sent"
    };
    record_change(
        &mut tx,
        user_id,
        LtiTarget::Exam(exam_id),
        registration_id,
        detail,
    )
    .await?;
    tx.commit().await?;
    Ok(publication)
}

/// Stops new launches of the exam from the platform. Checks no permissions.
async fn unpublish(
    conn: &mut PgConnection,
    user_id: Uuid,
    exam_id: Uuid,
    registration_id: Uuid,
) -> Result<(), ControllerError> {
    let mut tx = conn.begin().await?;
    let publication =
        lti_exam_publications::get_for_update(&mut tx, exam_id, registration_id).await?;
    if let Some(publication) = publication {
        lti_exam_publications::delete(&mut tx, publication.id).await?;
        record_change(
            &mut tx,
            user_id,
            LtiTarget::Exam(exam_id),
            registration_id,
            "exam unpublished",
        )
        .await?;
    }
    tx.commit().await?;
    Ok(())
}

fn starts_sending_scores(before: Option<&LtiExamPublication>, after: &LtiExamPublication) -> bool {
    after.grade_sync && !before.is_some_and(|before| before.grade_sync)
}

/// Logs who changed what a platform may open or gets, in a sentence for admins. The row has no message
/// type, which tells it from a launch.
pub(super) async fn record_change(
    conn: &mut PgConnection,
    user_id: Uuid,
    target: LtiTarget,
    registration_id: Uuid,
    detail: impl Into<String>,
) -> Result<(), ControllerError> {
    let change = LaunchLog {
        registration_id: Some(registration_id),
        target: Some(target),
        user_id: Some(user_id),
        detail: Some(detail.into()),
        ..LaunchLog::new(LtiRole::Tool)
    };
    change.record_accepted(conn).await?;
    Ok(())
}

/// What an exam's teacher sees about the platforms it is or can be published to.
#[derive(Debug, Serialize, ToSchema)]
pub struct ExamLtiPublications {
    /// The value of the `target` custom parameter that opens the exam.
    pub target: String,
    pub platforms: Vec<ExamPublicationPlatform>,
}

/**
GET `/api/v0/main-frontend/lti/exam-publications/{exam_id}` - The platforms the exam is or can be
published to.
*/
#[utoipa::path(
    get,
    path = "/{exam_id}",
    operation_id = "getExamLtiPublications",
    tag = "lti",
    params(("exam_id" = Uuid, Path, description = "Exam id")),
    responses((status = 200, description = "Platforms and publications", body = ExamLtiPublications))
)]
#[instrument(skip(pool, user))]
async fn get_exam_lti_publications(
    exam_id: web::Path<Uuid>,
    pool: web::Data<PgPool>,
    user: AuthUser,
) -> ControllerResult<web::Json<ExamLtiPublications>> {
    let mut conn = pool.acquire().await?;
    let token = authorize(&mut conn, Act::Teach, Some(user.id), Res::Exam(*exam_id)).await?;
    let platforms = lti_exam_publications::get_platforms_for_exam(&mut conn, *exam_id).await?;
    token.authorized_ok(web::Json(ExamLtiPublications {
        target: LtiTarget::Exam(*exam_id).to_string(),
        platforms,
    }))
}

/// How to publish an exam to a platform.
#[derive(Debug, Deserialize, ToSchema)]
pub struct PublishExamToLtiPlatformPayload {
    /// Whether scores are sent to the platform once the results may be seen.
    pub grade_sync: bool,
}

/**
PUT `/api/v0/main-frontend/lti/exam-publications/{exam_id}/platforms/{registration_id}` - Lets the
platform open the exam, or changes the settings if it already can.

Only for an active platform, unless the exam is already published to it.
*/
#[utoipa::path(
    put,
    path = "/{exam_id}/platforms/{registration_id}",
    operation_id = "publishExamToLtiPlatform",
    tag = "lti",
    params(
        ("exam_id" = Uuid, Path, description = "Exam id"),
        ("registration_id" = Uuid, Path, description = "Platform registration id")
    ),
    request_body = PublishExamToLtiPlatformPayload,
    responses((status = 200, description = "Exam published"))
)]
#[instrument(skip(pool, user))]
async fn publish_exam_to_lti_platform(
    path: web::Path<(Uuid, Uuid)>,
    payload: web::Json<PublishExamToLtiPlatformPayload>,
    pool: web::Data<PgPool>,
    user: AuthUser,
) -> ControllerResult<web::Json<()>> {
    let (exam_id, registration_id) = path.into_inner();
    let mut conn = pool.acquire().await?;
    let token = authorize(&mut conn, Act::Edit, Some(user.id), Res::Exam(exam_id)).await?;
    let is_available = lti_exam_publications::get_platforms_for_exam(&mut conn, exam_id)
        .await?
        .iter()
        .any(|platform| platform.registration_id == registration_id);
    if !is_available {
        return Err(controller_err!(
            Forbidden,
            "The platform is not active".to_string()
        ));
    }
    publish(
        &mut conn,
        user.id,
        exam_id,
        registration_id,
        payload.grade_sync,
    )
    .await?;
    token.authorized_ok(web::Json(()))
}

/**
DELETE `/api/v0/main-frontend/lti/exam-publications/{exam_id}/platforms/{registration_id}` - Stops
new launches from the platform. Students who already opened the exam from it stay eligible.
*/
#[utoipa::path(
    delete,
    path = "/{exam_id}/platforms/{registration_id}",
    operation_id = "unpublishExamFromLtiPlatform",
    tag = "lti",
    params(
        ("exam_id" = Uuid, Path, description = "Exam id"),
        ("registration_id" = Uuid, Path, description = "Platform registration id")
    ),
    responses((status = 200, description = "Exam unpublished"))
)]
#[instrument(skip(pool, user))]
async fn unpublish_exam_from_lti_platform(
    path: web::Path<(Uuid, Uuid)>,
    pool: web::Data<PgPool>,
    user: AuthUser,
) -> ControllerResult<web::Json<()>> {
    let (exam_id, registration_id) = path.into_inner();
    let mut conn = pool.acquire().await?;
    let token = authorize(&mut conn, Act::Edit, Some(user.id), Res::Exam(exam_id)).await?;
    unpublish(&mut conn, user.id, exam_id, registration_id).await?;
    token.authorized_ok(web::Json(()))
}

/**
Add a route for each controller in this module.

The name starts with an underline in order to appear before other functions in the module documentation.

We add the routes by calling the route method instead of using the route annotations because this method preserves the function signatures for documentation.
*/
pub fn _add_routes(cfg: &mut ServiceConfig) {
    cfg.route("/{exam_id}", web::get().to(get_exam_lti_publications))
        .route(
            "/{exam_id}/platforms/{registration_id}",
            web::put().to(publish_exam_to_lti_platform),
        )
        .route(
            "/{exam_id}/platforms/{registration_id}",
            web::delete().to(unpublish_exam_from_lti_platform),
        );
}

#[cfg(test)]
#[path = "exam_publications_tests.rs"]
mod tests;
