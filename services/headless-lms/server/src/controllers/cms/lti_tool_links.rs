/*!
Handlers for HTTP requests to `/api/v0/cms/lti-tool-links`.

External tools that teachers place in course content, on a page or as an exercise.
*/

use std::collections::BTreeMap;

use headless_lms_lti::platform::deep_link;
use headless_lms_lti::platform::links;
use headless_lms_lti::platform::registration::is_writable;
use headless_lms_utils::strings::non_empty_trimmed_owned;
use models::lti::{
    lti_tool_deployments,
    lti_tool_registrations::{self, LtiToolRegistration},
    lti_tool_resource_links::{
        self, LtiToolPlacement, LtiToolResourceLink, LtiToolResourceLinkSettings,
    },
};
use utoipa::{OpenApi, ToSchema};

use crate::{domain::authorization::AuthorizationToken, prelude::*};

#[derive(OpenApi)]
#[openapi(paths(get_available_tools, create_tool_link, get_tool_link, update_tool_link))]
pub(crate) struct CmsLtiToolLinksApiDoc;

/// A tool a teacher can place in the course.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct LtiAvailableTool {
    pub lti_tool_registration_id: Uuid,
    pub name: String,
    /// Opens the tool's content picker, once `placement` and `accept_multiple`, and `link_id` for an
    /// existing link, are added to the query. `None` if the tool has none.
    pub content_picker_url: Option<String>,
    /// The origins the picker's frame may send messages from.
    pub tool_origins: Vec<String>,
    /// Whether the tool's frame may ask for the microphone, the camera and the screen.
    pub allow_media_capture: bool,
    /// Whether the tool receives the name of whoever opens it.
    pub shares_name: bool,
    /// Whether the tool receives the email address of whoever opens it.
    pub shares_email: bool,
}

/// The settings of a placement that a teacher edits.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct LtiToolLinkSettings {
    pub title: String,
    pub description: Option<String>,
    /// `None` opens the tool's own start page.
    pub target_link_uri: Option<String>,
    pub custom_parameters: BTreeMap<String, String>,
    pub opens_in_new_window: bool,
}

/// A placement to add to a course.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct NewLtiToolLinkPayload {
    /// One of the tools available in the course.
    pub lti_tool_registration_id: Uuid,
    pub placement: LtiToolPlacement,
    pub settings: LtiToolLinkSettings,
}

/// A placement of a tool, as the editor shows it.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct LtiToolLink {
    pub id: Uuid,
    pub course_id: Uuid,
    pub placement: LtiToolPlacement,
    pub lti_tool_registration_id: Uuid,
    /// Only for exercises; `None` until the exercise has been saved.
    pub exercise_id: Option<Uuid>,
    /// `None` if the tool's registration has been deleted.
    pub tool_name: Option<String>,
    /// `false` if the tool cannot be opened until an administrator makes it available again.
    pub is_available: bool,
    pub settings: LtiToolLinkSettings,
}

async fn authorize_editor(
    conn: &mut PgConnection,
    user: &AuthUser,
    course_id: Uuid,
) -> Result<AuthorizationToken, ControllerError> {
    let token = authorize(conn, Act::Edit, Some(user.id), Res::Course(course_id)).await?;
    Ok(token)
}

/// Trims the texts and checks them against what the tool is registered with.
fn cleaned(
    settings: LtiToolLinkSettings,
    tool: &LtiToolRegistration,
) -> Result<LtiToolResourceLinkSettings, ControllerError> {
    let settings = LtiToolResourceLinkSettings {
        title: settings.title.trim().to_string(),
        description: non_empty_trimmed_owned(settings.description),
        target_link_uri: non_empty_trimmed_owned(settings.target_link_uri),
        custom_parameters: settings.custom_parameters,
        opens_in_new_window: settings.opens_in_new_window,
    };
    links::validate_link(&settings.title, settings.target_link_uri.as_deref(), tool)
        .map_err(|message| controller_err!(BadRequest, message))?;
    // Postgres cannot store NUL and would answer with an error.
    let texts = [
        Some(&settings.title),
        settings.description.as_ref(),
        settings.target_link_uri.as_ref(),
    ];
    if texts.into_iter().flatten().any(|text| text.contains('\0')) {
        return Err(controller_err!(
            BadRequest,
            "Texts cannot contain the NUL character.".to_string()
        ));
    }
    if !settings.custom_parameters.iter().all(is_writable) {
        return Err(controller_err!(
            BadRequest,
            "Custom parameters must fit on a line each, as name=value.".to_string()
        ));
    }
    Ok(settings)
}

