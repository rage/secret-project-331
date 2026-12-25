//! What a platform's launch goes through before its message type and target are looked at: the login
//! request, the state it leaves behind, and the `id_token`. Also stores resource links.

use std::time::Duration;

use chrono::Utc;
use headless_lms_base::error::backend_error::BackendError;
use headless_lms_models::library::oauth::generate_access_token;
use headless_lms_models::lti::lti_platform_deployments;
use headless_lms_models::lti::lti_platform_registrations::{self, LtiPlatformRegistration};
use headless_lms_models::lti::lti_platform_resource_links::{self, NewLtiPlatformResourceLink};
use headless_lms_utils::safe_fetch::AllowedTargets;
use headless_lms_utils::secret_string::serialize_exposed;
use secrecy::{ExposeSecret, SecretString};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::{PgPool, PgTransaction};
use url::Url;
use uuid::Uuid;

use crate::LtiTarget;
use crate::audit::LaunchLog;
use crate::error::{LtiError, LtiErrorType, LtiResult};
use crate::keys::JwksClient;
use crate::protocol::claims::{JwtClaims, LaunchClaims, ValidatedLaunch};
use crate::protocol::error_code::LtiErrorCode;
use crate::protocol::external_id::ExternalId;
use crate::protocol::message_type::LtiMessageType;
use crate::protocol::validation::{Expected, VerifiedPayload, missing_claim, validate_payload};
use crate::state::{LtiStateStore, Stored};
use crate::tool::linking::{self, ReturnUrl, require_active, service_url_on_platform};

/// The parameters of a platform's login request that this app reads.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct LoginRequest {
    pub iss: Option<String>,
    pub client_id: Option<String>,
    pub login_hint: Option<SecretString>,
    /// Opaque to us, and may let its holder finish the platform's side of the launch.
    pub lti_message_hint: Option<SecretString>,
    /// Not signed: only tells a login for the picker from others.
    pub target_link_uri: Option<String>,
    /// Sent only by the picker's relay page, which waits in the platform's frame. Not signed.
    pub from_frame: Option<String>,
}

/// What the login step remembers under `state`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoginState {
    pub registration_id: Uuid,
    #[serde(serialize_with = "serialize_exposed")]
    pub nonce: SecretString,
    /// See [`PendingLaunch::from_frame`](crate::state::PendingLaunch::from_frame).
    pub from_frame: bool,
}

impl Stored for LoginState {
    const KIND: &'static str = "tool:login";
    /// Covers the redirect to the platform and back.
    const TTL: Duration = Duration::from_secs(10 * 60);
}

/// A login to continue at the platform.
/// No `Debug`: the redirect holds the state.
pub struct StartedLogin {
    pub redirect: Url,
    /// To bind to the browser, so that only it can finish the launch.
    pub state: SecretString,
}

/// A launch whose token is valid. Its message type and target are not checked yet.
pub struct AcceptedLaunch {
    pub registration: LtiPlatformRegistration,
    /// The `lti_platform_deployments` row.
    pub deployment_id: Uuid,
    pub launch: ValidatedLaunch,
    /// See [`PendingLaunch::from_frame`](crate::state::PendingLaunch::from_frame).
    pub from_frame: bool,
}

impl AcceptedLaunch {
    /// The way back, if it is on the platform's own site.
    pub fn return_url(&self) -> Option<ReturnUrl> {
        ReturnUrl::check(self.launch.return_url.as_deref()?, &self.registration)
    }
}

/// Finds the registration by issuer and client id and prepares the redirect to the platform, which
/// answers to `launch_url`.
pub async fn start_login(
    pool: &PgPool,
    store: &LtiStateStore,
    request: &LoginRequest,
    launch_url: &str,
    log: &mut LaunchLog,
) -> LtiResult<StartedLogin> {
    let unknown = |detail: &str| LtiErrorCode::UnknownRegistration.because(detail);
    let issuer = external_id(request.iss.as_deref())
        .ok_or_else(|| unknown("No usable iss in the login request"))?;
    // Optional in the specification, but the issuer alone can belong to several registrations.
    let client_id = external_id(request.client_id.as_deref()).ok_or_else(|| {
        unknown(&format!(
            "No usable client_id in the login request of {}",
            issuer.as_str()
        ))
    })?;
    let registration = {
        let mut conn = pool.acquire().await?;
        lti_platform_registrations::get_by_issuer_and_client_id(&mut conn, &issuer, &client_id)
            .await?
    };
    let Some(registration) = registration else {
        return Err(unknown(&format!(
            "Issuer {}, client id {}",
            issuer.as_str(),
            client_id.as_str()
        )));
    };
    log.registration_id = Some(registration.id);
    require_active(&registration)?;
    let Some(login_hint) = &request.login_hint else {
        return Err(LtiErrorCode::InvalidClaims.because("No login_hint in the login request"));
    };

    let endpoints = registration.endpoints()?;
    let mut redirect = Url::parse(&endpoints.auth_login_url)
        .ok()
        .filter(|url| matches!(url.scheme(), "https" | "http"))
        .ok_or_else(|| {
            LtiError::new(
                LtiErrorType::Configuration,
                "The platform's authentication URL is not a web address",
                None,
            )
        })?;
    let nonce = SecretString::from(generate_access_token());
    let state = store
        .put(&LoginState {
            registration_id: registration.id,
            nonce: nonce.clone(),
            from_frame: request.from_frame.is_some(),
        })
        .await?;
    redirect
        .query_pairs_mut()
        .append_pair("scope", "openid")
        .append_pair("response_type", "id_token")
        .append_pair("response_mode", "form_post")
        .append_pair("prompt", "none")
        .append_pair("client_id", &client_id)
        .append_pair("redirect_uri", launch_url)
        .append_pair("login_hint", login_hint.expose_secret())
        .append_pair("state", state.expose_secret())
        .append_pair("nonce", nonce.expose_secret());
    if let Some(hint) = &request.lti_message_hint {
        redirect
            .query_pairs_mut()
            .append_pair("lti_message_hint", hint.expose_secret());
    }
    Ok(StartedLogin { redirect, state })
}

