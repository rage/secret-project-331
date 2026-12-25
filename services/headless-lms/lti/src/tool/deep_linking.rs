//! A platform's request for content, and the signed answer.
//!
//! The launch goes through the continue page to [`start_picking`], which binds it to the linked account.
//! Every request of the picker page keeps that code from expiring, and the choice spends it. The choice
//! becomes a [`Submission`] under a code of its own, which the window the platform opened exchanges for the
//! signed response.

use std::collections::BTreeMap;
use std::time::Duration;

use chrono::{TimeDelta, Utc};
use headless_lms_models::error::TryToOptional;
use headless_lms_models::library::oauth::generate_access_token;
use headless_lms_models::lti::lti_platform_registrations::{
    LtiPlatformRegistration, PlatformEndpoints,
};
use headless_lms_models::lti::{lti_platform_deployments, lti_user_links};
use secrecy::{ExposeSecret, SecretString};
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use url::Url;
use uuid::Uuid;

use crate::LtiTarget;
use crate::error::LtiResult;
use crate::keys::LtiSigner;
use crate::protocol::claims::{Audience, JwtClaims, LTI_VERSION};
use crate::protocol::deep_linking::{
    ContentItem, DeepLinkingResponseClaims, DeepLinkingSettings, ItemLineItem, ItemWindow,
    LTI_RESOURCE_LINK, LtiResourceLinkItem,
};
use crate::protocol::error_code::LtiErrorCode;
use crate::protocol::external_id::ExternalId;
use crate::protocol::message_type::LtiMessageType;
use crate::state::{LtiStateStore, PendingLaunch, Stored};
use crate::tool::launch::AcceptedLaunch;
use crate::tool::linking::{active_platform, url_on_platform};

/// Must match `ltiDeepLinkRoute` of the frontend.
const PICKER_PAGE: &str = "/lti/deep-link";
const RESPONSE_LIFETIME: TimeDelta = TimeDelta::minutes(5);
const WINDOW_TARGET: &str = "window";
// Platforms commonly refuse a bigger column or longer title, some without telling anyone.
const MAX_COLUMN_POINTS: f64 = 100.0;
const MAX_TITLE_CHARS: usize = 255;

/// A picker opened by an account. Holds no name or email.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Picking {
    /// The `lti_launches` row.
    pub launch_id: Uuid,
    /// The linked account, the only one that can use the picker.
    pub user_id: Uuid,
    pub sub: ExternalId,
    pub registration_id: Uuid,
    /// The `lti_platform_deployments` row.
    pub deployment_id: Uuid,
    pub settings: DeepLinkingSettings,
    /// See [`PendingLaunch::from_frame`].
    pub from_frame: bool,
}

impl Stored for Picking {
    const KIND: &'static str = "tool:picking";
    /// Starts anew with every request of the picker page.
    const TTL: Duration = Duration::from_secs(60 * 60);
}

impl Picking {
    /// Whether the platform takes more than one item. It does not unless it says so.
    pub fn accepts_multiple(&self) -> bool {
        self.settings.accept_multiple == Some(true)
    }
}

/// One thing the teacher picked.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PickedItem {
    pub target: LtiTarget,
    pub title: String,
    /// The most points, if scores are sent for the target.
    pub score_maximum: Option<f64>,
}

/// What the teacher picked, waiting to be signed. Whoever has its code can exchange it once for the
/// response.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Submission {
    pub picking: Picking,
    pub items: Vec<PickedItem>,
}

impl Stored for Submission {
    const KIND: &'static str = "tool:submission";
    /// Only covers the way from the picker's window to the platform's.
    const TTL: Duration = Duration::from_secs(2 * 60);
}

/// Refuses a request that this app cannot answer.
pub(crate) fn check_request(
    registration: &LtiPlatformRegistration,
    settings: &DeepLinkingSettings,
) -> LtiResult<()> {
    if !accepts_links(settings) {
        return Err(
            LtiErrorCode::InvalidClaims.because("accept_types does not have ltiResourceLink")
        );
    }
    return_url(registration, settings).map_err(|code| {
        code.because("deep_link_return_url is not on the site of the issuer, the authentication URL or another allowed address")
    })?;
    Ok(())
}

