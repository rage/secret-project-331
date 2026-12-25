//! Deep linking requests and returned content.
//!
//! A request is a launch ([`super::launch::LaunchPurpose::DeepLinking`]) with a one-time code as
//! its `data` value. The tool sends it back with the content the teacher picked, and [`receive`]
//! turns that into resource links. `data` works once and only for the same teacher, course and tool.

use std::time::Duration;

use chrono::Utc;
use headless_lms_base::config::ApplicationConfiguration;
use headless_lms_models::courses;
use headless_lms_models::error::TryToOptional;
use headless_lms_models::lti::lti_tool_registrations::{self, LtiToolRegistration};
use headless_lms_models::lti::lti_tool_resource_links::{
    self, LtiToolPlacement, LtiToolResourceLink, LtiToolResourceLinkSettings,
};
use headless_lms_utils::strings::{non_empty_trimmed, non_empty_trimmed_owned};
use secrecy::{ExposeSecret, SecretString};
use serde::{Deserialize, Serialize};
use sqlx::{Connection, PgConnection, PgPool};
use uuid::Uuid;

use super::launch::{check_tool, log_by};
use super::links;
use super::registration::is_writable;
use super::urls;
use crate::audit::{LaunchLog, RefusedLaunch};
use crate::error::LtiResult;
use crate::keys::JwksClient;
use crate::protocol::claims::LTI_VERSION;
use crate::protocol::deep_linking::{
    DeepLinkingResponseClaims, DeepLinkingSettings, LTI_RESOURCE_LINK, ReceivedItem,
};
use crate::protocol::error_code::LtiErrorCode;
use crate::protocol::external_id::ExternalId;
use crate::protocol::message_type::LtiMessageType;
use crate::protocol::validation::{VerifiedPayload, check_audience, check_times};
use crate::state::{LtiStateStore, Stored};

/// The most items one response may have, each of which becomes a block.
const MAX_ITEMS: usize = 50;
/// Longer titles are cut. The same length as for the names of tools that register themselves.
const MAX_TITLE_CHARS: usize = 255;
/// The longest message from the tool that is shown to the teacher.
const MAX_MESSAGE_CHARS: usize = 500;

/// Where a tool posts the picked content.
pub fn return_url(app_conf: &ApplicationConfiguration) -> String {
    app_conf.public_url("/api/v0/lti/platform/deep-link/return")
}

/// Opens the tool's content picker. The page that uses it adds `placement` and `accept_multiple`.
pub fn request_url(
    app_conf: &ApplicationConfiguration,
    tool_registration_id: Uuid,
    course_id: Uuid,
) -> String {
    app_conf.public_url(&format!(
        "/api/v0/lti/platform/launch/deep-link/{tool_registration_id}?course_id={course_id}"
    ))
}

/// What a teacher asked a tool for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContentRequest {
    pub tool_registration_id: Uuid,
    pub course_id: Uuid,
    pub placement: LtiToolPlacement,
    /// Whether the tool may return more than one item.
    pub accept_multiple: bool,
    /// An existing link to point at what the teacher picks. It keeps its id. `None` makes new links.
    pub link_id: Option<Uuid>,
}

/// What the `data` value of a request stands for, kept while the teacher picks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct PickingRecord {
    pub(super) user_id: Uuid,
    pub(super) request: ContentRequest,
}

impl Stored for PickingRecord {
    const KIND: &'static str = "platform:picking";
    /// How long the teacher can take to pick content.
    const TTL: Duration = Duration::from_secs(12 * 60 * 60);
}

/// The settings claim of a request. `data` is the code of its [`PickingRecord`].
pub(super) fn request_settings(
    app_conf: &ApplicationConfiguration,
    request: ContentRequest,
    data: SecretString,
) -> DeepLinkingSettings {
    DeepLinkingSettings {
        deep_link_return_url: return_url(app_conf),
        accept_types: vec![LTI_RESOURCE_LINK.to_string()],
        accept_presentation_document_targets: vec!["iframe".to_string(), "window".to_string()],
        accept_multiple: Some(request.accept_multiple),
        accept_lineitem: Some(false),
        data: Some(data),
    }
}

