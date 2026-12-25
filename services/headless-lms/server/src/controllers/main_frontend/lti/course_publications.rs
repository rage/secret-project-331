/*!
Handlers for HTTP requests to `/api/v0/main-frontend/lti/course-publications`.

Courses published to platforms. A publication covers every language version of the course.
*/

use headless_lms_base::config::ApplicationConfiguration;
use headless_lms_lti::{CourseContent, LtiTarget};
use models::lti::lti_course_publications::{
    self, CoursePublicationPlatform, LtiCoursePublication, LtiReportMode,
};
use models::lti::lti_score_changes::{self, ScoreChangeKind};
use models::lti::scored_content::ScoredContent;
use utoipa::{OpenApi, ToSchema};

use super::exam_publications::record_change;
use crate::domain::authorization::{
    AuthorizationToken, authorize_with_fetched_list_of_roles, fetch_user_roles,
};
use crate::domain::error::missing_controller_error;
use crate::prelude::*;

#[derive(OpenApi)]
#[openapi(paths(
    get_course_lti_publications,
    publish_course_to_lti_platform,
    set_course_lti_report_mode,
    unpublish_course_from_lti_platform
))]
pub(crate) struct MainFrontendLtiCoursePublicationsApiDoc;

/// Lets the platform open every language version of the course, or changes the settings. Checks no
/// permissions.
pub async fn publish(
    conn: &mut PgConnection,
    user_id: Uuid,
    language_group: Uuid,
    registration_id: Uuid,
    grade_sync: bool,
) -> Result<LtiCoursePublication, ControllerError> {
    let mut tx = conn.begin().await?;
    let before =
        lti_course_publications::get_for_update(&mut tx, language_group, registration_id).await?;
    let publication =
        lti_course_publications::publish(&mut tx, language_group, registration_id, grade_sync)
            .await?;
    if starts_sending_scores(before.as_ref(), &publication) {
        lti_score_changes::content_changed(
            &mut tx,
            ScoredContent::Course { language_group },
            Some(registration_id),
            ScoreChangeKind::Changed,
        )
        .await?;
    }
    let detail = if grade_sync {
        "course published, scores are sent"
    } else {
        "course published, scores are not sent"
    };
    record_change(
        &mut tx,
        user_id,
        CourseContent::Course { language_group }.into(),
        registration_id,
        detail,
    )
    .await?;
    tx.commit().await?;
    Ok(publication)
}

/// Stops new launches of the course from the platform. Checks no permissions.
async fn unpublish(
    conn: &mut PgConnection,
    user_id: Uuid,
    language_group: Uuid,
    registration_id: Uuid,
) -> Result<(), ControllerError> {
    let mut tx = conn.begin().await?;
    let publication =
        lti_course_publications::get_for_update(&mut tx, language_group, registration_id).await?;
    if let Some(publication) = publication {
        lti_course_publications::delete(&mut tx, publication.id).await?;
        record_change(
            &mut tx,
            user_id,
            CourseContent::Course { language_group }.into(),
            registration_id,
            "course unpublished",
        )
        .await?;
    }
    tx.commit().await?;
    Ok(())
}