async fn with_tool(
    conn: &mut PgConnection,
    app_conf: &ApplicationConfiguration,
    link: LtiToolResourceLink,
) -> Result<LtiToolLink, ControllerError> {
    let tool = lti_tool_registrations::get_by_id(conn, link.lti_tool_registration_id)
        .await
        .optional()?;
    let is_available = app_conf.lti_configuration.tools_enabled
        && links::is_tool_available(conn, link.course_id, link.lti_tool_registration_id).await?;
    Ok(LtiToolLink {
        id: link.id,
        course_id: link.course_id,
        placement: link.placement,
        lti_tool_registration_id: link.lti_tool_registration_id,
        exercise_id: link.exercise_id,
        tool_name: tool.map(|tool| tool.name),
        is_available,
        settings: LtiToolLinkSettings {
            title: link.title,
            description: link.description,
            target_link_uri: link.target_link_uri,
            custom_parameters: serde_json::from_value(link.custom_parameters)?,
            opens_in_new_window: link.opens_in_new_window,
        },
    })
}

/// GET `/api/v0/cms/lti-tool-links/courses/{course_id}/tools`
#[utoipa::path(
    get,
    path = "/courses/{course_id}/tools",
    operation_id = "getCmsLtiAvailableTools",
    tag = "cms_lti_tool_links",
    params(("course_id" = Uuid, Path, description = "Course id")),
    responses((status = 200, description = "Tools available in the course", body = Vec<LtiAvailableTool>))
)]
#[instrument(skip_all, fields(course_id = ?course_id))]
async fn get_available_tools(
    course_id: web::Path<Uuid>,
    pool: web::Data<PgPool>,
    app_conf: web::Data<ApplicationConfiguration>,
    user: AuthUser,
) -> ControllerResult<web::Json<Vec<LtiAvailableTool>>> {
    let mut conn = pool.acquire().await?;
    let token = authorize_editor(&mut conn, &user, *course_id).await?;
    // The editors offer tools only in a course that gets some here.
    let tools = if app_conf.lti_configuration.tools_enabled {
        lti_tool_deployments::get_tools_available_in_course(&mut conn, *course_id).await?
    } else {
        Vec::new()
    };
    let tools = tools
        .into_iter()
        .map(|tool| LtiAvailableTool {
            lti_tool_registration_id: tool.id,
            content_picker_url: tool
                .deep_linking_url
                .as_ref()
                .map(|_| deep_link::request_url(&app_conf, tool.id, *course_id)),
            tool_origins: links::tool_origins(&tool),
            allow_media_capture: tool.allow_media_capture,
            shares_name: tool.share_name,
            shares_email: tool.share_email,
            name: tool.name,
        })
        .collect();
    token.authorized_ok(web::Json(tools))
}

/**
POST `/api/v0/cms/lti-tool-links/courses/{course_id}`

A link for an exercise is created without its exercise, which may not have been saved yet.
*/
#[utoipa::path(
    post,
    path = "/courses/{course_id}",
    operation_id = "createCmsLtiToolLink",
    tag = "cms_lti_tool_links",
    params(("course_id" = Uuid, Path, description = "Course id")),
    request_body = NewLtiToolLinkPayload,
    responses((status = 200, description = "Created link", body = LtiToolLink))
)]
#[instrument(skip_all, fields(course_id = ?course_id))]
async fn create_tool_link(
    course_id: web::Path<Uuid>,
    payload: web::Json<NewLtiToolLinkPayload>,
    pool: web::Data<PgPool>,
    app_conf: web::Data<ApplicationConfiguration>,
    user: AuthUser,
) -> ControllerResult<web::Json<LtiToolLink>> {
    let mut conn = pool.acquire().await?;
    let token = authorize_editor(&mut conn, &user, *course_id).await?;
    let payload = payload.into_inner();
    let not_available = || {
        controller_err!(
            BadRequest,
            "The tool is not available in this course.".to_string()
        )
    };
    let tool = lti_tool_registrations::get_by_id(&mut conn, payload.lti_tool_registration_id)
        .await
        .optional()?
        .ok_or_else(not_available)?;
    let settings = cleaned(payload.settings, &tool)?;
    let link = links::create(&mut conn, *course_id, tool.id, payload.placement, settings)
        .await?
        .ok_or_else(not_available)?;
    let link = with_tool(&mut conn, &app_conf, link).await?;
    token.authorized_ok(web::Json(link))
}

