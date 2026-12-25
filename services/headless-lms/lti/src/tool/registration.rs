//! Dynamic registration with a platform.
//!
//! A global admin makes a draft registration and sends its link to the platform's admin. The
//! platform opens the link with the address of its configuration, and we register with it. The
//! result stays pending until a global admin has seen which platform answered and activates it.

use std::time::Duration;

use chrono::{DateTime, TimeDelta, Utc};
use headless_lms_base::config::ApplicationConfiguration;
use headless_lms_base::error::backend_error::BackendError;
use headless_lms_models::library::oauth::generate_access_token;
use headless_lms_models::lti::lti_platform_deployments;
use headless_lms_models::lti::lti_platform_registrations::{
    self, LtiPlatformRegistration, NewLtiPlatformRegistration,
};
use headless_lms_models::{ModelErrorType, PKeyPolicy};
use headless_lms_utils::safe_fetch::{AllowedTargets, PostRequest, get_json, post};
use secrecy::{ExposeSecret, SecretString};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::{PgConnection, PgPool};
use tracing::{info, warn};
use url::{Position, Url};
use uuid::Uuid;

use crate::error::{LtiError, LtiErrorType, LtiResult};
use crate::platform::registration::{
    tool_deep_link_url, tool_jwks_url, tool_launch_url, tool_login_url,
};
use crate::protocol::ags::{SCOPE_LINE_ITEM_READONLY, SCOPE_SCORE};
use crate::protocol::message_type::LtiMessageType;

const TOOL_CONFIGURATION: &str = "https://purl.imsglobal.org/spec/lti-tool-configuration";

/// Long enough to send the link to the platform's admin by email.
const LINK_LIFETIME: TimeDelta = TimeDelta::days(7);
const MAX_DOCUMENT_BYTES: usize = 256 * 1024;
const REGISTRATION_TIMEOUT: Duration = Duration::from_secs(15);
/// The specification's limit for a deployment id.
const MAX_ID_LENGTH: usize = 255;

/// What the platform's admin pastes into the platform. The URL holds the token.
#[derive(Debug, Clone)]
pub struct RegistrationLink {
    pub url: SecretString,
    pub expires_at: DateTime<Utc>,
}

/// Makes a link that lets one platform fill in the draft, and cancels its earlier one. Give it to global
/// admins only. `None` if the registration no longer waits for a platform.
pub async fn new_registration_link(
    conn: &mut PgConnection,
    app_conf: &ApplicationConfiguration,
    draft_id: Uuid,
) -> LtiResult<Option<RegistrationLink>> {
    let token = SecretString::from(generate_access_token());
    let url = app_conf.public_url(&format!(
        "/api/v0/lti/tool/register?token={}",
        token.expose_secret()
    ));
    let expires_at = Utc::now() + LINK_LIFETIME;
    let draft =
        lti_platform_registrations::set_registration_link(conn, draft_id, &token, expires_at)
            .await?;
    Ok(draft.map(|_| RegistrationLink {
        url: url.into(),
        expires_at,
    }))
}

/// Why a registration did not happen. Carries nothing the platform sent, so it is safe to show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegistrationRefusal {
    /// Unknown, spent, expired or replaced, or its draft was edited or deleted.
    LinkInvalid,
    /// Missing, not an HTTPS address, unreachable, or not an LTI platform's configuration.
    ConfigurationUnavailable,
    /// The configuration names addresses of another site than the one it came from, or ones with
    /// characters that do not belong in an address.
    AddressMismatch,
    /// The platform could not be reached or did not accept the registration.
    NotAccepted,
    /// The platform's answer has no usable client id or deployment id.
    AnswerInvalid,
    /// Another registration has the same issuer and client id.
    AlreadyRegistered,
}

/// Why a registration did not succeed: a refusal to show, or a failure of this server.
#[derive(Debug)]
pub enum RegistrationError {
    Refused(RegistrationRefusal),
    Failed(LtiError),
}

impl From<RegistrationRefusal> for RegistrationError {
    fn from(refusal: RegistrationRefusal) -> Self {
        Self::Refused(refusal)
    }
}

impl<E: Into<LtiError>> From<E> for RegistrationError {
    #[track_caller]
    fn from(err: E) -> Self {
        Self::Failed(err.into())
    }
}

/// What the platform adds to the link when it opens it.
#[derive(Clone, Copy)]
pub struct RegistrationRequest<'a> {
    pub openid_configuration: &'a str,
    /// Passed back to the platform.
    pub registration_token: Option<&'a SecretString>,
}

