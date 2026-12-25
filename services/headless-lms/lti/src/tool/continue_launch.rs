//! What the continue page does with a launch that waits there: opens it, or says what the learner has to
//! do first. Cookies and the HTTP answer are the caller's.

use headless_lms_authorization::authorize_access_to_course_material;
use headless_lms_models as models;
use headless_lms_models::lti::LtiRole;
use headless_lms_models::lti::lti_platform_registrations::LtiPlatformRegistration;
use headless_lms_models::secret::OutboundSecret;
use headless_lms_utils::secret_string::expose_option;
use serde::{Deserialize, Serialize};
use sqlx::{Connection, PgConnection, PgPool};
use tracing::error;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::audit::LaunchLog;
use crate::error::is_allowed;
use crate::protocol::claims::ClaimedIdentity;
use crate::protocol::deep_linking::DeepLinkingSettings;
use crate::protocol::error_code::LtiRefusal;
use crate::protocol::roles::LtiClaimedRole;
use crate::state::{LaunchContent, LaunchTicket, LtiStateStore, PendingLaunch};
use crate::tool::linking::{self, LinkStanding, ReturnUrl};
use crate::tool::{deep_linking, targets};
use crate::{LtiError, LtiErrorCode, LtiResult};

/// Which two sides a link joins, for the learner to recognize.
#[derive(Debug, Serialize, Deserialize, Clone, ToSchema)]
pub struct LtiLinkParties {
    pub platform_name: String,
    /// `None` when the platform did not send a name.
    #[schema(value_type = Option<String>)]
    pub platform_user_name: Option<OutboundSecret>,
    /// Only when there is no name. For the learner to recognize, never to find an account by.
    #[schema(value_type = Option<String>)]
    pub platform_user_email: Option<OutboundSecret>,
    /// The signed-in account.
    #[schema(value_type = String)]
    pub account_email: OutboundSecret,
}

/// Which side of the link already belongs to someone else.
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone, Copy, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum LtiLinkConflict {
    /// The platform's user is linked to another account here.
    PlatformUserLinked,
    /// The signed-in account is linked to another of the platform's users.
    AccountLinked,
}

/// The way back to the platform the learner came from.
#[derive(Debug, Serialize, PartialEq, Eq, Clone, ToSchema)]
pub struct LtiReturnLink {
    pub platform_name: String,
    #[schema(value_type = String)]
    pub url: ReturnUrl,
}

/// Course material that anyone may read. Nothing that is done there reaches the platform.
#[derive(Debug, Serialize, PartialEq, Eq, Clone, ToSchema)]
pub struct LtiReading {
    pub platform_name: String,
    pub path: String,
    pub return_link: Option<LtiReturnLink>,
}

/// What the continue page does next.
#[derive(Debug, Serialize, Clone, ToSchema)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum LtiContinueStep {
    /// Go to `path`. The launch is recorded on the account.
    Opened {
        // The picker's path holds a one-time code.
        #[schema(value_type = String)]
        path: OutboundSecret,
        /// `None` when the platform sent no return URL or one that is not on its own site.
        return_link: Option<LtiReturnLink>,
    },
    /// Nobody is signed in. `reading` is `None` if the content needs an account.
    SignIn {
        reading: Option<LtiReading>,
    },
    /// The platform did not say who the learner is, but anyone may read the content.
    ReadOnly {
        reading: LtiReading,
        /// The platform made this user up, such as for a student preview.
        is_preview_user: bool,
    },
    /// Ask the learner. Nothing is stored yet.
    ConfirmLink {
        user_id: Uuid,
        parties: LtiLinkParties,
    },
    /// Refused for the signed-in account. Another account can continue with the same code.
    AccountConflict {
        conflict: LtiLinkConflict,
        parties: LtiLinkParties,
        reference_id: Uuid,
    },
    /// The platform did not say who the learner is, and the content needs an account.
    Anonymous {
        platform_name: String,
        reference_id: Uuid,
        is_preview_user: bool,
    },
    Refused(LtiRefusal),
}

impl LtiContinueStep {
    /// Whether nothing more can come of the launch. Until then its ticket keeps working.
    pub fn ends_launch(&self) -> bool {
        match self {
            Self::Opened { .. } | Self::Anonymous { .. } | Self::Refused(_) => true,
            Self::SignIn { .. }
            | Self::ReadOnly { .. }
            | Self::ConfirmLink { .. }
            | Self::AccountConflict { .. } => false,
        }
    }
}

