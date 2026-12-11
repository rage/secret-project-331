//! Controllers for requests starting with `/api/v0/main-frontend/chatbots/`.
use crate::prelude::*;
use headless_lms_models::{
    application_task_default_language_models::ApplicationTask,
    chatbot_configurations::CreateChatbotRequest,
};
use utoipa::{OpenApi, ToSchema};

use models::chatbot_configurations::{
    ChatbotConfiguration, NewChatbotConf, normalized_tool_categories,
};

#[derive(OpenApi)]
#[openapi(paths(
    get_chatbot,
    edit_chatbot,
    delete_chatbot,
    get_all_chatbots,
    create_chatbot,
    put_course_designer_assistant
))]
pub(crate) struct MainFrontendChatbotsApiDoc;

/// GET `/api/v0/main-frontend/chatbots/{chatbot_configuration_id}`
#[utoipa::path(
    get,
    path = "/{chatbot_configuration_id}",
    operation_id = "getChatbotConfiguration",
    tag = "chatbots",
    params(
        ("chatbot_configuration_id" = Uuid, Path, description = "Chatbot configuration id")
    ),
    responses(
        (status = 200, description = "Chatbot configuration", body = ChatbotConfiguration)
    )
)]
#[instrument(skip_all, fields(chatbot_configuration_id = ?chatbot_configuration_id))]
async fn get_chatbot(
    chatbot_configuration_id: web::Path<Uuid>,
    pool: web::Data<PgPool>,
    user: AuthUser,
) -> ControllerResult<web::Json<ChatbotConfiguration>> {
    let mut conn = pool.acquire().await?;
    let configuration =
        models::chatbot_configurations::get_by_id(&mut conn, *chatbot_configuration_id).await?;

    let token = if let Some(course_id) = configuration.course_id {
        authorize(&mut conn, Act::Edit, Some(user.id), Res::Course(course_id)).await?
    } else {
        authorize(&mut conn, Act::Edit, Some(user.id), Res::GlobalPermissions).await?
    };

    token.authorized_ok(web::Json(configuration))
}

/// POST `/api/v0/main-frontend/chatbots/{chatbot_configuration_id}`
#[utoipa::path(
    post,
    path = "/{chatbot_configuration_id}",
    operation_id = "configureChatbot",
    tag = "chatbots",
    params(
        ("chatbot_configuration_id" = Uuid, Path, description = "Chatbot configuration id")
    ),
    request_body = NewChatbotConf,
    responses(
        (status = 200, description = "Updated chatbot configuration", body = ChatbotConfiguration),
        (status = 403, description = "Enabling or disabling admin-support tool categories requires global admin permissions")
    )
)]
#[instrument(skip_all, fields(chatbot_configuration_id = ?chatbot_configuration_id))]
async fn edit_chatbot(
    chatbot_configuration_id: web::Path<Uuid>,
    payload: web::Json<NewChatbotConf>,
    pool: web::Data<PgPool>,
    user: AuthUser,
) -> ControllerResult<web::Json<ChatbotConfiguration>> {
    let mut conn = pool.acquire().await?;
    let chatbot =
        models::chatbot_configurations::get_by_id(&mut conn, *chatbot_configuration_id).await?;
    let token = if let Some(course_id) = chatbot.course_id {
        authorize(&mut conn, Act::Edit, Some(user.id), Res::Course(course_id)).await?
    } else {
        authorize(&mut conn, Act::Edit, Some(user.id), Res::GlobalPermissions).await?
    };

    let stored_admin_categories: Vec<_> =
        normalized_tool_categories(&chatbot.enabled_tool_categories)
            .into_iter()
            .filter(|category| category.requires_global_admin())
            .collect();
    let requested_admin_categories: Vec<_> =
        normalized_tool_categories(&payload.enabled_tool_categories)
            .into_iter()
            .filter(|category| category.requires_global_admin())
            .collect();
    if stored_admin_categories != requested_admin_categories {
        authorize(
            &mut conn,
            Act::Administrate,
            Some(user.id),
            Res::GlobalPermissions,
        )
        .await?;
    }

    let mut input = payload.into_inner();
    input.chatbot_name = input.chatbot_name.trim().to_string();
    if input.chatbot_name.is_empty() {
        return Err(controller_err!(
            BadRequest,
            "Chatbot configuration name cannot be empty"
        ));
    }

    let configuration: ChatbotConfiguration =
        models::chatbot_configurations::edit(&mut conn, input, *chatbot_configuration_id).await?;
    token.authorized_ok(web::Json(configuration))
}