/// A finished exchange. The registration waits for a global admin to activate it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegisteredPlatform {
    pub registration_id: Uuid,
    /// The specification lets a platform leave it out; an admin must then add it by hand.
    pub has_deployment: bool,
}

/// The draft that the link's token may fill in.
pub async fn get_draft(
    conn: &mut PgConnection,
    token: &SecretString,
) -> Result<LtiPlatformRegistration, RegistrationError> {
    lti_platform_registrations::get_by_registration_link(conn, token)
        .await?
        .ok_or_else(|| RegistrationRefusal::LinkInvalid.into())
}

/// Fetches the platform's configuration, registers with the platform and fills in the `draft` of
/// `token`. The caller limits how often one draft gets here: each call can fetch an outside address.
pub async fn register(
    pool: &PgPool,
    app_conf: &ApplicationConfiguration,
    draft: &LtiPlatformRegistration,
    token: &SecretString,
    request: RegistrationRequest<'_>,
) -> Result<RegisteredPlatform, RegistrationError> {
    let draft_id = draft.id;
    let targets = AllowedTargets::for_lti(&app_conf.lti_configuration);
    let configuration_url = Url::parse(request.openid_configuration)
        .map_err(|_| RegistrationRefusal::ConfigurationUnavailable)?;
    let mut configuration: PlatformConfiguration =
        get_json(&configuration_url, MAX_DOCUMENT_BYTES, targets)
            .await
            .map_err(|err| {
                warn!(%draft_id, %err, "Could not fetch a platform's configuration");
                RegistrationRefusal::ConfigurationUnavailable
            })?;
    configuration.check_addresses(&configuration_url, &draft.extra_origins)?;

    // Spent only now, so a link opened by mistake still works, and before the platform is asked, so
    // it registers us at most once per link.
    let draft = {
        let mut conn = pool.acquire().await?;
        lti_platform_registrations::spend_registration_link(&mut conn, token)
            .await?
            .ok_or(RegistrationRefusal::LinkInvalid)?
    };

    let answer = post_registration(
        &configuration.registration_endpoint,
        request.registration_token,
        &tool_configuration(app_conf)?,
        targets,
    )
    .await
    .inspect_err(|refusal| warn!(%draft_id, ?refusal, "A platform did not register us"))?;
    let has_deployment = answer.deployment_id.is_some();
    store(pool, draft, configuration, answer).await?;
    info!(%draft_id, has_deployment, "Registered with a platform");
    Ok(RegisteredPlatform {
        registration_id: draft_id,
        has_deployment,
    })
}

/// The parts of the platform's OpenID configuration that a registration needs.
#[derive(Debug, Deserialize)]
struct PlatformConfiguration {
    issuer: String,
    authorization_endpoint: Url,
    token_endpoint: Url,
    jwks_uri: Url,
    registration_endpoint: Url,
    /// The `aud` of client assertions, when it is not the token endpoint.
    authorization_server: Option<String>,
    /// Required, because it tells an LTI platform from any other OpenID provider.
    #[serde(rename = "https://purl.imsglobal.org/spec/lti-platform-configuration")]
    _lti: serde::de::IgnoredAny,
}