/// Suggestions for the sign-up form. Everything is `None` when the code finds no launch, whatever the
/// reason.
#[derive(Debug, Default, Serialize, Deserialize, Clone, ToSchema)]
pub struct LtiSignUpPrefill {
    #[schema(value_type = Option<String>)]
    pub first_name: Option<OutboundSecret>,
    #[schema(value_type = Option<String>)]
    pub last_name: Option<OutboundSecret>,
    #[schema(value_type = Option<String>)]
    pub email: Option<OutboundSecret>,
    pub platform_name: Option<String>,
}

/// A full name alone is not split: which part is the family name is a guess.
pub fn sign_up_prefill(launch: PendingLaunch) -> LtiSignUpPrefill {
    LtiSignUpPrefill {
        first_name: non_blank(expose_option(&launch.identity.given_name)),
        last_name: non_blank(expose_option(&launch.identity.family_name)),
        email: non_blank(expose_option(&launch.identity.email)),
        platform_name: Some(launch.platform_name),
    }
}

/// The step for a launch of someone who is not signed in.
pub async fn before_sign_in(
    pool: &PgPool,
    store: &LtiStateStore,
    ticket: &LaunchTicket,
) -> LtiResult<LtiContinueStep> {
    let Some(launch) = store.peek_pending_launch(ticket).await? else {
        return Ok(LtiContinueStep::SignIn { reading: None });
    };
    let mut conn = pool.acquire().await?;
    if launch.sub.is_some() {
        return Ok(LtiContinueStep::SignIn {
            reading: reading(&mut conn, &launch, None).await?,
        });
    }
    let step = without_user(&mut conn, &launch, None).await?;
    drop(conn);
    spend_if_ended(store, ticket, &step).await;
    Ok(step)
}

/// Called last, so that a failure before leaves the launch to try again.
async fn spend_if_ended(store: &LtiStateStore, ticket: &LaunchTicket, step: &LtiContinueStep) {
    if step.ends_launch()
        && let Err(error) = store.take_pending_launch(ticket).await
    {
        error!("Deleting a continued LTI launch failed: {error:?}");
    }
}

/// The step for a launch without a platform user. Signing in would not help.
async fn without_user(
    conn: &mut PgConnection,
    launch: &PendingLaunch,
    user_id: Option<Uuid>,
) -> LtiResult<LtiContinueStep> {
    match reading(conn, launch, user_id).await? {
        Some(reading) => Ok(LtiContinueStep::ReadOnly {
            reading,
            is_preview_user: is_preview_user(launch),
        }),
        None => refuse_anonymous(conn, launch, user_id).await,
    }
}

/// Where the launch's content can be read without connecting an account. `None` if it is not in a course
/// that the visitor may read anyway. Records nothing.
async fn reading(
    conn: &mut PgConnection,
    launch: &PendingLaunch,
    user_id: Option<Uuid>,
) -> LtiResult<Option<LtiReading>> {
    let LaunchContent::Open { target, .. } = launch.content else {
        return Ok(None);
    };
    let found: LtiResult<_> = async {
        let registration = linking::active_platform(conn, launch.registration_id).await?;
        let locale = launch.locale.as_deref();
        let opened =
            targets::resolve(conn, target, launch.registration_id, user_id, locale).await?;
        Ok((opened, return_link(launch, &registration)))
    }
    .await;
    let (opened, return_link) = match found {
        Ok(found) => found,
        Err(error) if error.rejection().is_some() => return Ok(None),
        Err(error) => return Err(error),
    };
    // An exam has no course here.
    let Some(course_id) = opened.course_to_enroll else {
        return Ok(None);
    };
    let may_read = is_allowed(authorize_access_to_course_material(conn, user_id, course_id).await)?;
    Ok(may_read.then(|| LtiReading {
        platform_name: launch.platform_name.clone(),
        path: opened.path,
        return_link,
    }))
}

/// `None` for the picker, which answers the platform itself.
fn return_link(
    launch: &PendingLaunch,
    registration: &LtiPlatformRegistration,
) -> Option<LtiReturnLink> {
    let LaunchContent::Open { return_url, .. } = &launch.content else {
        return None;
    };
    Some(LtiReturnLink {
        platform_name: launch.platform_name.clone(),
        url: ReturnUrl::check(return_url.as_deref()?, registration)?,
    })
}

fn is_preview_user(launch: &PendingLaunch) -> bool {
    LtiClaimedRole::has_test_user(&launch.roles)
}

