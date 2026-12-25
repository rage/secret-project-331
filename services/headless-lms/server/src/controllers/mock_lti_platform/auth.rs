//! Starts launches, and the OIDC authorization endpoint, which issues `id_token`s.
//!
//! Registers `/launch`, `/auth` and `/jwks.json`.

use actix_web::http::header;
use headless_lms_lti::keys::rsa_public_key_from_pem;
use headless_lms_lti::protocol::ags::{
    AgsEndpointClaim, SCOPE_LINE_ITEM, SCOPE_LINE_ITEM_READONLY, SCOPE_SCORE,
};
use headless_lms_lti::protocol::claims::{
    Audience, ClaimedIdentity, ContextClaim, JwtClaims, LTI_VERSION, LaunchClaims,
    LaunchPresentationClaim, ResourceLinkClaim, ToolPlatformClaim,
};
use headless_lms_lti::protocol::deep_linking::{DeepLinkingSettings, LTI_RESOURCE_LINK};
use headless_lms_lti::protocol::message_type::LtiMessageType;
use headless_lms_lti::protocol::roles::LtiClaimedRole;
use headless_lms_lti::{ExternalId, LtiError, LtiTarget};
use jsonwebtoken::jwk::{Jwk, JwkSet};
use jsonwebtoken::{Algorithm, EncodingKey, Header};

use super::state::{SentLaunch, state};
use super::{CLIENT_ID, CLIENT_IDS, DEPLOYMENT_ID, ISSUER, PUBLIC_KEY_PEM, ags, deep_linking};
use crate::controllers::lti::html::auto_submit_form;
use crate::prelude::*;

/// Not a secret: only the seeded test registrations trust it.
const PRIVATE_KEY_PEM: &str = include_str!("test_private_key.pem");
const KEY_ID: &str = "mock-lti-platform-key";
const ANONYMOUS_LOGIN_HINT: &str = "anonymous";

/// The query of `GET launch`, documented in the parent module.
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LaunchParameters {
    session: String,
    #[serde(default = "default_client_id")]
    client_id: String,
    sub: Option<ExternalId>,
    target: Option<String>,
    roles: Option<String>,
    message_type: Option<LtiMessageType>,
    resource_link_id: Option<ExternalId>,
    resource_link_title: Option<String>,
    context_id: Option<ExternalId>,
    context_title: Option<String>,
    name: Option<String>,
    given_name: Option<String>,
    family_name: Option<String>,
    email: Option<String>,
    return_url: Option<String>,
    #[serde(default)]
    login_method: LoginMethod,
    fault: Option<LaunchFault>,
}

fn default_client_id() -> String {
    CLIENT_ID.to_string()
}

impl LaunchParameters {
    fn login_hint(&self) -> &str {
        self.sub.as_deref().unwrap_or(ANONYMOUS_LOGIN_HINT)
    }

    fn is_deep_linking(&self) -> bool {
        self.message_type == Some(LtiMessageType::DeepLinkingRequest)
    }

    fn target_link_uri(&self, app_conf: &ApplicationConfiguration) -> String {
        let path = if self.is_deep_linking() {
            "deep-link"
        } else {
            "launch"
        };
        tool_url(app_conf, path)
    }

    fn deep_link_return_url(&self, app_conf: &ApplicationConfiguration) -> Option<String> {
        self.is_deep_linking()
            .then(|| deep_linking::return_url(app_conf, &self.session))
    }
}

#[derive(Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
enum LoginMethod {
    #[default]
    Get,
    Post,
}

/// What is wrong with the `id_token`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum LaunchFault {
    BadSignature,
    Expired,
}

/// The tool's authorization request.
#[derive(Deserialize)]
struct AuthRequest {
    scope: String,
    response_type: String,
    response_mode: String,
    prompt: String,
    client_id: String,
    redirect_uri: String,
    login_hint: String,
    lti_message_hint: String,
    state: String,
    nonce: String,
}

fn tool_url(app_conf: &ApplicationConfiguration, path: &str) -> String {
    app_conf.public_url(&format!("/api/v0/lti/tool/{path}"))
}

/// GET `/api/v0/mock-lti-platform/launch` - Sends the browser to our login endpoint.
#[instrument(skip_all)]
async fn start_launch(
    app_conf: web::Data<ApplicationConfiguration>,
    parameters: web::Query<LaunchParameters>,
) -> ControllerResult<HttpResponse> {
    let token = skip_authorize();
    let parameters = parameters.into_inner();
    // The session becomes a path segment of the service URLs.
    let is_safe = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    if parameters.session.is_empty() || !parameters.session.chars().all(is_safe) {
        return token.authorized_ok(
            HttpResponse::BadRequest().body("session may have letters, digits, - and _"),
        );
    }

    let message_hint = Uuid::new_v4().to_string();
    let target_link_uri = parameters.target_link_uri(&app_conf);
    let fields = [
        ("iss", ISSUER),
        ("login_hint", parameters.login_hint()),
        ("target_link_uri", &target_link_uri),
        ("lti_message_hint", &message_hint),
        ("client_id", &parameters.client_id),
        ("lti_deployment_id", DEPLOYMENT_ID),
    ];
    let mut login_url = Url::parse(&tool_url(&app_conf, "login")).map_err(anyhow::Error::from)?;
    let response = match parameters.login_method {
        LoginMethod::Get => {
            login_url.query_pairs_mut().extend_pairs(fields);
            HttpResponse::SeeOther()
                .insert_header((header::LOCATION, login_url.as_str()))
                .finish()
        }
        LoginMethod::Post => auto_submit_form(&login_url, &fields),
    };
    state().launches.insert(message_hint, parameters);
    token.authorized_ok(response)
}