/// DELETE `/api/v0/main-frontend/chatbots/{chatbot_configuration_id}`
#[utoipa::path(
    delete,
    path = "/{chatbot_configuration_id}",
    operation_id = "deleteChatbotConfiguration",
    tag = "chatbots",
    params(
        ("chatbot_configuration_id" = Uuid, Path, description = "Chatbot configuration id")
    ),
    responses(
        (status = 200, description = "Deleted chatbot configuration")
    )
)]
#[instrument(skip_all, fields(chatbot_configuration_id = ?chatbot_configuration_id))]
async fn delete_chatbot(
    chatbot_configuration_id: web::Path<Uuid>,
    pool: web::Data<PgPool>,
    user: AuthUser,
) -> ControllerResult<web::Json<()>> {
    let mut conn = pool.acquire().await?;
    let chatbot =
        models::chatbot_configurations::get_by_id(&mut conn, *chatbot_configuration_id).await?;
    let token = if let Some(course_id) = chatbot.course_id {
        authorize(&mut conn, Act::Edit, Some(user.id), Res::Course(course_id)).await?
    } else {
        authorize(&mut conn, Act::Edit, Some(user.id), Res::GlobalPermissions).await?
    };
    models::chatbot_configurations::delete(&mut conn, *chatbot_configuration_id).await?;

    token.authorized_ok(web::Json(()))
}

/// GET `/api/v0/main-frontend/chatbots`
#[utoipa::path(
    get,
    path = "/",
    operation_id = "getAllChatbots",
    tag = "chatbots",
    responses(
        (status = 200, description = "All chatbots", body = Vec<ChatbotConfiguration>)
    )
)]
#[instrument(skip_all)]
async fn get_all_chatbots(
    pool: web::Data<PgPool>,
    user: AuthUser,
) -> ControllerResult<web::Json<Vec<ChatbotConfiguration>>> {
    let mut conn = pool.acquire().await?;
    let all_chatbots = models::chatbot_configurations::get_all_chatbots(&mut conn).await?;
    let token = authorize(&mut conn, Act::View, Some(user.id), Res::GlobalPermissions).await?;
    token.authorized_ok(web::Json(all_chatbots))
}

