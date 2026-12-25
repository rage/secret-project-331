//! One file per launch message type.

mod deep_linking;
mod resource_link;

use headless_lms_utils::safe_fetch::AllowedTargets;
use sqlx::PgTransaction;

use crate::audit::LaunchLog;
use crate::protocol::message_type::LtiMessageType;
use crate::state::LaunchContent;
use crate::tool::launch::AcceptedLaunch;
use crate::{LtiErrorCode, LtiResult};

/// Hands a launch to its message type. `tx` also stores the launch, so a refusal leaves nothing behind.
pub async fn open(
    tx: &mut PgTransaction<'_>,
    accepted: &AcceptedLaunch,
    allowed_targets: AllowedTargets,
    log: &mut LaunchLog,
) -> LtiResult<LaunchContent> {
    match accepted.launch.message_type {
        LtiMessageType::ResourceLinkRequest => {
            resource_link::open(tx, accepted, allowed_targets, log).await
        }
        LtiMessageType::DeepLinkingRequest => deep_linking::open(accepted),
        LtiMessageType::DeepLinkingResponse => Err(LtiErrorCode::UnsupportedMessageType.into()),
    }
}