/// GET `/api/v0/cms/lti-tool-links/{id}`
#[utoipa::path(
    get,
    path = "/{id}",
    operation_id = "getCmsLtiToolLink",
    tag = "cms_lti_tool_links",
    params(("id" = Uuid, Path, description = "Resource link id")),
    responses((status = 200, description = "Link", body = LtiToolLink))
)]
#[instrument(skip_all, fields(id = ?id))]
async fn get_tool_link(
    id: web::Path<Uuid>,
    pool: web::Data<PgPool>,
    app_conf: web::Data<ApplicationConfiguration>,
    user: AuthUser,
) -> ControllerResult<web::Json<LtiToolLink>> {
    let mut conn = pool.acquire().await?;
    let link = lti_tool_resource_links::get_by_id(&mut conn, *id).await?;
    let token = authorize_editor(&mut conn, &user, link.course_id).await?;
    let link = with_tool(&mut conn, &app_conf, link).await?;
    token.authorized_ok(web::Json(link))
}

/**
PUT `/api/v0/cms/lti-tool-links/{id}`

The tool, course and placement of a link never change: tools keep data under its id.
*/
#[utoipa::path(
    put,
    path = "/{id}",
    operation_id = "updateCmsLtiToolLink",
    tag = "cms_lti_tool_links",
    params(("id" = Uuid, Path, description = "Resource link id")),
    request_body = LtiToolLinkSettings,
    responses((status = 200, description = "Updated link", body = LtiToolLink))
)]
#[instrument(skip_all, fields(id = ?id))]
async fn update_tool_link(
    id: web::Path<Uuid>,
    payload: web::Json<LtiToolLinkSettings>,
    pool: web::Data<PgPool>,
    app_conf: web::Data<ApplicationConfiguration>,
    user: AuthUser,
) -> ControllerResult<web::Json<LtiToolLink>> {
    let mut conn = pool.acquire().await?;
    let link = lti_tool_resource_links::get_by_id(&mut conn, *id).await?;
    let token = authorize_editor(&mut conn, &user, link.course_id).await?;
    let tool = lti_tool_registrations::get_by_id(&mut conn, link.lti_tool_registration_id).await?;
    let settings = cleaned(payload.into_inner(), &tool)?;
    let link = lti_tool_resource_links::update_settings(&mut conn, link.id, &settings).await?;
    let link = with_tool(&mut conn, &app_conf, link).await?;
    token.authorized_ok(web::Json(link))
}

/**
Add a route for each controller in this module.

The name starts with an underline in order to appear before other functions in the module documentation.

We add the routes by calling the route method instead of using the route annotations because this method preserves the function signatures for documentation.
*/
pub fn _add_routes(cfg: &mut ServiceConfig) {
    cfg.route(
        "/courses/{course_id}/tools",
        web::get().to(get_available_tools),
    )
    .route("/courses/{course_id}", web::post().to(create_tool_link))
    .route("/{id}", web::get().to(get_tool_link))
    .route("/{id}", web::put().to(update_tool_link));
}

#[cfg(test)]
mod tests {
    use actix_session::{SessionMiddleware, storage::CookieSessionStore};
    use actix_web::cookie::Key;
    use actix_web::http::{Method, StatusCode};
    use actix_web::{App, test};
    use models::lti::lti_tool_deployments::LtiToolDeploymentScope;
    use models::roles::{RoleDomain, UserRole};
    use serde_json::{Value, json};

    use super::*;
    use crate::test_helper::*;
    use models::test_helper::{LtiToolChange, edit_lti_tool_registration};

    const SESSION_KEY_BYTES: &[u8] =
        b"lti-tool-link-tests-cookie-signing-key-long-enough-0123456789-abcdef";