impl PlatformConfiguration {
    /// The issuer must be a prefix of the configuration's address, as the specification requires.
    /// The rest must be on its origin or in `allowed_origins`, which are the admin's only.
    fn check_addresses(
        &mut self,
        configuration_url: &Url,
        allowed_origins: &[String],
    ) -> Result<(), RegistrationRefusal> {
        // Both are stored as written. The parser drops or encodes characters that would mislead the
        // admin who approves the registration, or that the database refuses.
        let is_plain = |text: &str| text.chars().all(|c| c.is_ascii_graphic());
        if !is_plain(&self.issuer) || !self.authorization_server.as_deref().is_none_or(is_plain) {
            return Err(RegistrationRefusal::AddressMismatch);
        }
        let issuer = Url::parse(&self.issuer).map_err(|_| RegistrationRefusal::AddressMismatch)?;
        // Some platforms name only a host, which is no token audience.
        let issuer_host = &issuer[Position::BeforeHost..Position::AfterPort];
        self.authorization_server
            .take_if(|audience| audience == issuer_host);
        let allowed: Vec<Url> = allowed_origins
            .iter()
            .filter_map(|origin| Url::parse(origin).ok())
            .collect();
        let is_on_platform = |url: &Url| {
            url.origin().is_tuple()
                && std::iter::once(&issuer)
                    .chain(&allowed)
                    .any(|known| url.origin() == known.origin())
                && url.username().is_empty()
                && url.password().is_none()
                && url.fragment().is_none()
        };
        // A foreign audience would let this platform collect assertions that are valid elsewhere.
        let is_audience_on_issuer = self
            .authorization_server
            .as_deref()
            .is_none_or(|audience| Url::parse(audience).is_ok_and(|url| is_on_platform(&url)));
        let is_under_issuer = configuration_url
            .path()
            .strip_prefix(issuer.path().trim_end_matches('/'))
            .is_some_and(|rest| rest.starts_with('/'));
        // The configuration itself must come from the issuer.
        let is_consistent = is_on_platform(&issuer)
            && issuer.query().is_none()
            && is_under_issuer
            && configuration_url.origin() == issuer.origin()
            && is_audience_on_issuer
            && [
                configuration_url,
                &self.authorization_endpoint,
                &self.token_endpoint,
                &self.jwks_uri,
                &self.registration_endpoint,
            ]
            .into_iter()
            .all(is_on_platform);
        if is_consistent {
            Ok(())
        } else {
            Err(RegistrationRefusal::AddressMismatch)
        }
    }
}

const TOOL_NAME: &str = "MOOC.fi";
const TOOL_DESCRIPTION: &str = "Courses, exercises and exams of MOOC.fi.";

/// What we ask the platform to register. No custom parameters: `target` belongs to each link.
fn tool_configuration(app_conf: &ApplicationConfiguration) -> LtiResult<Value> {
    let launch_url = tool_launch_url(app_conf);
    let parsed = Url::parse(&launch_url).map_err(|err| {
        LtiError::new(
            LtiErrorType::Configuration,
            "BASE_URL is not a URL",
            Some(err.into()),
        )
    })?;
    let host = parsed.host_str().unwrap_or_default();
    let domain = match parsed.port() {
        Some(port) => format!("{host}:{port}"),
        None => host.to_string(),
    };
    let messages = vec![
        json!({ "type": LtiMessageType::ResourceLinkRequest }),
        json!({
            "type": LtiMessageType::DeepLinkingRequest,
            "target_link_uri": tool_deep_link_url(app_conf),
            "placements": ["ContentArea"],
        }),
    ];
    Ok(json!({
        "application_type": "web",
        "response_types": ["id_token"],
        "grant_types": ["implicit", "client_credentials"],
        "initiate_login_uri": tool_login_url(app_conf),
        "redirect_uris": [launch_url],
        // The platform shows these where its teachers pick the tool.
        "client_name": TOOL_NAME,
        "logo_uri": app_conf.public_url("/favicon.ico"),
        "description": TOOL_DESCRIPTION,
        "jwks_uri": tool_jwks_url(app_conf),
        "token_endpoint_auth_method": "private_key_jwt",
        // Without the right to read line items, none can be confirmed as the link's.
        "scope": format!("{SCOPE_SCORE} {SCOPE_LINE_ITEM_READONLY}"),
        TOOL_CONFIGURATION: {
            "domain": domain,
            "target_link_uri": launch_url,
            "claims": ["iss", "sub", "name", "given_name", "family_name", "email"],
            "messages": messages,
        },
    }))
}

#[derive(Debug, PartialEq, Eq)]
struct RegistrationAnswer {
    client_id: String,
    deployment_id: Option<String>,
}

impl RegistrationAnswer {
    fn parse(body: &[u8]) -> Result<Self, RegistrationRefusal> {
        #[derive(Deserialize)]
        struct Body {
            client_id: String,
            /// Some platforms put it here.
            deployment_id: Option<String>,
            #[serde(rename = "https://purl.imsglobal.org/spec/lti-tool-configuration")]
            lti: Option<ToolConfiguration>,
        }
        #[derive(Deserialize)]
        struct ToolConfiguration {
            deployment_id: Option<String>,
        }

        let body: Body =
            serde_json::from_slice(body).map_err(|_| RegistrationRefusal::AnswerInvalid)?;
        let deployment_id = body
            .lti
            .and_then(|lti| lti.deployment_id)
            .or(body.deployment_id)
            .filter(|id| !id.is_empty());
        let is_usable = |id: &str| {
            // Printable ASCII, as OAuth 2.0 requires of a client id.
            (1..=MAX_ID_LENGTH).contains(&id.len()) && id.bytes().all(|b| matches!(b, b' '..=b'~'))
        };
        if !is_usable(&body.client_id) || !deployment_id.as_deref().is_none_or(is_usable) {
            return Err(RegistrationRefusal::AnswerInvalid);
        }
        Ok(Self {
            client_id: body.client_id,
            deployment_id,
        })
    }
}