/// Whether the platform takes the only kind of content that this app offers.
fn accepts_links(settings: &DeepLinkingSettings) -> bool {
    settings
        .accept_types
        .iter()
        .any(|kind| kind == LTI_RESOURCE_LINK)
}

/// Where the response goes. It must be on the platform itself, as the admin registered it.
pub(crate) fn return_url(
    registration: &LtiPlatformRegistration,
    settings: &DeepLinkingSettings,
) -> Result<Url, LtiErrorCode> {
    url_on_platform(&settings.deep_link_return_url, registration).ok_or(LtiErrorCode::InvalidClaims)
}

/// Opens the picker and returns its page, whose address holds a one-time code. Checks no account: call it
/// after [`open`](super::linking::open) said `Linked`.
pub(crate) async fn start_picking(
    store: &LtiStateStore,
    launch: &PendingLaunch,
    settings: &DeepLinkingSettings,
    user_id: Uuid,
) -> LtiResult<SecretString> {
    let picking = Picking {
        launch_id: launch.launch_id,
        user_id,
        sub: launch.sub.clone().ok_or(LtiErrorCode::InvalidClaims)?,
        registration_id: launch.registration_id,
        deployment_id: launch.deployment_id,
        settings: settings.clone(),
        from_frame: launch.from_frame,
    };
    let code = store.put(&picking).await?;
    Ok(format!("{PICKER_PAGE}?code={}", code.expose_secret()).into())
}

/// The open picker of a code. Refuses one of another account.
pub async fn read_picking(
    store: &LtiStateStore,
    code: &SecretString,
    user_id: Uuid,
) -> LtiResult<Picking> {
    own_picking(store.renew(code).await?, user_id)
}

/// As [`read_picking`], and spends the code, so that one choice goes to the platform.
pub async fn take_picking(
    store: &LtiStateStore,
    code: &SecretString,
    user_id: Uuid,
) -> LtiResult<Picking> {
    own_picking(store.take(code).await?, user_id)
}

fn own_picking(stored: Option<Picking>, user_id: Uuid) -> LtiResult<Picking> {
    stored
        .filter(|picking| picking.user_id == user_id)
        .ok_or_else(|| LtiErrorCode::LaunchExpired.into())
}

/// The platform of an open picker. Checked on every request, because the platform may have been
/// deactivated or the account unlinked since the launch.
pub async fn platform_of(
    conn: &mut PgConnection,
    picking: &Picking,
) -> LtiResult<LtiPlatformRegistration> {
    let registration = active_platform(conn, picking.registration_id).await?;
    let sub = picking.sub.to_secret();
    let link = lti_user_links::get_by_registration_and_sub(conn, registration.id, &sub).await?;
    if link.is_none_or(|link| link.user_id != picking.user_id) {
        return Err(LtiErrorCode::AccountConflict.into());
    }
    Ok(registration)
}

/// Spends the code of a choice.
pub async fn take_submission(store: &LtiStateStore, code: &SecretString) -> LtiResult<Submission> {
    let submission = store.take(code).await?;
    submission.ok_or_else(|| {
        LtiErrorCode::LaunchExpired.because("deep linking: the code of the choice is not usable")
    })
}

/// A signed response and where to post it.
#[derive(Debug)]
pub struct SignedResponse {
    pub return_url: Url,
    pub jwt: SecretString,
}

/// The answer to a request that was refused before anyone could pick: it holds no content and takes the
/// teacher back to the platform, which can show why.
pub struct DeclinedRequest {
    return_url: Url,
    claims: DeepLinkingResponseClaims,
}