/// What the editor gets.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ReturnedContent {
    /// The new or changed resource links in the tool's order. Empty if the teacher picked nothing.
    pub link_ids: Vec<Uuid>,
    /// The tool's message to the teacher, as plain text.
    pub message: Option<String>,
}

/// Checks a tool's response, and creates a link for each item in it, all of them or none, or gives the
/// one item to the request's link. Uses up `data` only when everything else has passed, and holds no
/// database connection while the tool's keys are fetched.
pub async fn receive(
    pool: &PgPool,
    jwks_client: &JwksClient,
    store: &LtiStateStore,
    app_conf: &ApplicationConfiguration,
    session_user_id: Option<Uuid>,
    token: &SecretString,
) -> LtiResult<Result<ReturnedContent, RefusedLaunch>> {
    let mut log = log_by(session_user_id);
    log.message_type = Some(LtiMessageType::DeepLinkingResponse);
    let content = try_receive(pool, jwks_client, store, app_conf, token, &mut log).await;
    match content {
        Ok(content) => Ok(Ok(content)),
        Err(error) => {
            let mut conn = pool.acquire().await?;
            Ok(Err(log.refuse(&mut conn, &error).await))
        }
    }
}

async fn try_receive(
    pool: &PgPool,
    jwks_client: &JwksClient,
    store: &LtiStateStore,
    app_conf: &ApplicationConfiguration,
    token: &SecretString,
    log: &mut LaunchLog,
) -> LtiResult<ReturnedContent> {
    let user_id = log.user_id.ok_or_else(|| {
        LtiErrorCode::NotSignedIn
            .because("no signed-in user, also after posting the response again")
    })?;
    let client_id = claimed_issuer(token)?;
    let tool = {
        let mut conn = pool.acquire().await?;
        lti_tool_registrations::get_by_client_id(&mut conn, &client_id).await?
    };
    let tool = check_tool(tool, log)?;
    let payload = jwks_client.verify(&(&tool).into(), token).await?;
    let now = Utc::now().timestamp();
    let (claims, nonce) = check_response(&payload, &tool.client_id, &urls::issuer(app_conf), now)?;
    let data = claims.data.unwrap_or_default();
    let unknown_data = || {
        LtiErrorCode::InvalidDeepLinkingData.because("data is missing, unknown, used or expired")
    };
    let PickingRecord {
        user_id: picking_user_id,
        request,
    } = store.peek(&data).await?.ok_or_else(unknown_data)?;
    if request.tool_registration_id != tool.id {
        return Err(LtiErrorCode::InvalidDeepLinkingData.because("data was given to another tool"));
    }
    if claims.deployment_id != urls::deployment_id(&tool) {
        return Err(LtiErrorCode::UnknownDeployment
            .because("the deployment is not the one the request was sent with"));
    }

    if picking_user_id != user_id {
        return Err(
            LtiErrorCode::LoginHintMismatch.because("the request was started by another user")
        );
    }
    let mut conn = pool.acquire().await?;
    let replaced = check_request(&mut conn, user_id, request).await?;
    let limit = if request.accept_multiple {
        MAX_ITEMS
    } else {
        1
    };
    let count = claims.content_items.len();
    if count > limit {
        return Err(
            LtiErrorCode::TooManyItems.because(format!("{count} items, at most {limit} accepted"))
        );
    }
    let items = claims
        .content_items
        .into_iter()
        .map(|item| link_from_item(item, &tool, replaced.as_ref()))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|detail| LtiErrorCode::InvalidClaims.because(detail))?;

    let mut tx = conn.begin().await?;
    let mut link_ids = Vec::with_capacity(items.len());
    for settings in items {
        let link = match &replaced {
            Some(link) => {
                lti_tool_resource_links::update_settings(&mut tx, link.id, &settings).await?
            }
            None => links::create(
                &mut tx,
                request.course_id,
                tool.id,
                request.placement,
                settings,
            )
            .await?
            .ok_or(LtiErrorCode::ToolNotAvailable)?,
        };
        link_ids.push(link.id);
    }
    log.record_accepted(&mut tx).await?;
    // Last, so that a refused response leaves `data` usable. A failure undoes the links, so that a
    // repeated or simultaneous response changes nothing.
    store
        .claim_nonce(tool.id, &nonce)
        .await?
        .first_or(LtiErrorCode::NonceReplayed)?;
    let taken: Option<PickingRecord> = store.take(&data).await?;
    taken.ok_or_else(unknown_data)?;
    tx.commit().await?;
    Ok(ReturnedContent {
        link_ids,
        message: [claims.errormsg, claims.msg]
            .into_iter()
            .flatten()
            .find_map(shown_message),
    })
}