/// Logs no more of a failure than its kind, because the answer can hold credentials.
async fn post_registration(
    endpoint: &Url,
    registration_token: Option<&SecretString>,
    configuration: &Value,
    targets: AllowedTargets,
) -> Result<RegistrationAnswer, RegistrationRefusal> {
    let request = PostRequest {
        content_type: "application/json",
        accept: "application/json",
        bearer_token: registration_token,
        body: configuration.to_string().into_bytes(),
        timeout: REGISTRATION_TIMEOUT,
    };
    let response = post(endpoint, request, MAX_DOCUMENT_BYTES, targets)
        .await
        .map_err(|err| {
            warn!(%err, "Could not reach a platform's registration endpoint");
            RegistrationRefusal::NotAccepted
        })?;
    if !response.status.is_success() {
        warn!(status = %response.status, "A platform refused our registration");
        return Err(RegistrationRefusal::NotAccepted);
    }
    if response.is_truncated {
        return Err(RegistrationRefusal::AnswerInvalid);
    }
    RegistrationAnswer::parse(&response.body)
}

/// Fills in the draft, unless it has changed since its link was spent.
async fn store(
    pool: &PgPool,
    draft: LtiPlatformRegistration,
    configuration: PlatformConfiguration,
    answer: RegistrationAnswer,
) -> Result<(), RegistrationError> {
    let (draft_id, spent_at) = (draft.id, draft.updated_at);
    let finished = NewLtiPlatformRegistration {
        issuer: Some(configuration.issuer),
        client_id: Some(answer.client_id),
        auth_login_url: Some(configuration.authorization_endpoint.into()),
        auth_token_url: Some(configuration.token_endpoint.into()),
        token_audience: configuration.authorization_server,
        jwks_url: Some(configuration.jwks_uri.into()),
        ..draft.into()
    };
    let mut tx = pool.begin().await?;
    lti_platform_registrations::update(&mut tx, draft_id, spent_at, &finished)
        .await
        .map_err(|err| match err.error_type() {
            ModelErrorType::DatabaseConstraint { constraint, .. }
                if constraint == "lti_platform_registrations_issuer_client_id" =>
            {
                RegistrationRefusal::AlreadyRegistered.into()
            }
            _ => RegistrationError::from(err),
        })?
        .ok_or(RegistrationRefusal::LinkInvalid)?;
    if let Some(deployment_id) = &answer.deployment_id {
        lti_platform_deployments::insert(
            &mut tx,
            PKeyPolicy::Generate,
            draft_id,
            deployment_id,
            None,
        )
        .await?;
    }
    tx.commit().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLATFORM_CONFIGURATION: &str =
        "https://purl.imsglobal.org/spec/lti-platform-configuration";

    fn url(url: &str) -> Url {
        Url::parse(url).unwrap()
    }

    /// What a platform publishes, with only a few of the optional fields.
    fn moodle(root: &str) -> Value {
        json!({
            "issuer": root,
            "token_endpoint": format!("{root}/mod/lti/token.php"),
            "token_endpoint_auth_methods_supported": ["private_key_jwt"],
            "jwks_uri": format!("{root}/mod/lti/certs.php"),
            "authorization_endpoint": format!("{root}/mod/lti/auth.php"),
            "registration_endpoint": format!("{root}/mod/lti/openid-registration.php"),
            "scopes_supported": ["openid"],
            PLATFORM_CONFIGURATION: {
                "product_family_code": "moodle",
                "messages_supported": [{ "type": "LtiResourceLinkRequest" }],
            },
        })
    }

    fn check(configuration: Value, fetched_from: &str) -> Result<(), RegistrationRefusal> {
        check_allowing(configuration, fetched_from, &[])
    }

    fn check_allowing(
        configuration: Value,
        fetched_from: &str,
        allowed: &[&str],
    ) -> Result<(), RegistrationRefusal> {
        let allowed: Vec<String> = allowed.iter().map(ToString::to_string).collect();
        serde_json::from_value::<PlatformConfiguration>(configuration)
            .unwrap()
            .check_addresses(&url(fetched_from), &allowed)
    }

    /// The messages are from a real platform, with other names and addresses.
    #[test]
    fn a_recorded_registration_is_accepted() {
        let configuration = include_str!("registration/recorded_configuration.json");
        assert_eq!(
            check(
                serde_json::from_str(configuration).unwrap(),
                "https://moodle.example.com/mod/lti/openid-configuration.php"
            ),
            Ok(())
        );
        assert_eq!(
            RegistrationAnswer::parse(include_bytes!("registration/recorded_answer.json")),
            Ok(RegistrationAnswer {
                client_id: "client-1".to_string(),
                deployment_id: Some("1".to_string()),
            })
        );
    }

    #[test]
    fn a_platform_on_two_hosts_needs_the_admin_to_allow_the_second() {
        let from = "https://moodle.example.com/config";
        let second = "https://sso.moodle.example.com";
        let mut split = moodle("https://moodle.example.com");
        split["token_endpoint"] = json!(format!("{second}/token"));
        split["authorization_server"] = json!(format!("{second}/token"));
        assert_eq!(
            check(split.clone(), from),
            Err(RegistrationRefusal::AddressMismatch)
        );
        assert_eq!(check_allowing(split, from, &[second]), Ok(()));
        // Allowing an address does not let the configuration come from it.
        assert_eq!(
            check_allowing(
                moodle("https://moodle.example.com"),
                "https://sso.moodle.example.com/config",
                &[second]
            ),
            Err(RegistrationRefusal::AddressMismatch)
        );
    }

    #[test]
    fn a_bare_host_as_authorization_server_is_ignored() {
        let mut configuration = moodle("https://canvas.example.com");
        configuration["authorization_server"] = json!("canvas.example.com");
        let mut configuration: PlatformConfiguration =
            serde_json::from_value(configuration).unwrap();
        configuration
            .check_addresses(&url("https://canvas.example.com/config"), &[])
            .unwrap();
        assert_eq!(configuration.authorization_server, None);
    }

    #[test]
    fn a_configuration_under_its_issuer_is_accepted() {
        for root in [
            "https://moodle.example.com",
            "https://moodle.example.com:8443",
            "https://example.org/moodle",
        ] {
            let from = format!("{root}/mod/lti/openid-configuration.php?reg=1");
            assert_eq!(check(moodle(root), &from), Ok(()), "{root}");
        }
        let mut with_slash = moodle("https://moodle.example.com");
        with_slash["issuer"] = json!("https://moodle.example.com/");
        with_slash["authorization_server"] = json!("https://moodle.example.com/oauth");
        assert_eq!(
            check(with_slash, "https://moodle.example.com/config"),
            Ok(())
        );
    }

    #[test]
    fn a_configuration_from_elsewhere_is_refused() {
        for from in [
            "https://attacker.example.com/config",
            "https://lti.moodle.example.com/config",
            "https://moodle.example.com:8443/config",
            "http://moodle.example.com/config",
            "https://moodle.example.com/config#part",
            "https://user:pass@moodle.example.com/config",
        ] {
            let result = check(moodle("https://moodle.example.com"), from);
            assert_eq!(result, Err(RegistrationRefusal::AddressMismatch), "{from}");
        }
        for from in [
            "https://example.org/other/config",
            "https://example.org/moodle2/config",
            "https://example.org/moodle/../other/config",
        ] {
            let result = check(moodle("https://example.org/moodle"), from);
            assert_eq!(result, Err(RegistrationRefusal::AddressMismatch), "{from}");
        }
    }

    #[test]
    fn every_address_must_be_on_the_issuers_site() {
        let from = "https://moodle.example.com/config";
        for field in [
            "authorization_endpoint",
            "token_endpoint",
            "jwks_uri",
            "registration_endpoint",
            "authorization_server",
        ] {
            for address in [
                "https://other.example.com/x",
                "http://moodle.example.com/x",
                "https://moodle.example.com:444/x",
                "https://user@moodle.example.com/x",
                "javascript:alert(1)",
                "data:text/html,x",
            ] {
                let mut configuration = moodle("https://moodle.example.com");
                configuration[field] = json!(address);
                assert_eq!(
                    check(configuration, from),
                    Err(RegistrationRefusal::AddressMismatch),
                    "{field}: {address}"
                );
            }
        }
        for issuer in [
            "moodle.example.com",
            "https://moodle.example.com?a=1",
            "https://moodle.example.com#a",
            "https://user@moodle.example.com",
        ] {
            let mut configuration = moodle("https://moodle.example.com");
            configuration["issuer"] = json!(issuer);
            assert_eq!(
                check(configuration, from),
                Err(RegistrationRefusal::AddressMismatch),
                "{issuer}"
            );
        }
    }

    #[test]
    fn a_configuration_without_a_required_field_does_not_parse() {
        for field in [
            "issuer",
            "authorization_endpoint",
            "token_endpoint",
            "jwks_uri",
            "registration_endpoint",
            PLATFORM_CONFIGURATION,
        ] {
            let mut configuration = moodle("https://moodle.example.com");
            configuration.as_object_mut().unwrap().remove(field);
            assert!(
                serde_json::from_value::<PlatformConfiguration>(configuration).is_err(),
                "{field}"
            );
        }
    }

    #[test]
    fn the_tool_configuration_has_the_required_fields() {
        let mut app_conf = ApplicationConfiguration::mock_conf().unwrap();
        app_conf.base_url = "https://courses.example.com:8443/".to_string();
        let root = "https://courses.example.com:8443/api/v0/lti/tool";
        assert_eq!(
            tool_configuration(&app_conf).unwrap(),
            json!({
                "application_type": "web",
                "response_types": ["id_token"],
                "grant_types": ["implicit", "client_credentials"],
                "initiate_login_uri": format!("{root}/login"),
                "redirect_uris": [format!("{root}/launch")],
                "client_name": "MOOC.fi",
                "logo_uri": "https://courses.example.com:8443/favicon.ico",
                "description": "Courses, exercises and exams of MOOC.fi.",
                "jwks_uri": format!("{root}/jwks.json"),
                "token_endpoint_auth_method": "private_key_jwt",
                "scope": "https://purl.imsglobal.org/spec/lti-ags/scope/score https://purl.imsglobal.org/spec/lti-ags/scope/lineitem.readonly",
                "https://purl.imsglobal.org/spec/lti-tool-configuration": {
                    "domain": "courses.example.com:8443",
                    "target_link_uri": format!("{root}/launch"),
                    "claims": ["iss", "sub", "name", "given_name", "family_name", "email"],
                    "messages": [
                        { "type": "LtiResourceLinkRequest" },
                        {
                            "type": "LtiDeepLinkingRequest",
                            "target_link_uri": format!("{root}/deep-link"),
                            "placements": ["ContentArea"],
                        },
                    ],
                },
            })
        );
    }

    #[test]
    fn an_answer_needs_a_client_id_but_no_deployment_id() {
        let parse = |body: Value| RegistrationAnswer::parse(body.to_string().as_bytes());
        let answer = |deployment_id: Option<&str>| {
            Ok(RegistrationAnswer {
                client_id: "client".to_string(),
                deployment_id: deployment_id.map(str::to_string),
            })
        };
        let with_deployment = |id: Value| json!({ "client_id": "client", TOOL_CONFIGURATION: { "deployment_id": id }});

        assert_eq!(parse(with_deployment(json!("7"))), answer(Some("7")));
        assert_eq!(parse(with_deployment(json!(""))), answer(None));
        assert_eq!(parse(with_deployment(Value::Null)), answer(None));
        assert_eq!(parse(json!({ "client_id": "client" })), answer(None));
        for body in [
            json!({}),
            json!([]),
            json!({ "client_id": "" }),
            json!({ "client_id": 5 }),
            json!({ "client_id": "a\u{0}" }),
            json!({ "client_id": "a\u{202e}" }),
            json!({ "client_id": "a".repeat(MAX_ID_LENGTH + 1) }),
            with_deployment(json!("7\n")),
            with_deployment(json!({ "id": 7 })),
        ] {
            assert_eq!(
                parse(body.clone()),
                Err(RegistrationRefusal::AnswerInvalid),
                "{body}"
            );
        }
    }

    #[test]
    fn an_issuer_or_audience_that_is_not_plain_ascii_is_refused() {
        for field in ["issuer", "authorization_server"] {
            for path in ["\u{0}", "\u{202e}", "\n", "\t", " ", "ä"] {
                let mut configuration = moodle("https://moodle.example.com");
                configuration[field] = json!(format!("https://moodle.example.com/{path}"));
                assert_eq!(
                    check(configuration, "https://moodle.example.com/config"),
                    Err(RegistrationRefusal::AddressMismatch),
                    "{field}: {path:?}"
                );
            }
        }
    }
}