fn external_id(parameter: Option<&str>) -> Option<ExternalId> {
    parameter?.try_into().ok()
}

/// Reads and deletes the login that `state` belongs to.
pub async fn take_login(
    store: &LtiStateStore,
    state: &SecretString,
    log: &mut LaunchLog,
) -> LtiResult<LoginState> {
    let login: LoginState = store.take(state).await?.ok_or(LtiErrorCode::StateMissing)?;
    log.registration_id = Some(login.registration_id);
    Ok(login)
}

/// Validates the `id_token` against the registration that `login` started with.
pub async fn accept_id_token(
    pool: &PgPool,
    jwks: &JwksClient,
    login: &LoginState,
    id_token: &SecretString,
    log: &mut LaunchLog,
) -> LtiResult<AcceptedLaunch> {
    // The connection goes back to the pool before keys are fetched from the platform.
    let (registration, deployments) = {
        let mut conn = pool.acquire().await?;
        let registration = linking::active_platform(&mut conn, login.registration_id).await?;
        let deployments =
            lti_platform_deployments::get_by_registration(&mut conn, registration.id).await?;
        (registration, deployments)
    };

    let payload = jwks
        .verify(&(&registration).into(), id_token)
        .await
        .map_err(|error| match error {
            LtiErrorCode::BadSignature => {
                error.because("The token is not signed with the key registered for the platform, or the one its key set has under the same kid")
            }
            _ => error.into(),
        })?;
    let endpoints = registration.endpoints()?;
    let deployment_ids: Vec<String> = deployments
        .iter()
        .map(|deployment| deployment.deployment_id.clone())
        .collect();
    let expected = Expected {
        issuer: &endpoints.issuer,
        client_id: &endpoints.client_id,
        nonce: &login.nonce,
        deployment_ids: &deployment_ids,
    };
    let launch = validate_payload(&payload, &expected).map_err(|code| {
        match refusal_detail(&payload, code) {
            Some(detail) => code.because(detail),
            None => code.into(),
        }
    })?;
    log.message_type = Some(launch.message_type);

    let deployment_id = deployments
        .iter()
        .find(|deployment| deployment.deployment_id == launch.deployment_id)
        .ok_or(LtiErrorCode::UnknownDeployment)?
        .id;
    log.deployment_id = Some(deployment_id);
    Ok(AcceptedLaunch {
        registration,
        deployment_id,
        launch,
        from_frame: login.from_frame,
    })
}

/// What the link opens, from the custom parameters.
pub(crate) fn requested_target(
    launch: &ValidatedLaunch,
    log: &mut LaunchLog,
) -> LtiResult<LtiTarget> {
    let value = launch
        .custom
        .get(LtiTarget::CUSTOM_PARAMETER)
        .ok_or_else(|| {
            LtiErrorCode::InvalidTarget.because("The link has no custom parameter named target")
        })?;
    let target = value.trim().parse().map_err(|error| {
        LtiErrorCode::from(error)
            .because("The custom parameter target is not of the form kind:id, for example exam:id")
    })?;
    log.target = Some(target);
    Ok(target)
}

