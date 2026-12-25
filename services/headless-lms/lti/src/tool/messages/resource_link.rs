//! A launch that opens a target.

use headless_lms_utils::safe_fetch::AllowedTargets;
use sqlx::PgTransaction;

use crate::LtiResult;
use crate::audit::LaunchLog;
use crate::state::LaunchContent;
use crate::tool::launch::{AcceptedLaunch, requested_target, store_resource_link};
use crate::tool::targets;

pub(crate) async fn open(
    tx: &mut PgTransaction<'_>,
    accepted: &AcceptedLaunch,
    allowed_targets: AllowedTargets,
    log: &mut LaunchLog,
) -> LtiResult<LaunchContent> {
    let target = requested_target(&accepted.launch, log)?;
    targets::check(tx, target, accepted.registration.id).await?;
    let resource_link_id = store_resource_link(tx, accepted, target, allowed_targets, log).await?;
    Ok(LaunchContent::Open {
        target,
        resource_link_id,
        return_url: accepted.launch.return_url.clone(),
    })
}
