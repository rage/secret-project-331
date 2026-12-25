/*!
Handlers for HTTP requests to `/api/v0/main-frontend/lti/tool-links`.

External tools on course pages, as learners see them. Teachers place them through
[`crate::controllers::cms::lti_tool_links`].
*/

use headless_lms_lti::platform::links::{self, ExerciseObstacle};
use headless_lms_lti::platform::urls;
use models::lti::lti_tool_resource_links::LtiToolResourceLink;
use utoipa::{OpenApi, ToSchema};

use crate::domain::error::missing_controller_error;
use crate::prelude::*;

#[derive(OpenApi)]
#[openapi(paths(get_tool_on_page, get_tool_of_exercise))]
pub(crate) struct MainFrontendLtiToolLinksApiDoc;

/// Why the user cannot open a tool on a page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum LtiToolUnavailableReason {
    /// An administrator has deactivated or removed the tool.
    ToolNotAvailable,
    /// The user does not take this language version of the course.
    NotInCourse,
    /// The user has not unlocked the exercise's chapter.
    ChapterNotUnlocked,
}

/// A tool on a course page, as the user sees it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct LtiToolOnPage {
    pub title: String,
    pub description: Option<String>,
    pub opens_in_new_window: bool,
    /// Opens the tool, in a frame or a window of its own. `None` if the user cannot open it now.
    pub launch_url: Option<String>,
    /// Set exactly when there is no `launch_url`.
    pub unavailable_reason: Option<LtiToolUnavailableReason>,
    /// Our page that says what the tool receives. `None` if the tool is not available.
    pub notice_url: Option<String>,
    /// The origins the tool's frame may send messages from.
    pub tool_origins: Vec<String>,
    /// Whether the tool's frame may ask for the microphone, the camera and the screen.
    pub allow_media_capture: bool,
}

/**
GET `/api/v0/main-frontend/lti/tool-links/pages/{page_id}/{link_id}` - A tool placed on a page.

For everyone who can see the page, guests included. Opening the tool needs an account.
*/
#[utoipa::path(
    get,
    path = "/pages/{page_id}/{link_id}",
    operation_id = "getLtiToolOnPage",
    tag = "lti",
    params(
        ("page_id" = Uuid, Path, description = "Page id"),
        ("link_id" = Uuid, Path, description = "Resource link id")
    ),
    responses((status = 200, description = "The tool on the page", body = LtiToolOnPage))
)]
#[instrument(skip(pool, user, app_conf))]
async fn get_tool_on_page(
    path: web::Path<(Uuid, Uuid)>,
    pool: web::Data<PgPool>,
    user: Option<AuthUser>,
    app_conf: web::Data<ApplicationConfiguration>,
) -> ControllerResult<web::Json<LtiToolOnPage>> {
    let (page_id, link_id) = path.into_inner();
    let mut conn = pool.acquire().await?;
    let user_id = user.map(|user| user.id);
    let placed = links::get_visible_link(&mut conn, user_id, link_id, page_id).await?;
    // `get_visible_link` has checked that the user may see the page.
    let token = skip_authorize();
    let link = placed
        .ok_or_else(missing_controller_error(
            ControllerErrorType::NotFound,
            "Tool not found on the page",
        ))?
        .link;
    let launch_url = urls::link_launch(&app_conf, page_id, link_id);
    token.authorized_ok(web::Json(
        tool_on_page(&mut conn, &app_conf, link, Ok(launch_url)).await?,
    ))
}

/**
GET `/api/v0/main-frontend/lti/tool-links/exercises/{exercise_id}` - The tool of an exercise.

For everyone who can see the exercise, guests included. Opening the tool needs an account.
*/
#[utoipa::path(
    get,
    path = "/exercises/{exercise_id}",
    operation_id = "getLtiToolOfExercise",
    tag = "lti",
    params(("exercise_id" = Uuid, Path, description = "Exercise id")),
    responses((status = 200, description = "The tool of the exercise", body = LtiToolOnPage))
)]
#[instrument(skip(pool, user, app_conf))]
async fn get_tool_of_exercise(
    exercise_id: web::Path<Uuid>,
    pool: web::Data<PgPool>,
    user: Option<AuthUser>,
    app_conf: web::Data<ApplicationConfiguration>,
) -> ControllerResult<web::Json<LtiToolOnPage>> {
    let mut conn = pool.acquire().await?;
    let user_id = user.map(|user| user.id);
    let visible = links::get_visible_exercise_link(&mut conn, user_id, *exercise_id).await?;
    // `get_visible_exercise_link` has checked that the user may see the exercise.
    let token = skip_authorize();
    let visible = visible.ok_or_else(missing_controller_error(
        ControllerErrorType::NotFound,
        "Tool not found in the exercise",
    ))?;
    // Guests keep the URL, so that the page asks them to sign in.
    let obstacle = match user_id {
        Some(user_id) => links::exercise_obstacle(&mut conn, user_id, &visible).await?,
        None => None,
    };
    let launch_url = match obstacle {
        None => Ok(urls::exercise_launch(&app_conf, *exercise_id)),
        Some(ExerciseObstacle::NotInCourse) => Err(LtiToolUnavailableReason::NotInCourse),
        Some(ExerciseObstacle::ChapterNotUnlocked) => {
            Err(LtiToolUnavailableReason::ChapterNotUnlocked)
        }
    };
    let link = visible.placed.link;
    token.authorized_ok(web::Json(
        tool_on_page(&mut conn, &app_conf, link, launch_url).await?,
    ))
}

async fn tool_on_page(
    conn: &mut PgConnection,
    app_conf: &ApplicationConfiguration,
    link: LtiToolResourceLink,
    launch_url: Result<String, LtiToolUnavailableReason>,
) -> Result<LtiToolOnPage, ControllerError> {
    let tool = if app_conf.lti_configuration.tools_enabled {
        links::available_tool(conn, link.course_id, link.lti_tool_registration_id).await?
    } else {
        None
    };
    let launch_url = match &tool {
        Some(_) => launch_url,
        None => Err(LtiToolUnavailableReason::ToolNotAvailable),
    };
    Ok(LtiToolOnPage {
        unavailable_reason: launch_url.as_ref().err().copied(),
        launch_url: launch_url.ok(),
        notice_url: tool
            .as_ref()
            .map(|tool| urls::tool_notice(app_conf, link.course_id, tool.id)),
        tool_origins: tool.as_ref().map(links::tool_origins).unwrap_or_default(),
        allow_media_capture: tool.as_ref().is_some_and(|tool| tool.allow_media_capture),
        title: link.title,
        description: link.description,
        opens_in_new_window: link.opens_in_new_window,
    })
}

/**
Add a route for each controller in this module.

The name starts with an underline in order to appear before other functions in the module documentation.

We add the routes by calling the route method instead of using the route annotations because this method preserves the function signatures for documentation.
*/
pub fn _add_routes(cfg: &mut ServiceConfig) {
    cfg.route(
        "/pages/{page_id}/{link_id}",
        web::get().to(get_tool_on_page),
    )
    .route(
        "/exercises/{exercise_id}",
        web::get().to(get_tool_of_exercise),
    );
}