/// Refuses the request unless the user may edit the course and the tool is available in it. Returns the
/// link to change, if any. Used when the request is sent and when the response arrives.
pub(super) async fn check_request(
    conn: &mut PgConnection,
    user_id: Uuid,
    request: ContentRequest,
) -> LtiResult<Option<LtiToolResourceLink>> {
    let course = courses::get_course(conn, request.course_id)
        .await
        .optional()?;
    if course.is_none() || !links::can_edit_course(conn, user_id, request.course_id).await? {
        return Err(LtiErrorCode::TargetNotFound
            .because(format!("the user cannot edit course {}", request.course_id)));
    }
    if !links::is_tool_available(conn, request.course_id, request.tool_registration_id).await? {
        return Err(LtiErrorCode::ToolNotAvailable.because(format!(
            "the tool is not available in course {}",
            request.course_id
        )));
    }
    let Some(link_id) = request.link_id else {
        return Ok(None);
    };
    let link = lti_tool_resource_links::get_by_id(conn, link_id)
        .await
        .optional()?
        .filter(|link| {
            link.course_id == request.course_id
                && link.lti_tool_registration_id == request.tool_registration_id
        });
    if link.is_none() {
        return Err(LtiErrorCode::TargetNotFound.because(format!(
            "link {link_id} is not one of the tool's in the course"
        )));
    }
    Ok(link)
}

/// The `iss` of a response whose signature is not checked yet, for finding the keys.
fn claimed_issuer(token: &SecretString) -> Result<ExternalId, LtiErrorCode> {
    #[derive(Deserialize)]
    struct Unverified {
        iss: String,
    }
    let claims: Unverified = jsonwebtoken::dangerous::insecure_decode_claims(token.expose_secret())
        .map_err(|_| LtiErrorCode::MalformedToken)?;
    ExternalId::try_from(claims.iss).map_err(|_| LtiErrorCode::UnknownRegistration)
}

/// Checks everything in a verified payload that does not depend on the request. Also returns the
/// nonce, whose single use the caller checks.
fn check_response(
    payload: &VerifiedPayload,
    client_id: &str,
    issuer: &str,
    now: i64,
) -> Result<(DeepLinkingResponseClaims<ReceivedItem>, String), LtiErrorCode> {
    let claims: DeepLinkingResponseClaims<ReceivedItem> = payload.claims()?;
    if claims.jwt.iss != client_id {
        return Err(LtiErrorCode::WrongIssuer);
    }
    check_audience(&claims.jwt, issuer)?;
    check_times(&claims.jwt, now)?;
    if claims.version != LTI_VERSION {
        return Err(LtiErrorCode::UnsupportedVersion);
    }
    if claims.message_type != LtiMessageType::DeepLinkingResponse {
        return Err(LtiErrorCode::UnsupportedMessageType);
    }
    let nonce = claims.jwt.nonce.clone().filter(|nonce| !nonce.is_empty());
    Ok((claims, nonce.ok_or(LtiErrorCode::NonceMismatch)?))
}