/// GET `/api/v0/mock-lti-platform/auth` - The authorization endpoint.
#[instrument(skip_all)]
async fn get_auth(
    app_conf: web::Data<ApplicationConfiguration>,
    request: web::Query<AuthRequest>,
) -> ControllerResult<HttpResponse> {
    authorize_launch(&app_conf, &request)
}

/// POST `/api/v0/mock-lti-platform/auth` - The same with the parameters in a form.
#[instrument(skip_all)]
async fn post_auth(
    app_conf: web::Data<ApplicationConfiguration>,
    request: web::Form<AuthRequest>,
) -> ControllerResult<HttpResponse> {
    authorize_launch(&app_conf, &request)
}

fn authorize_launch(
    app_conf: &ApplicationConfiguration,
    request: &AuthRequest,
) -> ControllerResult<HttpResponse> {
    let token = skip_authorize();
    let mut state = state();
    let Some(launch) = state.launches.get(&request.lti_message_hint).cloned() else {
        return token.authorized_ok(HttpResponse::BadRequest().body("Unknown lti_message_hint"));
    };
    if let Some(problem) = find_problem(app_conf, &launch, request) {
        return token.authorized_ok(HttpResponse::BadRequest().body(problem));
    }

    let session = state.session(&launch.session);

    let or_default = |id: &Option<ExternalId>, default: String| match id {
        Some(id) => Ok(id.clone()),
        None => ExternalId::try_from(default).map_err(LtiError::from),
    };
    let context = ContextClaim {
        id: or_default(&launch.context_id, default_context_id(&launch.session))?,
        label: None,
        title: Some(
            launch
                .context_title
                .clone()
                .unwrap_or_else(|| "Mock course".to_string()),
        ),
        types: Some(vec![ContextClaim::COURSE_OFFERING.to_string()]),
    };
    let message_type = launch
        .message_type
        .unwrap_or(LtiMessageType::ResourceLinkRequest);
    // Deep linking happens before there is a link.
    let resource_link = match message_type {
        LtiMessageType::DeepLinkingRequest => None,
        _ => Some(ResourceLinkClaim {
            id: or_default(&launch.resource_link_id, format!("link-{}", launch.session))?,
            title: launch.resource_link_title.clone(),
            description: None,
        }),
    };
    let line_item = resource_link
        .as_ref()
        .map(|link| ags::line_item_of_link(app_conf, &launch.session, session, link));

    let claims = launch_claims(
        app_conf,
        &launch,
        LaunchDetails {
            nonce: request.nonce.clone(),
            message_type,
            context,
            resource_link,
            line_item,
        },
    );
    let id_token = sign(&claims, launch.fault)?;
    session.last_launch = Some(SentLaunch {
        client_id: launch.client_id.clone(),
        redirect_uri: request.redirect_uri.clone(),
        id_token: id_token.clone(),
        state: request.state.clone(),
    });
    token.authorized_ok(auto_submit_form(
        &Url::parse(&request.redirect_uri).map_err(anyhow::Error::from)?,
        &[("id_token", &id_token), ("state", &request.state)],
    ))
}

/// The course that a session's launches come from unless they name another.
pub fn default_context_id(session: &str) -> String {
    format!("context-{session}")
}

/// Why a real platform would refuse the authorization request.
fn find_problem(
    app_conf: &ApplicationConfiguration,
    launch: &LaunchParameters,
    request: &AuthRequest,
) -> Option<String> {
    let redirect_uri = tool_url(app_conf, "launch");
    let expected = [
        ("scope", &request.scope, "openid"),
        ("response_type", &request.response_type, "id_token"),
        ("response_mode", &request.response_mode, "form_post"),
        ("prompt", &request.prompt, "none"),
        ("client_id", &request.client_id, &launch.client_id),
        ("redirect_uri", &request.redirect_uri, &redirect_uri),
        ("login_hint", &request.login_hint, launch.login_hint()),
    ];
    if let Some((name, _, value)) = expected
        .into_iter()
        .find(|(_, received, expected)| received.as_str() != *expected)
    {
        return Some(format!("{name} must be {value}"));
    }
    if !CLIENT_IDS.contains(&request.client_id.as_str()) {
        return Some("Unknown client_id".to_string());
    }
    if request.state.is_empty() || request.nonce.is_empty() {
        return Some("state and nonce must not be empty".to_string());
    }
    None
}

