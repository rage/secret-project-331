//! External tools and their placements.

use headless_lms_lti::platform::links::{LINK_ID_ATTRIBUTE, LTI_TOOL_BLOCK};
use headless_lms_models::PKeyPolicy;
use headless_lms_models::library::content_management::CreateNewCourseFixedIds;
use headless_lms_models::lti::LtiRegistrationState;
use headless_lms_models::lti::lti_tool_deployments::{self, LtiToolDeploymentScope};
use headless_lms_models::lti::lti_tool_registrations::{self, NewLtiToolRegistration};
use headless_lms_models::lti::lti_tool_resource_links::{
    self, LtiToolPlacement, NewLtiToolResourceLink,
};
use headless_lms_models::pages::CmsPageUpdate;
use headless_lms_utils::attributes;
use headless_lms_utils::document_schema_processor::GutenbergBlock;
use sqlx::PgConnection;
use uuid::{Uuid, uuid};

use super::LtiSeedContext;
use super::services::create_course;
use crate::programs::seed::seed_helpers::create_page;

/// Nothing answers at the tool's address: the system tests play the tool in the browser. Its host is
/// another site than ours, which the launch's cookie handling depends on.
const BROWSER_TOOL_ID: Uuid = uuid!("171a0000-0000-4a5e-9e6e-c0de00c00001");
const COURSE_ID: Uuid = uuid!("171a0000-0000-4a5e-9e6e-c0de00c00003");
const COURSE_INSTANCE_ID: Uuid = uuid!("171a0000-0000-4a5e-9e6e-c0de00c00004");
const EMBEDDED_LINK_ID: Uuid = uuid!("171a0000-0000-4a5e-9e6e-c0de00c00005");
const WINDOW_LINK_ID: Uuid = uuid!("171a0000-0000-4a5e-9e6e-c0de00c00006");

/// The system tests sign as the tool with the private key next to this one.
const BROWSER_TOOL_PUBLIC_KEY: &str =
    include_str!("../../../controllers/mock_lti_platform/test_public_key.pem");

/// Seeds tools and a course that uses them.
pub async fn seed(context: &LtiSeedContext) -> anyhow::Result<()> {
    let mut conn = context.db_pool.acquire().await?;
    let tool = lti_tool_registrations::insert(
        &mut conn,
        PKeyPolicy::Fixed(BROWSER_TOOL_ID),
        "browser-tool",
        LtiRegistrationState::Active,
        &NewLtiToolRegistration {
            name: "Browser test tool".to_string(),
            login_url: "http://lti-tool.test/login".to_string(),
            target_link_uri: "http://lti-tool.test/launch".to_string(),
            deep_linking_url: Some("http://lti-tool.test/pick".to_string()),
            redirect_uris: vec!["http://lti-tool.test/launch".to_string()],
            public_key_pem: Some(BROWSER_TOOL_PUBLIC_KEY.to_string()),
            share_name: true,
            share_email: true,
            custom_parameters: [("user".to_string(), "$User.id".to_string())].into(),
            ..Default::default()
        },
    )
    .await?;
    lti_tool_deployments::insert(
        &mut conn,
        PKeyPolicy::Generate,
        tool.id,
        LtiToolDeploymentScope::Organization(context.organization_id),
    )
    .await?;
    seed_course(context, &mut conn).await
}

/// A course page with the tool in a frame and in a window of its own.
async fn seed_course(context: &LtiSeedContext, conn: &mut PgConnection) -> anyhow::Result<()> {
    create_course(
        conn,
        context,
        CreateNewCourseFixedIds {
            course_id: COURSE_ID,
            default_course_instance_id: COURSE_INSTANCE_ID,
        },
        "LTI tools",
        "lti-tools",
        "A course with external tools.",
    )
    .await?;
    let mut content = Vec::new();
    for (id, title, opens_in_new_window) in [
        (EMBEDDED_LINK_ID, "Embedded tool", false),
        (WINDOW_LINK_ID, "Tool in a window", true),
    ] {
        lti_tool_resource_links::insert(
            conn,
            PKeyPolicy::Fixed(id),
            &NewLtiToolResourceLink {
                lti_tool_registration_id: BROWSER_TOOL_ID,
                course_id: COURSE_ID,
                placement: LtiToolPlacement::CourseLink,
                exercise_id: None,
                title: title.to_string(),
                description: None,
                target_link_uri: None,
                custom_parameters: Default::default(),
                opens_in_new_window,
            },
        )
        .await?;
        content.push(GutenbergBlock::block_with_name_and_attributes(
            LTI_TOOL_BLOCK,
            attributes! { LINK_ID_ATTRIBUTE: id.to_string() },
        ));
    }
    create_page(
        conn,
        COURSE_ID,
        context.users.admin_user_id,
        None,
        CmsPageUpdate {
            content,
            exercises: vec![],
            exercise_slides: vec![],
            exercise_tasks: vec![],
            url_path: "/tools".to_string(),
            title: "Tools".to_string(),
            chapter_id: None,
            hidden: false,
        },
    )
    .await?;
    Ok(())
}
