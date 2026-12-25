//! The issuer, the deployment id and the URLs of the platform role. The routes are in the server crate's
//! `controllers::lti::platform`.

use headless_lms_base::config::ApplicationConfiguration;
use headless_lms_models::lti::lti_tool_registrations::LtiToolRegistration;
use uuid::Uuid;

const PLATFORM_ROOT: &str = "/api/v0/lti/platform";

/// The issuer of our messages: the site's base URL without a trailing slash.
pub fn issuer(app_conf: &ApplicationConfiguration) -> String {
    app_conf.public_url("")
}

/// The one deployment id that the tool sees, wherever it is available. Tools key their data on it.
pub fn deployment_id(tool: &LtiToolRegistration) -> String {
    tool.id.to_string()
}

/// The OIDC authorization endpoint, where a tool sends the browser during a launch.
pub fn auth(app_conf: &ApplicationConfiguration) -> String {
    app_conf.public_url(&format!("{PLATFORM_ROOT}/auth"))
}

/// The OAuth 2.0 token endpoint, also the `aud` of a client assertion.
pub fn token(app_conf: &ApplicationConfiguration) -> String {
    app_conf.public_url(&format!("{PLATFORM_ROOT}/token"))
}

/// The line item container of a course.
pub fn ags_lineitems(app_conf: &ApplicationConfiguration, course_id: Uuid) -> String {
    app_conf.public_url(&format!(
        "{PLATFORM_ROOT}/ags/courses/{course_id}/lineitems"
    ))
}

/// The line item of an exercise, which has the id of the exercise's link. Tools append `/scores`.
pub fn ags_lineitem(app_conf: &ApplicationConfiguration, link_id: Uuid) -> String {
    app_conf.public_url(&format!("{PLATFORM_ROOT}/ags/lineitems/{link_id}"))
}

/// Where the notice before a tool's first launch posts.
pub fn continue_after_notice(app_conf: &ApplicationConfiguration) -> String {
    app_conf.public_url(&format!("{PLATFORM_ROOT}/launch/continue"))
}

/// Says what a tool of the course receives.
pub fn tool_notice(app_conf: &ApplicationConfiguration, course_id: Uuid, tool_id: Uuid) -> String {
    app_conf.public_url(&format!(
        "{PLATFORM_ROOT}/tools/{tool_id}/notice?course_id={course_id}"
    ))
}

/// Opens the tool of an exercise.
pub fn exercise_launch(app_conf: &ApplicationConfiguration, exercise_id: Uuid) -> String {
    app_conf.public_url(&format!("{PLATFORM_ROOT}/launch/exercise/{exercise_id}"))
}

/// Opens a tool placed on a course page.
pub fn link_launch(app_conf: &ApplicationConfiguration, page_id: Uuid, link_id: Uuid) -> String {
    app_conf.public_url(&format!(
        "{PLATFORM_ROOT}/launch/link/{link_id}?page_id={page_id}"
    ))
}