/// The refusal of a launch that only a user with an account can open.
pub(crate) fn no_user(is_preview_user: bool) -> LtiError {
    LtiErrorCode::InvalidClaims.because(if is_preview_user {
        "a preview user (TestUser role) is never connected"
    } else {
        "no sub"
    })
}

async fn refuse_anonymous(
    conn: &mut PgConnection,
    launch: &PendingLaunch,
    user_id: Option<Uuid>,
) -> LtiResult<LtiContinueStep> {
    let is_preview_user = is_preview_user(launch);
    let error = no_user(is_preview_user);
    Ok(LtiContinueStep::Anonymous {
        platform_name: launch.platform_name.clone(),
        is_preview_user,
        reference_id: record_refusal(conn, launch, user_id, &error).await?,
    })
}

/// The step for a launch of the signed-in user. Without a `ticket`, or if it finds no launch, the launch is
/// refused as expired.
pub async fn proceed(
    pool: &PgPool,
    store: &LtiStateStore,
    ticket: Option<&LaunchTicket>,
    user_id: Uuid,
    is_confirmed: bool,
) -> LtiResult<LtiContinueStep> {
    let launch = match ticket {
        Some(ticket) => store.peek_pending_launch(ticket).await?,
        None => None,
    };
    // After Redis, so that a slow one does not hold database connections.
    let mut conn = pool.acquire().await?;
    let Some((launch, ticket)) = launch.as_ref().zip(ticket) else {
        let error_code = LtiErrorCode::LaunchExpired;
        let error = error_code
            .because("continue page: code unknown, spent, expired or from another browser");
        let log = LaunchLog {
            user_id: Some(user_id),
            ..LaunchLog::new(LtiRole::Tool)
        };
        let reference_id = log.record_refused(&mut conn, &error).await?;
        return Ok(LtiContinueStep::Refused(LtiRefusal::new(
            error_code,
            reference_id,
        )));
    };
    let step = match next_step(&mut conn, store, ticket, launch, user_id, is_confirmed).await {
        Ok(step) => step,
        Err(error) => {
            let Some(error_code) = error.rejection() else {
                return Err(error);
            };
            let reference_id = record_refusal(&mut conn, launch, Some(user_id), &error).await?;
            LtiContinueStep::Refused(LtiRefusal::new(error_code, reference_id))
        }
    };
    drop(conn);
    spend_if_ended(store, ticket, &step).await;
    Ok(step)
}

/// Decides the step for a waiting launch. A rejection refuses the launch.
async fn next_step(
    conn: &mut PgConnection,
    store: &LtiStateStore,
    ticket: &LaunchTicket,
    launch: &PendingLaunch,
    user_id: Uuid,
    is_confirmed: bool,
) -> LtiResult<LtiContinueStep> {
    if launch.sub.is_none() {
        return without_user(conn, launch, Some(user_id)).await;
    }
    let (standing, destination) = open_launch(conn, launch, user_id, is_confirmed).await?;
    let (conflict, reason) = match standing {
        LinkStanding::Linked(_) => {
            return match destination {
                Destination::Content { path, return_link } => Ok(LtiContinueStep::Opened {
                    path: path.into(),
                    return_link,
                }),
                Destination::Picker(settings) => {
                    // Spent first, so that one launch cannot open two pickers.
                    if store.take_pending_launch(ticket).await?.is_none() {
                        return Err(
                            LtiErrorCode::LaunchExpired.because("the picker was already opened")
                        );
                    }
                    let path =
                        deep_linking::start_picking(store, launch, settings, user_id).await?;
                    Ok(LtiContinueStep::Opened {
                        path: path.into(),
                        return_link: None,
                    })
                }
            };
        }
        LinkStanding::Unlinked => {
            return Ok(LtiContinueStep::ConfirmLink {
                parties: link_parties(conn, launch, user_id).await?,
                user_id,
            });
        }
        LinkStanding::SubLinkedElsewhere => (
            LtiLinkConflict::PlatformUserLinked,
            "the platform's user is linked to another account",
        ),
        LinkStanding::UserLinkedElsewhere => (
            LtiLinkConflict::AccountLinked,
            "the account is linked to another platform user",
        ),
    };
    let error = LtiErrorCode::AccountConflict.because(reason);
    Ok(LtiContinueStep::AccountConflict {
        conflict,
        parties: link_parties(conn, launch, user_id).await?,
        reference_id: record_refusal(conn, launch, Some(user_id), &error).await?,
    })
}

