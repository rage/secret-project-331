//! Launch records and the auth endpoint's checks.
//!
//! A launch has two steps. [`begin`] stores a record under a random one-time `lti_message_hint` and
//! returns what the browser posts to the tool's login URL. The tool sends the browser to the auth
//! endpoint, where [`authorize`] checks the request, uses up the record and signs the `id_token`.

use std::collections::BTreeMap;
use std::time::Duration;

use chrono::Utc;
use headless_lms_base::config::ApplicationConfiguration;
use headless_lms_base::error::backend_error::BackendError;
use headless_lms_models::error::TryToOptional;
use headless_lms_models::lti::lti_tool_notices::{self, LtiToolNoticeContent};
use headless_lms_models::lti::lti_tool_registrations::{self, LtiToolRegistration};
use headless_lms_models::lti::{
    LtiRegistrationState, LtiRole, lti_tool_resource_link_users, lti_tool_resource_links,
    lti_tool_user_ids,
};
use headless_lms_models::secret::DbSecret;
use headless_lms_models::{courses, organizations};
use headless_lms_utils::course_url::course_page_url;
use headless_lms_utils::secret_string::expose_option;
use secrecy::{ExposeSecret, SecretString};
use serde::{Deserialize, Serialize};
use sqlx::{Connection, PgConnection};
use url::Url;
use uuid::Uuid;

use super::claims::{self, LaunchDetails, LaunchUser};
use super::deep_link::{self, ContentRequest, PickingRecord};
use super::links::{self, PlacedLink};
use super::notice::{self, Notice};
use super::urls;
use crate::audit::{LaunchLog, RefusedLaunch};
use crate::error::{LtiError, LtiErrorType, LtiResult};
use crate::keys::LtiSigner;
use crate::protocol::claims::{LaunchPresentationClaim, ResourceLinkClaim};
use crate::protocol::error_code::LtiErrorCode;
use crate::protocol::external_id::ExternalId;
use crate::protocol::message_type::LtiMessageType;
use crate::protocol::redaction::redacted_claims;
use crate::state::{LtiStateStore, Stored};

/// The page a test launch starts from and returns to.
const TOOLS_PAGE: &str = "/manage/lti/tools";
/// Where the tool is shown, as the presentation claim says it.
const WINDOW: &str = "window";
const IFRAME: &str = "iframe";

/// What the user opens. Holds ids only: both steps read the rows, so a change between them counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LaunchPurpose {
    /// An admin tries out a tool, outside any course.
    Test { tool_registration_id: Uuid },
    /// A learner opens a tool placed on a course page.
    ResourceLink {
        tool_resource_link_id: Uuid,
        page_id: Uuid,
    },
    /// A teacher picks content in a tool.
    DeepLinking(ContentRequest),
    /// A learner opens the tool of an exercise. The exercise decides the link.
    Exercise { exercise_id: Uuid },
}

impl LaunchPurpose {
    /// Whether the launch lets the tool send scores for the user.
    fn counts_as_opening(self) -> bool {
        match self {
            Self::ResourceLink { .. } | Self::Exercise { .. } => true,
            Self::Test { .. } | Self::DeepLinking(_) => false,
        }
    }
}

/// Kept in Redis between the two steps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct LaunchRecord {
    user_id: Uuid,
    purpose: LaunchPurpose,
}

impl Stored for LaunchRecord {
    const KIND: &'static str = "platform:launch";
    /// Covers the redirect to the tool and back.
    const TTL: Duration = Duration::from_secs(10 * 60);
}

/// What a notice's one-time code stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct NoticeRecord {
    user_id: Uuid,
    purpose: LaunchPurpose,
    tool_registration_id: Uuid,
    /// What the page said, which is what the user has seen even if the settings change meanwhile.
    content: LtiToolNoticeContent,
}

impl Stored for NoticeRecord {
    const KIND: &'static str = "platform:notice";
    const TTL: Duration = Duration::from_secs(60 * 60);
}