/// The link an item describes. What it leaves open stays as in the link it replaces. The error is for
/// the launch log.
fn link_from_item(
    item: ReceivedItem,
    tool: &LtiToolRegistration,
    replaced: Option<&LtiToolResourceLink>,
) -> Result<LtiToolResourceLinkSettings, String> {
    if item.item_type != LTI_RESOURCE_LINK {
        return Err(format!("an item is not an {LTI_RESOURCE_LINK}"));
    }
    let settings = LtiToolResourceLinkSettings {
        opens_in_new_window: match (item.window, item.iframe) {
            (None, None) => replaced.is_some_and(|link| link.opens_in_new_window),
            (window, iframe) => window.is_some() && iframe.is_none(),
        },
        // Titles are optional in the specification but not here.
        title: non_empty_trimmed_owned(item.title).map_or_else(
            || replaced.map_or(&tool.name, |link| &link.title).clone(),
            |title| title.chars().take(MAX_TITLE_CHARS).collect(),
        ),
        description: non_empty_trimmed_owned(item.text)
            .or_else(|| replaced.and_then(|link| link.description.clone())),
        target_link_uri: non_empty_trimmed_owned(item.url),
        custom_parameters: item.custom,
    };
    // Postgres cannot store NUL and would answer with an error.
    let has_nul = [
        Some(&settings.title),
        settings.description.as_ref(),
        settings.target_link_uri.as_ref(),
    ]
    .into_iter()
    .flatten()
    .any(|text| text.contains('\0'));
    if has_nul {
        return Err("an item contains a NUL character".to_string());
    }
    if !settings.custom_parameters.iter().all(is_writable) {
        return Err("a custom parameter does not fit on a line as name=value".to_string());
    }
    links::validate_link(&settings.title, settings.target_link_uri.as_deref(), tool)?;
    Ok(settings)
}

