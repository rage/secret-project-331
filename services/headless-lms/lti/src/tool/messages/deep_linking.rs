//! A launch that opens the picker.

use crate::protocol::roles::LtiClaimedRole;
use crate::state::LaunchContent;
use crate::tool::continue_launch::no_user;
use crate::tool::deep_linking::check_request;
use crate::tool::launch::AcceptedLaunch;
use crate::{LtiErrorCode, LtiResult};

pub(crate) fn open(accepted: &AcceptedLaunch) -> LtiResult<LaunchContent> {
    let settings = accepted
        .launch
        .deep_linking_settings
        .clone()
        .ok_or(LtiErrorCode::InvalidClaims)?;
    check_request(&accepted.registration, &settings)?;
    // The platform can be told only now. For a page in its frame, the continue page explains it instead.
    if !accepted.from_frame && accepted.launch.connectable_sub().is_none() {
        return Err(no_user(LtiClaimedRole::has_test_user(
            &accepted.launch.roles,
        )));
    }
    Ok(LaunchContent::Pick(settings))
}