/// Where the browser goes next.
#[derive(Debug, Clone)]
pub enum LaunchStep {
    /// Our own page, whose button sends `code` to [`continue_after_notice`].
    ShowNotice {
        notice: Notice,
        code: SecretString,
    },
    PostToTool(LoginInitiation),
}

/// What the browser posts to the tool to start the login.
#[derive(Debug, Clone)]
pub struct LoginInitiation {
    pub login_url: Url,
    pub issuer: String,
    /// The user's `sub`, so that the tool never sees the user id.
    pub login_hint: SecretString,
    pub target_link_uri: String,
    /// Finds the launch record, once.
    pub lti_message_hint: SecretString,
    pub client_id: String,
    pub deployment_id: String,
    /// Whether the page around the tool's frame keeps data for the tool, so that it can do without
    /// third-party cookies.
    pub has_parent_storage: bool,
}

impl LoginInitiation {
    /// The form fields of the post to `login_url`, unescaped.
    pub fn fields(&self) -> Vec<(&str, &str)> {
        let mut fields: Vec<(&str, &str)> = vec![
            ("iss", &self.issuer),
            ("login_hint", self.login_hint.expose_secret()),
            ("target_link_uri", &self.target_link_uri),
            ("lti_message_hint", self.lti_message_hint.expose_secret()),
            ("client_id", &self.client_id),
            ("lti_deployment_id", &self.deployment_id),
        ];
        if self.has_parent_storage {
            fields.push(("lti_storage_target", "_parent"));
        }
        fields
    }
}

/// The parameters of a request to the auth endpoint, none of them checked yet.
#[derive(Clone, Default, Deserialize)]
pub struct AuthRequest {
    pub client_id: Option<String>,
    pub redirect_uri: Option<String>,
    pub response_type: Option<String>,
    pub response_mode: Option<String>,
    pub scope: Option<String>,
    pub prompt: Option<String>,
    pub nonce: Option<String>,
    pub login_hint: Option<SecretString>,
    pub lti_message_hint: Option<SecretString>,
    /// The tool's own, for telling its logins apart.
    pub state: Option<SecretString>,
}

impl AuthRequest {
    /// The parameters that were sent, for sending them again.
    pub fn fields(&self) -> Vec<(&str, &str)> {
        [
            ("client_id", self.client_id.as_deref()),
            ("redirect_uri", self.redirect_uri.as_deref()),
            ("response_type", self.response_type.as_deref()),
            ("response_mode", self.response_mode.as_deref()),
            ("scope", self.scope.as_deref()),
            ("prompt", self.prompt.as_deref()),
            ("nonce", self.nonce.as_deref()),
            ("login_hint", expose_option(&self.login_hint)),
            ("lti_message_hint", expose_option(&self.lti_message_hint)),
            ("state", expose_option(&self.state)),
        ]
        .into_iter()
        .filter_map(|(name, value)| Some((name, value?)))
        .collect()
    }
}

/// What the browser posts to the tool to finish the launch.
#[derive(Clone)]
pub struct AuthResponse {
    pub redirect_uri: Url,
    pub id_token: SecretString,
    pub state: Option<SecretString>,
}

impl AuthResponse {
    /// The form fields of the post to `redirect_uri`, unescaped.
    pub fn fields(&self) -> Vec<(&str, &str)> {
        let mut fields: Vec<(&str, &str)> = vec![("id_token", self.id_token.expose_secret())];
        fields.extend(expose_option(&self.state).map(|state| ("state", state)));
        fields
    }
}

/// The log of a launch by the session's user.
pub(super) fn log_by(user_id: Option<Uuid>) -> LaunchLog {
    LaunchLog {
        user_id,
        ..LaunchLog::new(LtiRole::Platform)
    }
}