/// Changes what a link to the whole course reports, and queues everyone who has opened one, all in one
/// transaction. Checks no permissions.
async fn set_report_mode(
    conn: &mut PgConnection,
    user_id: Uuid,
    language_group: Uuid,
    registration_id: Uuid,
    report_mode: LtiReportMode,
) -> Result<(), ControllerError> {
    let mut tx = conn.begin().await?;
    let before = locked_publication(&mut tx, language_group, registration_id).await?;
    if before.report_mode == report_mode {
        tx.rollback().await?;
        return Ok(());
    }
    lti_course_publications::update_report_mode(&mut tx, before.id, report_mode).await?;
    let detail = match report_mode {
        LtiReportMode::Points => "course reports points",
        LtiReportMode::Completion => "course reports completion",
        LtiReportMode::Grade => "course reports the grade",
    };
    // With scores off too, so that turning them on may remove what the platform has of the other mode.
    lti_score_changes::report_mode_changed(&mut tx, language_group, registration_id).await?;
    record_change(
        &mut tx,
        user_id,
        CourseContent::Course { language_group }.into(),
        registration_id,
        detail,
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

/// Locked until the transaction ends. 404 if the course is not published to the platform.
async fn locked_publication(
    conn: &mut PgConnection,
    language_group: Uuid,
    registration_id: Uuid,
) -> Result<LtiCoursePublication, ControllerError> {
    lti_course_publications::get_for_update(conn, language_group, registration_id)
        .await?
        .ok_or_else(missing_controller_error(
            ControllerErrorType::NotFound,
            "The course is not published to the platform",
        ))
}

fn starts_sending_scores(
    before: Option<&LtiCoursePublication>,
    after: &LtiCoursePublication,
) -> bool {
    after.grade_sync && !before.is_some_and(|before| before.grade_sync)
}

/// What a course's teacher sees about the platforms it is or can be published to.
#[derive(Debug, Serialize, ToSchema)]
pub struct CourseLtiPublications {
    /// The value of the `target` custom parameter that opens the course.
    pub target: String,
    pub platforms: Vec<CoursePublicationPlatform>,
    /// The most scores that are sent to one platform in a minute.
    pub scores_per_minute: u32,
}

/**
GET `/api/v0/main-frontend/lti/course-publications/{course_id}` - The platforms the course is or can
be published to.
*/
#[utoipa::path(
    get,
    path = "/{course_id}",
    operation_id = "getCourseLtiPublications",
    tag = "lti",
    params(("course_id" = Uuid, Path, description = "Course id")),
    responses((status = 200, description = "Platforms and publications", body = CourseLtiPublications))
)]
#[instrument(skip(pool, app_conf, user))]
async fn get_course_lti_publications(
    course_id: web::Path<Uuid>,
    pool: web::Data<PgPool>,
    app_conf: web::Data<ApplicationConfiguration>,
    user: AuthUser,
) -> ControllerResult<web::Json<CourseLtiPublications>> {
    let mut conn = pool.acquire().await?;
    let token = authorize(
        &mut conn,
        Act::Teach,
        Some(user.id),
        Res::Course(*course_id),
    )
    .await?;
    let language_group =
        models::courses::get_course_language_group_id(&mut conn, *course_id).await?;
    let platforms =
        lti_course_publications::get_platforms_for_course(&mut conn, language_group).await?;
    token.authorized_ok(web::Json(CourseLtiPublications {
        target: LtiTarget::Content(CourseContent::Course { language_group }).to_string(),
        platforms,
        scores_per_minute: app_conf.lti_configuration.syncer_requests_per_minute.get(),
    }))
}

/// How to publish a course to a platform.
#[derive(Debug, Deserialize, ToSchema)]
pub struct PublishCourseToLtiPlatformPayload {
    /// Whether scores are sent to the platform.
    pub grade_sync: bool,
}

/**
PUT `/api/v0/main-frontend/lti/course-publications/{course_id}/platforms/{registration_id}` - Lets
the platform open the course and everything in it, or changes the settings if it already can.

Only for an active platform, unless the course is already published to it.
Requires the right to edit every language version of the course.
*/
#[utoipa::path(
    put,
    path = "/{course_id}/platforms/{registration_id}",
    operation_id = "publishCourseToLtiPlatform",
    tag = "lti",
    params(
        ("course_id" = Uuid, Path, description = "Course id"),
        ("registration_id" = Uuid, Path, description = "Platform registration id")
    ),
    request_body = PublishCourseToLtiPlatformPayload,
    responses((status = 200, description = "Course published"))
)]
#[instrument(skip(pool, user))]
async fn publish_course_to_lti_platform(
    path: web::Path<(Uuid, Uuid)>,
    payload: web::Json<PublishCourseToLtiPlatformPayload>,
    pool: web::Data<PgPool>,
    user: AuthUser,
) -> ControllerResult<web::Json<()>> {
    let (course_id, registration_id) = path.into_inner();
    let mut conn = pool.acquire().await?;
    let (token, language_group) =
        authorize_editing_every_version(&mut conn, user.id, course_id).await?;
    let is_available = lti_course_publications::get_platforms_for_course(&mut conn, language_group)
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
        language_group,
        registration_id,
        payload.grade_sync,
    )
    .await?;
    token.authorized_ok(web::Json(()))
}

/// What links to the whole course should report.
#[derive(Debug, Deserialize, ToSchema)]
pub struct SetCourseLtiReportModePayload {
    pub report_mode: LtiReportMode,
}

