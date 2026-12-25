//! LTI 1.3. One submodule per table; the logic is in the `headless-lms-lti` crate.

pub mod course_link_scores;
pub mod exam_scores;
pub mod failure_digest;
pub mod lti_access_tokens;
pub mod lti_course_publications;
pub mod lti_delivery_pauses;
pub mod lti_exam_publications;
pub mod lti_launches;
pub mod lti_platform_deployments;
pub mod lti_platform_link_users;
pub mod lti_platform_registrations;
pub mod lti_platform_resource_links;
pub mod lti_score_changes;
pub mod lti_scores;
pub mod lti_service_calls;
pub mod lti_tool_deployments;
pub mod lti_tool_notices;
pub mod lti_tool_registrations;
pub mod lti_tool_resource_link_users;
pub mod lti_tool_resource_links;
pub mod lti_tool_score_log_entries;
pub mod lti_tool_user_ids;
pub mod lti_user_links;
pub mod platform_history;
pub mod scored_content;
pub mod target;
pub mod target_scores;
pub mod user_data;

use serde::{Deserialize, Serialize};
use sqlx::Type;
use utoipa::ToSchema;

/// Which side of LTI this app is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Type, ToSchema)]
#[sqlx(type_name = "lti_role", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum LtiRole {
    /// Another platform launches this app.
    Tool,
    /// This app launches an external tool.
    Platform,
}

/// Whether a platform or tool registration works.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Type, ToSchema)]
#[sqlx(type_name = "lti_registration_state", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum LtiRegistrationState {
    /// Waits for an admin, or for the other system to finish a dynamic registration.
    Pending,
    /// The only state in which it can launch or be launched.
    Active,
    Inactive,
}