/// Starts a launch. The caller has checked that the user may start a test launch; other purposes
/// are checked here. Only refusals are logged; a launch that goes on is logged by [`authorize`].
pub async fn begin(
    conn: &mut PgConnection,
    store: &LtiStateStore,
    app_conf: &ApplicationConfiguration,
    user_id: Uuid,
    purpose: LaunchPurpose,
) -> Result<LaunchStep, RefusedLaunch> {
    let mut log = log_by(Some(user_id));
    match try_begin(conn, store, app_conf, user_id, purpose, &mut log).await {
        Ok(step) => Ok(step),
        Err(error) => Err(log.refuse(conn, &error).await),
    }
}

async fn try_begin(
    conn: &mut PgConnection,
    store: &LtiStateStore,
    app_conf: &ApplicationConfiguration,
    user_id: Uuid,
    purpose: LaunchPurpose,
    log: &mut LaunchLog,
) -> LtiResult<LaunchStep> {
    let launch = resolve(conn, app_conf, user_id, purpose, log).await?;
    let login_url = registered_url("login_url", &launch.tool.login_url, app_conf)?;
    if let Some(content) = notice_content(&launch.tool, purpose)
        && shown_content(conn, &launch.tool, user_id, purpose)
            .await?
            .is_none()
    {
        // The tool has no id for the user yet, so nothing can be sent before the notice.
        let record = NoticeRecord {
            user_id,
            purpose,
            tool_registration_id: launch.tool.id,
            content,
        };
        let code = store.put(&record).await?;
        let language = launch.course.as_ref().map(|c| c.language_code.as_str());
        let notice = Notice::new(&launch.tool, content, language);
        return Ok(LaunchStep::ShowNotice { notice, code });
    }
    let login_hint = lti_tool_user_ids::sub_for(conn, launch.tool.id, user_id).await?;
    let record = LaunchRecord { user_id, purpose };
    let lti_message_hint = store.put(&record).await?;
    Ok(LaunchStep::PostToTool(LoginInitiation {
        login_url,
        issuer: urls::issuer(app_conf),
        login_hint: login_hint.into(),
        target_link_uri: launch.target_link_uri,
        lti_message_hint,
        deployment_id: urls::deployment_id(&launch.tool),
        client_id: launch.tool.client_id,
        has_parent_storage: launch.presentation.document_target.as_deref() == Some(IFRAME),
    }))
}

/// Goes on after the user has pressed the notice's button: records what it said and starts the launch
/// again, with every check. `code` works once and only for the user who got the notice.
pub async fn continue_after_notice(
    conn: &mut PgConnection,
    store: &LtiStateStore,
    app_conf: &ApplicationConfiguration,
    user_id: Uuid,
    code: &SecretString,
) -> Result<LaunchStep, RefusedLaunch> {
    let mut log = log_by(Some(user_id));
    match acknowledge(conn, store, user_id, code, &mut log).await {
        Ok(purpose) => begin(conn, store, app_conf, user_id, purpose).await,
        Err(error) => Err(log.refuse(conn, &error).await),
    }
}

async fn acknowledge(
    conn: &mut PgConnection,
    store: &LtiStateStore,
    user_id: Uuid,
    code: &SecretString,
    log: &mut LaunchLog,
) -> LtiResult<LaunchPurpose> {
    let record: NoticeRecord = store.take(code).await?.ok_or_else(|| {
        LtiErrorCode::UnknownLaunch.because("the notice's code is unknown, used or expired")
    })?;
    log.registration_id = Some(record.tool_registration_id);
    if record.user_id != user_id {
        return Err(LtiErrorCode::LoginHintMismatch.because("the notice was shown to another user"));
    }
    lti_tool_notices::record(conn, user_id, record.tool_registration_id, record.content).await?;
    Ok(record.purpose)
}

/// Logs an attempt to continue past a notice that did not come from our own page.
pub async fn refuse_foreign_continue(conn: &mut PgConnection, user_id: Uuid) -> RefusedLaunch {
    let error = LtiErrorCode::InvalidClaims
        .because("the request to continue did not come from our own page");
    log_by(Some(user_id)).refuse(conn, &error).await
}