/// Stores the platform's link, queues scores if it changed, and returns the row's id. A service URL that
/// is unusable or not on the platform's own site is left out and named in the launch log, so the
/// learner still gets in but the service stays off.
pub(crate) async fn store_resource_link(
    tx: &mut PgTransaction<'_>,
    accepted: &AcceptedLaunch,
    target: LtiTarget,
    allowed_targets: AllowedTargets,
    log: &mut LaunchLog,
) -> LtiResult<Uuid> {
    let launch = &accepted.launch;
    let link = launch
        .resource_link
        .as_ref()
        .ok_or(LtiErrorCode::InvalidClaims)?;
    let context = launch.context.as_ref();
    let ags = launch.ags.as_ref();
    let mut line_item_url = ags.and_then(|ags| ags.lineitem.as_deref());
    let mut line_items_url = ags.and_then(|ags| ags.lineitems.as_deref());
    let mut malformed = Vec::new();
    let mut elsewhere = Vec::new();
    for (name, url) in [
        ("lineitem", &mut line_item_url),
        ("lineitems", &mut line_items_url),
    ] {
        let Some(given) = *url else { continue };
        if !is_url_without_user_info(given) {
            malformed.push(name);
        } else if service_url_on_platform(given, &accepted.registration, allowed_targets).is_none()
        {
            elsewhere.push(name);
        } else {
            continue;
        }
        *url = None;
    }
    // Without the URLs, which may hold a password.
    let ignored: Vec<String> = [
        ("are malformed or hold user info", malformed),
        ("are not on the platform's site", elsewhere),
    ]
    .into_iter()
    .filter(|(_, names)| !names.is_empty())
    .map(|(reason, names)| format!("Ignored service URLs that {reason}: {}", names.join(", ")))
    .collect();
    if !ignored.is_empty() {
        log.detail = Some(ignored.join(". "));
    }
    let row = lti_platform_resource_links::store_launched(
        tx,
        NewLtiPlatformResourceLink {
            lti_platform_deployment_id: accepted.deployment_id,
            resource_link_id: &link.id,
            target,
            title: link.title.as_deref(),
            context_id: context.map(|context| context.id.as_str()),
            context_title: context.and_then(|context| context.title.as_deref()),
            line_item_url,
            line_items_url,
            ags_scopes: ags.map(|ags| ags.scope.as_slice()).unwrap_or_default(),
        },
    )
    .await?;
    Ok(row.id)
}

/// Whether the URL parses and names no user or password, which would be sent to the host.
fn is_url_without_user_info(url: &str) -> bool {
    Url::parse(url).is_ok_and(|url| url.username().is_empty() && url.password().is_none())
}

#[derive(Deserialize)]
struct DeploymentClaim {
    #[serde(rename = "https://purl.imsglobal.org/spec/lti/claim/deployment_id")]
    deployment_id: String,
}

/// What was wrong with a token. Quotes only claims that are about the platform and never a person.
fn refusal_detail(payload: &VerifiedPayload, code: LtiErrorCode) -> Option<String> {
    match code {
        // The admin adds a new deployment from this.
        LtiErrorCode::UnknownDeployment => {
            let claims = payload.claims::<DeploymentClaim>().ok()?;
            Some(format!("Deployment id {}", claims.deployment_id))
        }
        LtiErrorCode::TokenExpired | LtiErrorCode::ClockSkew => {
            let jwt = payload.claims::<JwtClaims>().ok()?;
            let now = Utc::now().timestamp();
            Some(format!(
                "By this server's clock iat is {} s and exp {} s from now",
                jwt.iat - now,
                jwt.exp - now
            ))
        }
        LtiErrorCode::WrongIssuer => {
            let jwt = payload.claims::<JwtClaims>().ok()?;
            Some(format!("The claim iss is {}", jwt.iss))
        }
        LtiErrorCode::WrongAudience => {
            let jwt = payload.claims::<JwtClaims>().ok()?;
            let azp = jwt.azp.map(|azp| format!(", and azp is {azp}"));
            Some(format!(
                "The claim aud is {}{}",
                jwt.aud.as_slice().join(", "),
                azp.unwrap_or_default()
            ))
        }
        LtiErrorCode::NonceMismatch => Some(
            "The claim nonce is missing or not the one in our login request, which the platform must send back"
                .to_string(),
        ),
        LtiErrorCode::UnsupportedVersion => {
            Some("The claim version is not 1.3.0".to_string())
        }
        LtiErrorCode::UnsupportedMessageType => {
            Some("The claim message_type names a message that is not handled here".to_string())
        }
        LtiErrorCode::InvalidClaims => Some(wrong_claim(payload.as_value())),
        _ => None,
    }
}

fn wrong_claim(payload: &Value) -> String {
    let error = match LaunchClaims::deserialize(payload) {
        Ok(claims) => {
            return match missing_claim(&claims) {
                Some(name) => format!("The claim {name} is missing or not usable"),
                None => "A text holds a NUL".to_string(),
            };
        }
        Err(error) => error,
    };
    // Other messages of serde can quote a value.
    let message = error.to_string();
    if message.starts_with("missing field") {
        return message;
    }
    // The claim is the one with which nothing else is wrong: null stands for an optional one, and the
    // others for every type that a required one has.
    let usable = [
        Value::Null,
        Value::from(LtiMessageType::ResourceLinkRequest.as_str()),
        Value::from(1),
    ];
    let culprit = payload.as_object().into_iter().flatten().find(|(name, _)| {
        usable.iter().any(|value| {
            let mut repaired = payload.clone();
            repaired[name.as_str()] = value.clone();
            LaunchClaims::deserialize(&repaired).is_ok()
        })
    });
    match culprit {
        Some((name, _)) => format!("The claim {name} has the wrong type or an unusable id"),
        None => "Claims have the wrong type".to_string(),
    }
}