/// POST `/api/v0/main-frontend/chatbots/create`
#[utoipa::path(
    post,
    path = "/create",
    operation_id = "createChatbot",
    tag = "chatbots",
    request_body(
        content = CreateChatbotRequest,
        description = "JSON object with chatbot name and optional course id, e.g. \"name: 'Chatbot 1', course_id: null, purpose: 'This chatbot will help students learn.'\".",
        content_type = "application/json"
    ),
    responses(
        (status = 200, description = "Created chatbot", body = ChatbotConfiguration)
    )
)]
#[instrument(skip_all)]
async fn create_chatbot(
    payload: web::Json<CreateChatbotRequest>,
    app_conf: web::Data<ApplicationConfiguration>,
    pool: web::Data<PgPool>,
    user: AuthUser,
) -> ControllerResult<web::Json<ChatbotConfiguration>> {
    let mut conn = pool.acquire().await?;
    let course_id = payload.course_id;
    let purpose = &payload.purpose;
    let name = payload.name.trim();
    if purpose.trim().is_empty() || name.is_empty() {
        return Err(controller_err!(
            BadRequest,
            "Chatbot configuration name or purpose cannot be empty"
        ));
    }
    let (token, course) = if let Some(course_id) = course_id {
        let token = authorize(&mut conn, Act::Edit, Some(user.id), Res::Course(course_id)).await?;
        let course = models::courses::get_course(&mut conn, course_id).await?;

        if !course.can_add_chatbot {
            return Err(controller_err!(
                BadRequest,
                "Course doesn't allow creating chatbots.".to_string()
            ));
        }
        (token, Some(course))
    } else {
        (
            authorize(&mut conn, Act::Edit, Some(user.id), Res::GlobalPermissions).await?,
            None,
        )
    };

    let mut tx = conn.begin().await?;

    let model = models::chatbot_configurations_models::get_default(&mut tx)
        .await
        .map_err(|e| {
            controller_err!(
                BadRequest,
                "No default chatbot model configured. Ask an admin to set one.".to_string(),
                e
            )
        })?;

    let mut chatbot_to_insert = NewChatbotConf {
        chatbot_name: name.to_string(),
        course_id,
        model_id: model.id,
        publicly_accessible: course_id.is_none(),
        ..Default::default()
    };
    if !payload.skip_azure_stuff {
        let task_llm = models::application_task_default_language_models::get_for_task(
            &mut tx,
            ApplicationTask::PromptCreation,
        )
        .await?;

        let (course_name, course_desc) = if let Some(c) = course {
            (Some(c.name), c.description)
        } else {
            (None, None)
        };

        let prompt_res = headless_lms_chatbot::prompt_creation::generate_prompt(
            app_conf.as_ref(),
            task_llm.clone(),
            course_name.to_owned(),
            course_desc.to_owned(),
            purpose,
        )
        .await?;

        chatbot_to_insert = NewChatbotConf {
            prompt: prompt_res.prompt,
            initial_message: prompt_res.first_message,
            initial_suggested_messages: Some(prompt_res.suggested_messages),
            ..chatbot_to_insert
        };
    };

    let configuration =
        models::chatbot_configurations::insert(&mut tx, PKeyPolicy::Generate, chatbot_to_insert)
            .await?;
    tx.commit().await?;

    token.authorized_ok(web::Json(configuration))
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct SetCourseDesignerAssistantRequest {
    pub course_designer_assistant: bool,
}

/// PUT `/api/v0/main-frontend/chatbots/{chatbot_configuration_id}/course-designer-assistant`
///
/// Makes the chatbot the course design assistant on every plan page, taking the role from any
/// other configuration, or removes the role from it.
#[utoipa::path(
    put,
    path = "/{chatbot_configuration_id}/course-designer-assistant",
    operation_id = "setChatbotCourseDesignerAssistant",
    tag = "chatbots",
    params(
        ("chatbot_configuration_id" = Uuid, Path, description = "Chatbot configuration id")
    ),
    request_body = SetCourseDesignerAssistantRequest,
    responses(
        (status = 200, description = "Updated chatbot configuration", body = ChatbotConfiguration)
    )
)]
#[instrument(skip_all, fields(chatbot_configuration_id = ?chatbot_configuration_id))]
async fn put_course_designer_assistant(
    chatbot_configuration_id: web::Path<Uuid>,
    payload: web::Json<SetCourseDesignerAssistantRequest>,
    pool: web::Data<PgPool>,
    user: AuthUser,
) -> ControllerResult<web::Json<ChatbotConfiguration>> {
    let mut conn = pool.acquire().await?;
    // Every plan member on the site talks to this chatbot, so only a global admin may choose it.
    let token = authorize(
        &mut conn,
        Act::Administrate,
        Some(user.id),
        Res::GlobalPermissions,
    )
    .await?;
    if payload.course_designer_assistant {
        models::chatbot_configurations::set_course_designer_assistant(
            &mut conn,
            *chatbot_configuration_id,
        )
        .await?;
    } else {
        models::chatbot_configurations::clear_course_designer_assistant(
            &mut conn,
            *chatbot_configuration_id,
        )
        .await?;
    }
    let configuration =
        models::chatbot_configurations::get_by_id(&mut conn, *chatbot_configuration_id).await?;
    token.authorized_ok(web::Json(configuration))
}

pub fn _add_routes(cfg: &mut web::ServiceConfig) {
    cfg.route("/{chatbot_configuration_id}", web::get().to(get_chatbot))
        .route("/create", web::post().to(create_chatbot))
        .route("/{chatbot_configuration_id}", web::post().to(edit_chatbot))
        .route(
            "/{chatbot_configuration_id}",
            web::delete().to(delete_chatbot),
        )
        .route(
            "/{chatbot_configuration_id}/course-designer-assistant",
            web::put().to(put_course_designer_assistant),
        )
        .route("/", web::get().to(get_all_chatbots));
}