/// Finishes a launch: checks the tool's request against the session user and the launch record, and
/// signs the `id_token`. Nothing goes to `redirect_uri` before every check has passed.
pub async fn authorize(
    conn: &mut PgConnection,
    store: &LtiStateStore,
    signer: &LtiSigner,
    app_conf: &ApplicationConfiguration,
    session_user_id: Option<Uuid>,
    request: AuthRequest,
) -> Result<AuthResponse, RefusedLaunch> {
    let mut log = log_by(session_user_id);
    match try_authorize(conn, store, signer, app_conf, request, &mut log).await {
        Ok(response) => Ok(response),
        Err(error) => Err(log.refuse(conn, &error).await),
    }
}

/// Logs a request to the auth endpoint whose parameters could not be read.
pub async fn refuse_unreadable(
    conn: &mut PgConnection,
    session_user_id: Option<Uuid>,
) -> RefusedLaunch {
    let error = LtiErrorCode::InvalidClaims.because("the parameters could not be read");
    log_by(session_user_id).refuse(conn, &error).await
}

async fn try_authorize(
    conn: &mut PgConnection,
    store: &LtiStateStore,
    signer: &LtiSigner,
    app_conf: &ApplicationConfiguration,
    request: AuthRequest,
    log: &mut LaunchLog,
) -> LtiResult<AuthResponse> {
    let client_id =
        ExternalId::try_from(request.client_id.unwrap_or_default()).map_err(|error| {
            LtiErrorCode::UnknownRegistration.because(format!("client_id: {error}"))
        })?;
    let tool = lti_tool_registrations::get_by_client_id(conn, &client_id).await?;
    let tool = check_tool(tool, log)?;

    let redirect_uri = request.redirect_uri.unwrap_or_default();
    if !tool.redirect_uris.contains(&redirect_uri) {
        return Err(
            LtiErrorCode::RedirectUriMismatch.because(format!("redirect_uri is {redirect_uri:?}"))
        );
    }
    let redirect_uri = registered_url("redirect_uri", &redirect_uri, app_conf)?;

    // Nobody is ever prompted here, so a missing `prompt` means the same as `none`.
    let prompt = request.prompt.as_deref().or(Some("none"));
    for (name, value, expected) in [
        (
            "response_type",
            request.response_type.as_deref(),
            "id_token",
        ),
        (
            "response_mode",
            request.response_mode.as_deref(),
            "form_post",
        ),
        ("scope", request.scope.as_deref(), "openid"),
        ("prompt", prompt, "none"),
    ] {
        if value != Some(expected) {
            return Err(LtiErrorCode::InvalidClaims.because(format!("{name} is not {expected}")));
        }
    }
    let nonce = request
        .nonce
        .filter(|nonce| !nonce.is_empty())
        .ok_or_else(|| LtiErrorCode::NonceMismatch.because("nonce is missing"))?;

    let user_id = log.user_id.ok_or_else(|| {
        LtiErrorCode::NotSignedIn.because("no signed-in user, also after posting the request again")
    })?;
    // Last, because taking uses the record up. Only the user who started the launch does that.
    let code = request.lti_message_hint.unwrap_or_default();
    let seen = store.peek(&code).await?;
    check_record(seen, user_id)?;
    let taken = store.take(&code).await?;
    let record = check_record(taken, user_id)?;

    let launch = resolve(conn, app_conf, user_id, record.purpose, log).await;
    if log.registration_id != Some(tool.id) {
        // `resolve` noted the launch's own tool, but this one sent the request.
        log.registration_id = Some(tool.id);
        return Err(LtiErrorCode::UnknownLaunch.because("the launch was started for another tool"));
    }
    let mut launch = launch?;
    // After taking, or a tool could try ids until it knows which one is the user's.
    let sub = lti_tool_user_ids::sub_for(conn, tool.id, user_id).await?;
    if expose_option(&request.login_hint) != Some(sub.expose_secret()) {
        return Err(
            LtiErrorCode::LoginHintMismatch.because("login_hint is not the one of the launch")
        );
    }
    // The tool may have been set to receive more since the launch began.
    let shown = shown_content(conn, &launch.tool, user_id, record.purpose)
        .await?
        .ok_or_else(|| {
            LtiErrorCode::UnknownLaunch
                .because("the user has not seen a notice about what the tool receives")
        })?;
    if let LaunchPurpose::DeepLinking(content_request) = record.purpose {
        let data = store
            .put(&PickingRecord {
                user_id,
                request: content_request,
            })
            .await?;
        launch.deep_linking_settings =
            Some(deep_link::request_settings(app_conf, content_request, data));
    }

    // One transaction, so that no token leaves without the rows that say it was issued.
    let mut tx = conn.begin().await?;
    let user = launch_user(&mut tx, &launch, user_id, sub, shown).await?;
    let claims = claims::launch_claims(app_conf, &launch, user, nonce, Utc::now())?;
    log.claims = Some(redacted_claims(&claims));
    let id_token = signer.sign(&claims)?;
    if record.purpose.counts_as_opening()
        && let Some(link_id) = launch.tool_resource_link_id
    {
        // Lets the tool send scores for the user.
        lti_tool_resource_link_users::record(&mut tx, link_id, user_id).await?;
    }
    log.record_accepted(&mut tx).await?;
    tx.commit().await?;
    Ok(AuthResponse {
        redirect_uri,
        id_token,
        state: request.state,
    })
}