/**
PUT `/api/v0/main-frontend/lti/course-publications/{course_id}/platforms/{registration_id}/report-mode` -
Changes what a link to the whole course reports to the platform. If scores are sent there, those of
everyone who has opened such a link are sent again.

Requires the right to edit every language version of the course.
*/
#[utoipa::path(
    put,
    path = "/{course_id}/platforms/{registration_id}/report-mode",
    operation_id = "setCourseLtiReportMode",
    tag = "lti",
    params(
        ("course_id" = Uuid, Path, description = "Course id"),
        ("registration_id" = Uuid, Path, description = "Platform registration id")
    ),
    request_body = SetCourseLtiReportModePayload,
    responses((status = 200, description = "Report mode changed"))
)]
#[instrument(skip(pool, user))]
async fn set_course_lti_report_mode(
    path: web::Path<(Uuid, Uuid)>,
    payload: web::Json<SetCourseLtiReportModePayload>,
    pool: web::Data<PgPool>,
    user: AuthUser,
) -> ControllerResult<web::Json<()>> {
    let (course_id, registration_id) = path.into_inner();
    let mut conn = pool.acquire().await?;
    let (token, language_group) =
        authorize_editing_every_version(&mut conn, user.id, course_id).await?;
    set_report_mode(
        &mut conn,
        user.id,
        language_group,
        registration_id,
        payload.report_mode,
    )
    .await?;
    token.authorized_ok(web::Json(()))
}

/**
DELETE `/api/v0/main-frontend/lti/course-publications/{course_id}/platforms/{registration_id}` -
Stops new launches from the platform. Learners who already opened the course from it keep their
access. Requires the right to edit every language version of the course.
*/
#[utoipa::path(
    delete,
    path = "/{course_id}/platforms/{registration_id}",
    operation_id = "unpublishCourseFromLtiPlatform",
    tag = "lti",
    params(
        ("course_id" = Uuid, Path, description = "Course id"),
        ("registration_id" = Uuid, Path, description = "Platform registration id")
    ),
    responses((status = 200, description = "Course unpublished"))
)]
#[instrument(skip(pool, user))]
async fn unpublish_course_from_lti_platform(
    path: web::Path<(Uuid, Uuid)>,
    pool: web::Data<PgPool>,
    user: AuthUser,
) -> ControllerResult<web::Json<()>> {
    let (course_id, registration_id) = path.into_inner();
    let mut conn = pool.acquire().await?;
    let (token, language_group) =
        authorize_editing_every_version(&mut conn, user.id, course_id).await?;
    unpublish(&mut conn, user.id, language_group, registration_id).await?;
    token.authorized_ok(web::Json(()))
}

/// A publication opens every language version, also one that needs a join code, so the right to edit
/// one of them is not enough. Also returns the course language group.
pub(super) async fn authorize_editing_every_version(
    conn: &mut PgConnection,
    user_id: Uuid,
    course_id: Uuid,
) -> Result<(AuthorizationToken, Uuid), ControllerError> {
    let roles = fetch_user_roles(conn, Some(user_id)).await?;
    let token =
        authorize_with_fetched_list_of_roles(conn, Act::Edit, Res::Course(course_id), &roles)
            .await?;
    let course = models::courses::get_course(conn, course_id).await?;
    for version in models::courses::get_all_language_versions_of_course(conn, &course).await? {
        authorize_with_fetched_list_of_roles(conn, Act::Edit, Res::Course(version.id), &roles)
            .await?;
    }
    Ok((token, course.course_language_group_id))
}

/**
Add a route for each controller in this module.

The name starts with an underline in order to appear before other functions in the module documentation.

We add the routes by calling the route method instead of using the route annotations because this method preserves the function signatures for documentation.
*/
pub fn _add_routes(cfg: &mut ServiceConfig) {
    cfg.route("/{course_id}", web::get().to(get_course_lti_publications))
        .route(
            "/{course_id}/platforms/{registration_id}",
            web::put().to(publish_course_to_lti_platform),
        )
        .route(
            "/{course_id}/platforms/{registration_id}",
            web::delete().to(unpublish_course_from_lti_platform),
        )
        .route(
            "/{course_id}/platforms/{registration_id}/report-mode",
            web::put().to(set_course_lti_report_mode),
        );
}

#[cfg(test)]
#[path = "course_publications_tests.rs"]
mod tests;