/// What the authorization endpoint decides about a launch.
struct LaunchDetails {
    nonce: String,
    message_type: LtiMessageType,
    context: ContextClaim,
    resource_link: Option<ResourceLinkClaim>,
    /// The URL of the link's line item.
    line_item: Option<String>,
}

fn launch_claims(
    app_conf: &ApplicationConfiguration,
    launch: &LaunchParameters,
    details: LaunchDetails,
) -> LaunchClaims {
    let now = Utc::now().timestamp();
    // Expired ten minutes ago.
    let issued_at = match launch.fault {
        Some(LaunchFault::Expired) => now - 11 * 60,
        Some(LaunchFault::BadSignature) | None => now,
    };
    LaunchClaims {
        jwt: JwtClaims {
            iss: ISSUER.to_string(),
            aud: Audience::One(launch.client_id.clone()),
            azp: None,
            exp: issued_at + 60,
            iat: issued_at,
            nonce: Some(details.nonce),
        },
        sub: launch.sub.clone(),
        identity: ClaimedIdentity {
            name: launch.name.clone().map(Into::into),
            given_name: launch.given_name.clone().map(Into::into),
            family_name: launch.family_name.clone().map(Into::into),
            email: launch.email.clone().map(Into::into),
        },
        message_type: details.message_type,
        version: LTI_VERSION.to_string(),
        deployment_id: DEPLOYMENT_ID.to_string(),
        target_link_uri: Some(launch.target_link_uri(app_conf)),
        roles: Some(
            launch
                .roles
                .as_deref()
                .unwrap_or("Learner")
                .split(',')
                .filter(|role| !role.is_empty())
                .map(|role| LtiClaimedRole::from(role.to_string()))
                .collect(),
        ),
        resource_link: details.resource_link,
        context: Some(details.context),
        custom: launch
            .target
            .iter()
            .map(|target| (LtiTarget::CUSTOM_PARAMETER.to_string(), target.clone()))
            .collect(),
        launch_presentation: Some(LaunchPresentationClaim {
            document_target: None,
            locale: None,
            return_url: launch.return_url.clone(),
        }),
        tool_platform: Some(ToolPlatformClaim {
            guid: Some("mock-lti-platform".to_string()),
            name: Some("Mock LTI platform".to_string()),
            product_family_code: Some("mock".to_string()),
            version: None,
        }),
        deep_linking_settings: launch.deep_link_return_url(app_conf).map(|url| {
            DeepLinkingSettings {
                deep_link_return_url: url,
                accept_types: vec![LTI_RESOURCE_LINK.to_string()],
                accept_presentation_document_targets: vec!["window".to_string()],
                accept_multiple: Some(true),
                accept_lineitem: Some(true),
                data: Some(deep_linking::DATA.into()),
            }
        }),
        ags: Some(AgsEndpointClaim {
            scope: [SCOPE_LINE_ITEM, SCOPE_LINE_ITEM_READONLY, SCOPE_SCORE]
                .into_iter()
                .map(str::to_string)
                .collect(),
            lineitems: Some(ags::line_items_url(app_conf, &launch.session)),
            lineitem: details.line_item,
        }),
    }
}

fn sign(claims: &LaunchClaims, fault: Option<LaunchFault>) -> anyhow::Result<String> {
    let mut header = Header::new(Algorithm::RS256);
    header.kid = Some(KEY_ID.to_string());
    let key = EncodingKey::from_rsa_pem(PRIVATE_KEY_PEM.as_bytes())?;
    let mut token = jsonwebtoken::encode(&header, claims, &key)?;
    if fault == Some(LaunchFault::BadSignature) {
        // The first character of the signature; the last one can hold unused bits.
        let start = token.rfind('.').map_or(0, |dot| dot + 1);
        let other = if token[start..].starts_with('A') {
            "B"
        } else {
            "A"
        };
        token.replace_range(start..=start, other);
    }
    Ok(token)
}

/// The mock's public key under its `kid`.
fn signing_key() -> anyhow::Result<Jwk> {
    let mut key = rsa_public_key_from_pem(PUBLIC_KEY_PEM)?;
    key.common.key_id = Some(KEY_ID.to_string());
    Ok(key)
}

/// GET `/api/v0/mock-lti-platform/jwks.json` - The key that signs `id_token`s.
#[instrument(skip_all)]
async fn get_jwks() -> ControllerResult<HttpResponse> {
    let keys = JwkSet {
        keys: vec![signing_key()?],
    };
    skip_authorize().authorized_ok(HttpResponse::Ok().json(keys))
}

/**
Add a route for each controller in this module.

The name starts with an underline in order to appear before other functions in the module documentation.

We add the routes by calling the route method instead of using the route annotations because this method preserves the function signatures for documentation.
*/
pub fn _add_routes(cfg: &mut ServiceConfig) {
    cfg.route("/launch", web::get().to(start_launch))
        .route("/auth", web::get().to(get_auth))
        .route("/auth", web::post().to(post_auth))
        .route("/jwks.json", web::get().to(get_jwks));
}