/// Refuses a launch that is gone or that another user started.
fn check_record(record: Option<LaunchRecord>, user_id: Uuid) -> LtiResult<LaunchRecord> {
    let record = record.ok_or_else(|| {
        LtiErrorCode::UnknownLaunch.because("lti_message_hint is unknown, used or expired")
    })?;
    if record.user_id != user_id {
        return Err(
            LtiErrorCode::LoginHintMismatch.because("the launch was started by another user")
        );
    }
    Ok(record)
}

async fn launch_user(
    conn: &mut PgConnection,
    launch: &LaunchDetails,
    user_id: Uuid,
    sub: DbSecret,
    shown: LtiToolNoticeContent,
) -> LtiResult<LaunchUser> {
    let course_id = launch.course.as_ref().map(|course| course.id);
    Ok(LaunchUser {
        sub: sub.expose_secret().try_into()?,
        roles: claims::roles_for(conn, user_id, course_id).await?,
        identity: claims::identity_for(conn, &launch.tool, user_id, shown).await?,
    })
}

/// What a notice before the launch says. `None` if the launch shows no notice, and so sends no name
/// or email either.
fn notice_content(
    tool: &LtiToolRegistration,
    purpose: LaunchPurpose,
) -> Option<LtiToolNoticeContent> {
    match purpose {
        LaunchPurpose::Test { .. } => None,
        LaunchPurpose::DeepLinking(_) => Some(notice::received_by(tool, false)),
        LaunchPurpose::ResourceLink { .. } | LaunchPurpose::Exercise { .. } => {
            Some(notice::received_by(tool, true))
        }
    }
}

/// What the user has been told that the tool receives. `None` if they must see a notice first.
async fn shown_content(
    conn: &mut PgConnection,
    tool: &LtiToolRegistration,
    user_id: Uuid,
    purpose: LaunchPurpose,
) -> LtiResult<Option<LtiToolNoticeContent>> {
    let Some(received) = notice_content(tool, purpose) else {
        return Ok(Some(LtiToolNoticeContent::default()));
    };
    let shown = lti_tool_notices::get(conn, user_id, tool.id).await?;
    Ok(shown.filter(|shown| notice::is_covered(received, *shown)))
}