/// Where a launch goes once the account is linked.
enum Destination<'a> {
    Content {
        path: String,
        return_link: Option<LtiReturnLink>,
    },
    Picker(&'a DeepLinkingSettings),
}

/// Opens the launch if the account may. The platform and the target are checked first, so that a launch that
/// opens nothing links nothing.
async fn open_launch<'a>(
    conn: &mut PgConnection,
    launch: &'a PendingLaunch,
    user_id: Uuid,
    is_confirmed: bool,
) -> LtiResult<(LinkStanding, Destination<'a>)> {
    let registration = linking::active_platform(conn, launch.registration_id).await?;
    let mut tx = conn.begin().await?;
    let (destination, course_to_enroll) = match &launch.content {
        LaunchContent::Open { target, .. } => {
            let locale = launch.locale.as_deref();
            let user_id = Some(user_id);
            let opened =
                targets::resolve(&mut tx, *target, registration.id, user_id, locale).await?;
            let destination = Destination::Content {
                path: opened.path,
                return_link: return_link(launch, &registration),
            };
            (destination, opened.course_to_enroll)
        }
        LaunchContent::Pick(settings) => (Destination::Picker(settings), None),
    };
    let standing = linking::open(&mut tx, launch, user_id, is_confirmed).await?;
    if let (LinkStanding::Linked(link), Some(course_id)) = (&standing, course_to_enroll) {
        targets::in_course::grant_access(&mut tx, link, course_id).await?;
        if let Err(error) = targets::in_course::enroll(&mut tx, link, course_id).await {
            // The course settings dialog enrolls them instead.
            error!(%course_id, "Enrolling from an LTI launch failed: {error:?}");
        }
    }
    tx.commit().await?;
    Ok((standing, destination))
}

/// Logs why the continue page refused a launch that the launch endpoint had accepted.
async fn record_refusal(
    conn: &mut PgConnection,
    launch: &PendingLaunch,
    user_id: Option<Uuid>,
    error: &LtiError,
) -> LtiResult<Uuid> {
    let code = error.rejection().unwrap_or(LtiErrorCode::InternalError);
    let reason = error.detail().unwrap_or("refused");
    let detail = format!("continue page, launch {}: {reason}", launch.launch_id);
    let log = LaunchLog {
        registration_id: Some(launch.registration_id),
        deployment_id: Some(launch.deployment_id),
        message_type: Some(launch.content.message_type()),
        target: launch.content.target(),
        user_id,
        ..LaunchLog::new(LtiRole::Tool)
    };
    log.record_refused(conn, &code.because(detail)).await
}

async fn link_parties(
    conn: &mut PgConnection,
    launch: &PendingLaunch,
    user_id: Uuid,
) -> LtiResult<LtiLinkParties> {
    let account = models::user_details::get_user_details_by_user_id(conn, user_id).await?;
    let platform_user_name = display_name(&launch.identity);
    let platform_user_email = match platform_user_name {
        Some(_) => None,
        None => non_blank(expose_option(&launch.identity.email)),
    };
    Ok(LtiLinkParties {
        platform_name: launch.platform_name.clone(),
        platform_user_name,
        platform_user_email,
        account_email: account.email.into(),
    })
}

fn display_name(identity: &ClaimedIdentity) -> Option<OutboundSecret> {
    let parts = [&identity.given_name, &identity.family_name]
        .into_iter()
        .filter_map(|part| Some(expose_option(part)?.trim()))
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>();
    non_blank(expose_option(&identity.name)).or_else(|| non_blank(Some(&parts.join(" "))))
}

fn non_blank(claim: Option<&str>) -> Option<OutboundSecret> {
    claim
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(|text| text.to_string().into())
}

#[cfg(test)]
mod tests {
    use secrecy::ExposeSecret;

    use super::*;

    #[test]
    fn a_name_is_put_together_when_the_platform_sends_only_parts() {
        let identity = |name: Option<&str>, given: Option<&str>, family: Option<&str>| {
            let shown = display_name(&ClaimedIdentity {
                name: name.map(Into::into),
                given_name: given.map(Into::into),
                family_name: family.map(Into::into),
                email: Some("maija@example.com".into()),
            });
            shown.map(|name| name.expose_secret().to_string())
        };
        assert_eq!(
            identity(Some(" "), Some("Maija"), Some("Mallikas")).as_deref(),
            Some("Maija Mallikas")
        );
        assert_eq!(
            identity(Some("M"), Some("Maija"), None).as_deref(),
            Some("M")
        );
        assert_eq!(identity(None, None, None), None);
    }
}