    /// Sends one request to the endpoints of this file or of the learner's view.
    async fn send(
        user: Option<Uuid>,
        method: Method,
        path: &str,
        body: Option<&Value>,
    ) -> (StatusCode, Value) {
        let pool = PgPool::connect(&isolated_database_url().await)
            .await
            .unwrap();
        let session =
            SessionMiddleware::builder(CookieSessionStore::default(), Key::from(SESSION_KEY_BYTES));
        let app = test::init_service(
            App::new()
                .app_data(web::Data::new(pool))
                .app_data(web::Data::new(init_app_conf().unwrap()))
                .route("/test-login/{user_id}", web::post().to(test_login))
                .service(web::scope("/cms").configure(_add_routes))
                .service(
                    web::scope("/view")
                        .configure(crate::controllers::main_frontend::lti::tool_links::_add_routes),
                )
                .wrap(session.cookie_secure(false).build()),
        )
        .await;
        let mut request = test::TestRequest::default().method(method).uri(path);
        if let Some(user) = user {
            request = request.cookie(sign_in(&app, user).await);
        }
        if let Some(body) = body {
            request = request.set_json(body);
        }
        let response = test::call_service(&app, request.to_request()).await;
        let status = response.status();
        let bytes = test::read_body(response).await;
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    struct Fixture {
        teacher: Uuid,
        other_teacher: Uuid,
        learner: Uuid,
        course: Uuid,
        page: Uuid,
        tool: Uuid,
        undeployed_tool: Uuid,
    }

    impl Fixture {
        async fn insert() -> Self {
            let mut conn = IsolatedConn::init().await;
            let mut tx = conn.begin().await;
            insert_data!(tx: tx; user: teacher, org: org, course: course, instance: _instance, course_module: _module, chapter: _chapter, page: page);
            insert_data!(tx: tx, user: teacher, org: org; course: other_course);
            insert_data!(tx: tx; user: other_teacher);
            insert_data!(tx: tx; user: learner);
            for (user, course) in [(teacher, course), (other_teacher, other_course)] {
                models::roles::insert(
                    tx.as_mut(),
                    user,
                    UserRole::Teacher,
                    RoleDomain::Course(course),
                )
                .await
                .unwrap();
            }
            let tool = models::test_helper::insert_lti_tool_registration(tx.as_mut()).await;
            let undeployed = models::test_helper::insert_lti_tool_registration(tx.as_mut()).await;
            for (tool, scope) in [
                (tool.id, LtiToolDeploymentScope::Organization(org)),
                (undeployed.id, LtiToolDeploymentScope::Course(other_course)),
            ] {
                lti_tool_deployments::insert(tx.as_mut(), PKeyPolicy::Generate, tool, scope)
                    .await
                    .unwrap();
            }
            models::courses::edit_for_testing(tx.as_mut(), course, |it| it.is_draft = false)
                .await
                .unwrap();
            edit_lti_tool_registration(tx.as_mut(), tool.id, |it| {
                it.login_url = "https://login.example.com:8443/?a=1".to_string();
                it.share_name = true;
            })
            .await;
            tx.commit().await;
            Self {
                teacher,
                other_teacher,
                learner,
                course,
                page,
                tool: tool.id,
                undeployed_tool: undeployed.id,
            }
        }

        fn body(&self, tool: Uuid, placement: &str) -> Value {
            json!({
                "lti_tool_registration_id": tool,
                "placement": placement,
                "settings": settings(" Simulation "),
            })
        }

        async fn create(&self, placement: &str) -> Value {
            let path = format!("/cms/courses/{}", self.course);
            let body = self.body(self.tool, placement);
            let (status, link) = send(Some(self.teacher), Method::POST, &path, Some(&body)).await;
            assert_eq!(status, StatusCode::OK, "{link}");
            link
        }
    }

    fn settings(title: &str) -> Value {
        json!({
            "title": title,
            "description": " ",
            "target_link_uri": "",
            "custom_parameters": { "level": "1" },
            "opens_in_new_window": true,
        })
    }

    #[actix_web::test]
    async fn only_editors_of_the_course_manage_its_links() {
        let fixture = Fixture::insert().await;
        let link = fixture.create("block").await;
        let id = link["id"].as_str().unwrap();
        let new = fixture.body(fixture.tool, "block");
        let changed = settings("Changed");
        for (method, path, body) in [
            (
                Method::GET,
                format!("/cms/courses/{}/tools", fixture.course),
                None,
            ),
            (
                Method::POST,
                format!("/cms/courses/{}", fixture.course),
                Some(&new),
            ),
            (Method::GET, format!("/cms/{id}"), None),
            (Method::PUT, format!("/cms/{id}"), Some(&changed)),
        ] {
            for (user, expected) in [
                (None, StatusCode::UNAUTHORIZED),
                (Some(fixture.learner), StatusCode::FORBIDDEN),
                (Some(fixture.other_teacher), StatusCode::FORBIDDEN),
                (Some(fixture.teacher), StatusCode::OK),
            ] {
                let (status, _) = send(user, method.clone(), &path, body).await;
                assert_eq!(status, expected, "{method} {path}");
            }
        }
    }

    #[actix_web::test]
    async fn links_are_made_for_every_placement_but_only_of_available_tools() {
        let fixture = Fixture::insert().await;
        let teacher = Some(fixture.teacher);
        let tools = format!("/cms/courses/{}/tools", fixture.course);
        let (_, available) = send(teacher, Method::GET, &tools, None).await;
        let ids: Vec<&Value> = available
            .as_array()
            .unwrap()
            .iter()
            .map(|tool| &tool["lti_tool_registration_id"])
            .collect();
        // Other tests add tools that are available everywhere.
        assert!(ids.contains(&&json!(fixture.tool)));
        assert!(!ids.contains(&&json!(fixture.undeployed_tool)));
        let mut tools = available.as_array().unwrap().iter();
        let tool = tools
            .find(|tool| tool["lti_tool_registration_id"] == json!(fixture.tool))
            .unwrap();
        assert_eq!(tool["shares_name"], json!(true));
        assert_eq!(tool["shares_email"], json!(false));
        for placement in ["block", "course_link", "exercise"] {
            let link = fixture.create(placement).await;
            assert_eq!(link["placement"], placement);
            assert_eq!(link["exercise_id"], Value::Null);
            assert_eq!(link["is_available"], true);
            assert_eq!(
                link["settings"],
                json!({
                    "title": "Simulation",
                    "description": null,
                    "target_link_uri": null,
                    "custom_parameters": { "level": "1" },
                    "opens_in_new_window": true,
                })
            );
        }

        let path = format!("/cms/courses/{}", fixture.course);
        let mut untitled = fixture.body(fixture.tool, "block");
        untitled["settings"]["title"] = json!(" ");
        let mut elsewhere = fixture.body(fixture.tool, "block");
        elsewhere["settings"]["target_link_uri"] = json!("https://elsewhere.example/item");
        for body in [
            fixture.body(fixture.undeployed_tool, "block"),
            untitled,
            elsewhere,
        ] {
            let (status, _) = send(teacher, Method::POST, &path, Some(&body)).await;
            assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        }
    }

    #[actix_web::test]
    async fn settings_that_cannot_be_stored_or_shown_are_refused() {
        let fixture = Fixture::insert().await;
        let link = fixture.create("block").await;
        let update = format!("/cms/{}", link["id"].as_str().unwrap());
        let create = format!("/cms/courses/{}", fixture.course);
        for (field, value) in [
            ("title", json!("a\0b")),
            ("description", json!("a\0b")),
            ("target_link_uri", json!("https://tool.example.com/a\0b")),
            ("custom_parameters", json!({ "a\0": "1" })),
            ("custom_parameters", json!({ "a": "\0" })),
            ("custom_parameters", json!({ "a=b": "1" })),
            ("custom_parameters", json!({ " a": "1" })),
            ("custom_parameters", json!({ "": "1" })),
            ("custom_parameters", json!({ "a": "two\nlines" })),
        ] {
            let mut changed = settings("Changed");
            changed[field] = value.clone();
            let mut new = fixture.body(fixture.tool, "block");
            new["settings"] = changed.clone();
            for (method, path, body) in [
                (Method::POST, &create, &new),
                (Method::PUT, &update, &changed),
            ] {
                let (status, _) =
                    send(Some(fixture.teacher), method.clone(), path, Some(body)).await;
                assert_eq!(
                    status,
                    StatusCode::UNPROCESSABLE_ENTITY,
                    "{method} {field} {value}"
                );
            }
        }
    }

    #[actix_web::test]
    async fn an_update_changes_the_settings_and_nothing_else() {
        let fixture = Fixture::insert().await;
        let link = fixture.create("block").await;
        let id: Uuid = link["id"].as_str().unwrap().parse().unwrap();
        let mut body = settings("Changed");
        body["lti_tool_registration_id"] = json!(Uuid::new_v4());
        body["course_id"] = json!(Uuid::new_v4());
        let path = format!("/cms/{id}");
        let (status, _) = send(Some(fixture.teacher), Method::PUT, &path, Some(&body)).await;
        assert_eq!(status, StatusCode::OK);
        let mut elsewhere = body.clone();
        elsewhere["target_link_uri"] = json!("https://elsewhere.example/item");
        let (status, _) = send(Some(fixture.teacher), Method::PUT, &path, Some(&elsewhere)).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

        let mut conn = IsolatedConn::init().await;
        let mut tx = conn.begin().await;
        let row = lti_tool_resource_links::get_by_id(tx.as_mut(), id)
            .await
            .unwrap();
        assert_eq!(row.title, "Changed");
        assert_eq!(row.lti_tool_registration_id, fixture.tool);
        assert_eq!(row.course_id, fixture.course);
    }

    /// Without its registration, nothing says which addresses the tool has.
    #[actix_web::test]
    async fn a_link_of_a_deleted_tool_cannot_be_edited() {
        let fixture = Fixture::insert().await;
        let link = fixture.create("block").await;
        let path = format!("/cms/{}", link["id"].as_str().unwrap());
        let body = settings("Changed");
        let (status, _) = send(Some(fixture.teacher), Method::PUT, &path, Some(&body)).await;
        assert_eq!(status, StatusCode::OK);

        let mut conn = IsolatedConn::init().await;
        let mut tx = conn.begin().await;
        LtiToolChange::DeleteTool(fixture.tool)
            .apply(tx.as_mut())
            .await
            .unwrap();
        tx.commit().await;
        let (status, _) = send(Some(fixture.teacher), Method::PUT, &path, Some(&body)).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }

    #[actix_web::test]
    async fn guests_see_a_placed_tool_until_it_is_gone() {
        let fixture = Fixture::insert().await;
        let link = fixture.create("block").await;
        let id = link["id"].as_str().unwrap();
        let path = format!("/view/pages/{}/{id}", fixture.page);
        let (status, _) = send(None, Method::GET, &path, None).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "not on the page yet");

        let content = json!([{
            "clientId": Uuid::new_v4(),
            "name": links::LTI_TOOL_BLOCK,
            "isValid": true,
            "attributes": { links::LINK_ID_ATTRIBUTE: id },
            "innerBlocks": [],
        }]);
        let mut conn = IsolatedConn::init().await;
        let mut tx = conn.begin().await;
        models::pages::update_page_content(tx.as_mut(), fixture.page, &content)
            .await
            .unwrap();
        tx.commit().await;
        let (status, view) = send(None, Method::GET, &path, None).await;
        assert_eq!(status, StatusCode::OK, "{view}");
        let page = fixture.page;
        assert_eq!(
            view,
            json!({
                "title": "Simulation",
                "description": null,
                "opens_in_new_window": true,
                "launch_url": format!(
                    "http://project-331.local/api/v0/lti/platform/launch/link/{id}?page_id={page}"
                ),
                "notice_url": format!(
                    "http://project-331.local/api/v0/lti/platform/tools/{}/notice?course_id={}",
                    fixture.tool, fixture.course
                ),
                "unavailable_reason": null,
                "tool_origins": ["https://login.example.com:8443", "https://tool.example.com"],
                "allow_media_capture": false,
            })
        );

        let mut conn = IsolatedConn::init().await;
        let mut tx = conn.begin().await;
        LtiToolChange::WithdrawTool(fixture.tool)
            .apply(tx.as_mut())
            .await
            .unwrap();
        tx.commit().await;
        let (_, view) = send(None, Method::GET, &path, None).await;
        assert_eq!(view["launch_url"], Value::Null);
        assert_eq!(view["unavailable_reason"], "tool_not_available");
        assert_eq!(view["tool_origins"], json!([]));
        assert_eq!(view["notice_url"], Value::Null);
    }
}