/// Reads what `purpose` opens, and refuses what the user may not open now. What a kind of launch
/// sends to the tool is decided only here.
async fn resolve(
    conn: &mut PgConnection,
    app_conf: &ApplicationConfiguration,
    user_id: Uuid,
    purpose: LaunchPurpose,
    log: &mut LaunchLog,
) -> LtiResult<LaunchDetails> {
    match purpose {
        LaunchPurpose::Test {
            tool_registration_id,
        } => {
            let tool = active_tool(conn, tool_registration_id, log).await?;
            log.message_type = Some(LtiMessageType::ResourceLinkRequest);
            Ok(LaunchDetails {
                message_type: LtiMessageType::ResourceLinkRequest,
                target_link_uri: tool.target_link_uri.clone(),
                tool_resource_link_id: None,
                resource_link: Some(ResourceLinkClaim {
                    id: "test-launch".try_into()?,
                    title: Some("Test launch".to_string()),
                    description: None,
                }),
                course: None,
                course_history: Vec::new(),
                resource_link_history: Vec::new(),
                custom_parameters: BTreeMap::new(),
                has_line_item: false,
                presentation: LaunchPresentationClaim {
                    document_target: Some(WINDOW.to_string()),
                    locale: None,
                    return_url: Some(app_conf.public_url(TOOLS_PAGE)),
                },
                deep_linking_settings: None,
                tool,
            })
        }
        LaunchPurpose::ResourceLink {
            tool_resource_link_id,
            page_id,
        } => {
            placed_link_details(conn, app_conf, user_id, tool_resource_link_id, page_id, log).await
        }
        LaunchPurpose::Exercise { exercise_id } => {
            exercise_details(conn, app_conf, user_id, exercise_id, log).await
        }
        LaunchPurpose::DeepLinking(request) => {
            log.message_type = Some(LtiMessageType::DeepLinkingRequest);
            let tool = active_tool(conn, request.tool_registration_id, log).await?;
            deep_link::check_request(conn, user_id, request).await?;
            let target_link_uri = tool.deep_linking_url.clone().ok_or_else(|| {
                LtiErrorCode::ToolNotAvailable.because("the tool has no deep linking URL")
            })?;
            let course = courses::get_course(conn, request.course_id).await?;
            Ok(LaunchDetails {
                message_type: LtiMessageType::DeepLinkingRequest,
                target_link_uri,
                tool_resource_link_id: None,
                resource_link: None,
                course_history: lti_tool_resource_links::get_copy_history(conn, course.id).await?,
                resource_link_history: Vec::new(),
                custom_parameters: BTreeMap::new(),
                has_line_item: false,
                presentation: LaunchPresentationClaim {
                    document_target: Some(IFRAME.to_string()),
                    locale: Some(course.language_code.clone()),
                    return_url: None,
                },
                course: Some(course),
                // Made only once the tool's request has passed every check.
                deep_linking_settings: None,
                tool,
            })
        }
    }
}

/// A link on a course page that the user may see.
async fn placed_link_details(
    conn: &mut PgConnection,
    app_conf: &ApplicationConfiguration,
    user_id: Uuid,
    link_id: Uuid,
    page_id: Uuid,
    log: &mut LaunchLog,
) -> LtiResult<LaunchDetails> {
    let placed = links::get_visible_link(conn, Some(user_id), link_id, page_id)
        .await?
        .ok_or_else(|| {
            LtiErrorCode::TargetNotFound.because(format!(
                "the user cannot see link {link_id} on page {page_id}"
            ))
        })?;
    link_details(conn, app_conf, placed, log).await
}

/// The tool of an exercise that the user may open.
async fn exercise_details(
    conn: &mut PgConnection,
    app_conf: &ApplicationConfiguration,
    user_id: Uuid,
    exercise_id: Uuid,
    log: &mut LaunchLog,
) -> LtiResult<LaunchDetails> {
    let visible = links::get_visible_exercise_link(conn, Some(user_id), exercise_id)
        .await?
        .ok_or_else(|| {
            LtiErrorCode::TargetNotFound.because(format!(
                "the user cannot see a tool in exercise {exercise_id}"
            ))
        })?;
    // Editors who do not take the course get in, but the tool's scores for them are refused.
    if let Some(obstacle) = links::exercise_obstacle(conn, user_id, &visible).await? {
        return Err(LtiErrorCode::TargetNotFound.because(format!(
            "the user may not open exercise {exercise_id}: {obstacle:?}"
        )));
    }
    link_details(conn, app_conf, visible.placed, log).await
}