impl DeclinedRequest {
    /// Prepares the answer to a launch that may be refused. `None` if the launch does not ask for content,
    /// or gives no address on the platform to go back to, or if a page in the platform's frame waits: that
    /// one only passes on the code of a choice.
    pub fn of(accepted: &AcceptedLaunch) -> Option<Self> {
        let AcceptedLaunch {
            registration,
            launch,
            from_frame,
            ..
        } = accepted;
        let settings = launch.deep_linking_settings.as_ref()?;
        if *from_frame || launch.message_type != LtiMessageType::DeepLinkingRequest {
            return None;
        }
        let reason = if accepts_links(settings) {
            "The platform did not say who you are, so content cannot be selected."
        } else {
            "This tool can only add links to its content, and links cannot be added here."
        };
        Some(Self {
            return_url: return_url(registration, settings).ok()?,
            claims: DeepLinkingResponseClaims {
                errormsg: Some(reason.to_string()),
                ..response_claims(
                    registration.endpoints().ok()?,
                    launch.deployment_id.clone(),
                    settings,
                    Vec::new(),
                )
            },
        })
    }

    /// Signs the answer for the platform.
    pub fn sign(&self, signer: &LtiSigner) -> LtiResult<SignedResponse> {
        Ok(SignedResponse {
            return_url: self.return_url.clone(),
            jwt: signer.sign(&self.claims)?,
        })
    }
}

/// Signs the choice for the platform.
pub async fn sign_response(
    conn: &mut PgConnection,
    signer: &LtiSigner,
    submission: &Submission,
) -> LtiResult<SignedResponse> {
    let picking = &submission.picking;
    let registration = platform_of(conn, picking).await?;
    let return_url = return_url(&registration, &picking.settings)?;
    let deployment = lti_platform_deployments::get_by_id(conn, picking.deployment_id)
        .await
        .optional()?
        .ok_or(LtiErrorCode::UnknownDeployment)?;
    let content_items = submission
        .items
        .iter()
        .map(|item| content_item(&picking.settings, item))
        .collect();
    let claims = response_claims(
        registration.endpoints()?,
        deployment.deployment_id,
        &picking.settings,
        content_items,
    );
    Ok(SignedResponse {
        return_url,
        jwt: signer.sign(&claims)?,
    })
}

fn response_claims(
    endpoints: PlatformEndpoints,
    deployment_id: String,
    settings: &DeepLinkingSettings,
    content_items: Vec<ContentItem>,
) -> DeepLinkingResponseClaims {
    let now = Utc::now();
    DeepLinkingResponseClaims {
        jwt: JwtClaims {
            iss: endpoints.client_id,
            aud: Audience::One(endpoints.issuer),
            azp: None,
            exp: (now + RESPONSE_LIFETIME).timestamp(),
            iat: JwtClaims::issued_at(now),
            nonce: Some(generate_access_token()),
        },
        message_type: LtiMessageType::DeepLinkingResponse,
        version: LTI_VERSION.to_string(),
        deployment_id,
        data: settings.data.clone(),
        content_items,
        msg: None,
        log: None,
        errormsg: None,
        errorlog: None,
    }
}

/// Has no `url`, so the platform uses the launch URL it has. Given one, some platforms look for a tool by
/// that URL instead of using the one the picker was opened from.
fn content_item(settings: &DeepLinkingSettings, item: &PickedItem) -> ContentItem {
    let can_open_window = settings
        .accept_presentation_document_targets
        .iter()
        .any(|target| target == WINDOW_TARGET);
    let line_item = item
        .score_maximum
        .filter(|_| settings.accept_lineitem != Some(false))
        .map(|score_maximum| ItemLineItem {
            label: None,
            // Scores carry their own maximum, so the platform scales them to the column.
            score_maximum: score_maximum.min(MAX_COLUMN_POINTS),
            resource_id: None,
            tag: None,
            grades_released: None,
        });
    ContentItem::LtiResourceLink(Box::new(LtiResourceLinkItem {
        title: Some(item.title.chars().take(MAX_TITLE_CHARS).collect()),
        custom: BTreeMap::from([(
            LtiTarget::CUSTOM_PARAMETER.to_string(),
            item.target.to_string(),
        )]),
        // Our pages cannot be framed.
        window: can_open_window.then(|| ItemWindow {
            target_name: Some("_blank".to_string()),
            ..Default::default()
        }),
        line_item,
        ..Default::default()
    }))
}

#[cfg(test)]
#[path = "deep_linking/tests.rs"]
mod tests;