fn shown_message(text: String) -> Option<String> {
    non_empty_trimmed(&text).map(|text| text.chars().take(MAX_MESSAGE_CHARS).collect())
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use serde_json::{Value, json};

    use super::*;

    const NOW: i64 = 1_800_000_000;
    const ISSUER: &str = "https://lms.example.com";
    const MESSAGE_TYPE: &str = "https://purl.imsglobal.org/spec/lti/claim/message_type";
    const VERSION: &str = "https://purl.imsglobal.org/spec/lti/claim/version";
    const DEPLOYMENT_ID: &str = "https://purl.imsglobal.org/spec/lti/claim/deployment_id";
    const ITEMS: &str = "https://purl.imsglobal.org/spec/lti-dl/claim/content_items";

    /// The result with one claim replaced, or removed when `value` is null.
    fn check(claim: &str, value: Value) -> Result<String, LtiErrorCode> {
        let mut payload = json!({
            "iss": "tool", "aud": ISSUER, "iat": NOW, "exp": NOW + 60, "nonce": "n",
            MESSAGE_TYPE: "LtiDeepLinkingResponse", VERSION: "1.3.0", DEPLOYMENT_ID: "1",
        });
        if value.is_null() {
            payload.as_object_mut().unwrap().remove(claim);
        } else {
            payload[claim] = value;
        }
        check_response(&VerifiedPayload::unsigned(payload), "tool", ISSUER, NOW)
            .map(|(_, nonce)| nonce)
    }

    #[test]
    fn a_response_is_refused_with_one_wrong_claim() {
        assert_eq!(check("aud", json!([ISSUER])), Ok("n".to_string()));
        for (claim, value, code) in [
            ("iss", json!("other"), LtiErrorCode::WrongIssuer),
            ("aud", json!("tool"), LtiErrorCode::WrongAudience),
            (
                "aud",
                json!([ISSUER, "https://other.example.com"]),
                LtiErrorCode::WrongAudience,
            ),
            ("exp", json!(NOW - 60), LtiErrorCode::TokenExpired),
            ("exp", Value::Null, LtiErrorCode::InvalidClaims),
            ("iat", json!(NOW + 61), LtiErrorCode::ClockSkew),
            ("iat", json!(NOW - 3601), LtiErrorCode::ClockSkew),
            ("iat", Value::Null, LtiErrorCode::InvalidClaims),
            ("nonce", json!(""), LtiErrorCode::NonceMismatch),
            ("nonce", Value::Null, LtiErrorCode::NonceMismatch),
            (VERSION, json!("1.1"), LtiErrorCode::UnsupportedVersion),
            (
                MESSAGE_TYPE,
                json!("LtiResourceLinkRequest"),
                LtiErrorCode::UnsupportedMessageType,
            ),
            (DEPLOYMENT_ID, Value::Null, LtiErrorCode::InvalidClaims),
            (ITEMS, json!("x"), LtiErrorCode::InvalidClaims),
        ] {
            assert_eq!(check(claim, value.clone()), Err(code), "{claim} {value}");
        }
    }

    fn read(item: Value) -> Result<LtiToolResourceLinkSettings, String> {
        let item = serde_json::from_value(item).unwrap();
        link_from_item(item, &super::super::claims::test_tool(), None)
    }

    #[test]
    fn an_item_becomes_link_settings() {
        assert_eq!(
            read(json!({
                "type": "ltiResourceLink",
                "url": "https://tool.example.com/a",
                "title": " Simulation ",
                "text": "<b>x</b>",
                "custom": { "level": 2 },
                "window": {},
            })),
            Ok(LtiToolResourceLinkSettings {
                title: "Simulation".to_string(),
                description: Some("<b>x</b>".to_string()),
                target_link_uri: Some("https://tool.example.com/a".to_string()),
                custom_parameters: [("level".to_string(), "2".to_string())].into(),
                opens_in_new_window: true,
            })
        );
        assert_eq!(
            read(json!({ "type": "ltiResourceLink", "window": {}, "iframe": {} })),
            Ok(LtiToolResourceLinkSettings {
                title: super::super::claims::test_tool().name,
                description: None,
                target_link_uri: None,
                custom_parameters: BTreeMap::new(),
                opens_in_new_window: false,
            })
        );
    }

    #[test]
    fn a_bad_item_is_refused() {
        for bad in [
            json!({ "type": "html", "html": "<b>x</b>" }),
            json!({ "type": "ltiResourceLink", "url": "javascript:alert(1)" }),
            json!({ "type": "ltiResourceLink", "url": "https://user:pw@tool.example.com/" }),
            json!({ "type": "ltiResourceLink", "url": "https://elsewhere.example.com/" }),
            json!({ "type": "ltiResourceLink", "title": "a\0b" }),
            json!({ "type": "ltiResourceLink", "custom": { "a": "\0" } }),
            json!({ "type": "ltiResourceLink", "custom": { "a": "1\nb=2" } }),
            json!({ "type": "ltiResourceLink", "custom": { "a\nb": "1" } }),
            json!({ "type": "ltiResourceLink", "custom": { "a=b": "1" } }),
            json!({ "type": "ltiResourceLink", "custom": { " a": "1" } }),
            json!({ "type": "ltiResourceLink", "custom": { "": "1" } }),
            json!({ "type": "ltiResourceLink", "custom": { "a": "\u{202e}1" } }),
        ] {
            assert!(read(bad.clone()).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_long_title_is_cut() {
        let title = "ä".repeat(MAX_TITLE_CHARS + 1);
        let link = read(json!({ "type": "ltiResourceLink", "title": title }));
        assert_eq!(link.unwrap().title, "ä".repeat(MAX_TITLE_CHARS));
    }

    #[test]
    fn the_message_is_cut() {
        assert_eq!(shown_message(" ".to_string()), None);
        let message = shown_message("ä".repeat(MAX_MESSAGE_CHARS + 1)).unwrap();
        assert_eq!(message.chars().count(), MAX_MESSAGE_CHARS);
    }
}