/// What a launch of a link sends. The caller has checked that the user may open it.
async fn link_details(
    conn: &mut PgConnection,
    app_conf: &ApplicationConfiguration,
    placed: PlacedLink,
    log: &mut LaunchLog,
) -> LtiResult<LaunchDetails> {
    let PlacedLink { link, course, page } = placed;
    let tool = active_tool(conn, link.lti_tool_registration_id, log).await?;
    if !links::is_tool_available(conn, course.id, tool.id).await? {
        return Err(LtiErrorCode::ToolNotAvailable
            .because(format!("the tool is not available in course {}", course.id)));
    }
    log.message_type = Some(LtiMessageType::ResourceLinkRequest);
    let has_line_item = link.has_line_item();
    // Only a tool with a window to itself can send the learner back.
    let (document_target, return_url) = if link.opens_in_new_window {
        let organization = organizations::get_organization(conn, course.organization_id).await?;
        let page_url = course_page_url(
            &app_conf.base_url,
            &organization.slug,
            &course.slug,
            &page.url_path,
        );
        (WINDOW, page_url)
    } else {
        (IFRAME, None)
    };
    Ok(LaunchDetails {
        message_type: LtiMessageType::ResourceLinkRequest,
        target_link_uri: link
            .target_link_uri
            .unwrap_or_else(|| tool.target_link_uri.clone()),
        tool_resource_link_id: Some(link.id),
        resource_link: Some(ResourceLinkClaim {
            id: link.id.into(),
            title: Some(link.title),
            description: link.description,
        }),
        course_history: lti_tool_resource_links::get_copy_history(conn, course.id).await?,
        resource_link_history: lti_tool_resource_links::get_link_copy_history(conn, link.id)
            .await?,
        custom_parameters: serde_json::from_value(link.custom_parameters).map_err(|error| {
            LtiError::new(
                LtiErrorType::Configuration,
                "The link's custom parameters are not an object of strings",
                Some(error.into()),
            )
        })?,
        has_line_item,
        presentation: LaunchPresentationClaim {
            document_target: Some(document_target.to_string()),
            locale: Some(course.language_code.clone()),
            return_url,
        },
        course: Some(course),
        deep_linking_settings: None,
        tool,
    })
}

/// Reads a tool, and refuses it as [`check_tool`] does.
async fn active_tool(
    conn: &mut PgConnection,
    tool_registration_id: Uuid,
    log: &mut LaunchLog,
) -> LtiResult<LtiToolRegistration> {
    let tool = lti_tool_registrations::get_by_id(conn, tool_registration_id)
        .await
        .optional()?;
    check_tool(tool, log)
}

/// Refuses a tool that is not registered or not active.
pub(super) fn check_tool(
    tool: Option<LtiToolRegistration>,
    log: &mut LaunchLog,
) -> LtiResult<LtiToolRegistration> {
    let tool =
        tool.ok_or_else(|| LtiErrorCode::UnknownRegistration.because("no such tool registration"))?;
    log.registration_id = Some(tool.id);
    if tool.state != LtiRegistrationState::Active {
        return Err(
            LtiErrorCode::RegistrationInactive.because("the tool registration is not active")
        );
    }
    Ok(tool)
}

/// A URL the browser posts a launch to. Plain HTTP would show the token to the network, so it is
/// accepted only where this site itself runs on HTTP, as in development.
fn registered_url(name: &str, url: &str, app_conf: &ApplicationConfiguration) -> LtiResult<Url> {
    let url = Url::parse(url).map_err(|error| {
        LtiError::new(
            LtiErrorType::Configuration,
            "A URL of the tool registration is not valid",
            Some(error.into()),
        )
    })?;
    let is_http_site = app_conf.base_url.starts_with("http://");
    if url.scheme() == "https" || (url.scheme() == "http" && is_http_site) {
        return Ok(url);
    }
    Err(LtiErrorCode::RegistrationInactive.because(format!("the tool's {name} is not HTTPS")))
}
