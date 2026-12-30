//! What a registration must satisfy, and the values an admin copies into the other system.

use headless_lms_base::config::ApplicationConfiguration;
use headless_lms_models::lti::{
    lti_platform_registrations::NewLtiPlatformRegistration,
    lti_tool_registrations::NewLtiToolRegistration,
};
use headless_lms_utils::safe_fetch::AllowedTargets;
use headless_lms_utils::strings::{non_empty_trimmed, non_empty_trimmed_owned};
use url::Url;
use uuid::Uuid;

use super::token::GRANTABLE_SCOPES;
use crate::keys::rsa_public_key_from_pem;

/// The keys that verify what this app signs as a platform.
pub fn platform_jwks_url(app_conf: &ApplicationConfiguration) -> String {
    app_conf.public_url("/api/v0/lti/platform/jwks.json")
}

/// The page where a global admin tries a tool; the route is `controllers::lti::platform::launch`.
pub fn tool_test_launch_url(app_conf: &ApplicationConfiguration, tool_id: Uuid) -> String {
    app_conf.public_url(&format!("/api/v0/lti/platform/launch/test/{tool_id}"))
}

/// Where a platform starts a launch into this app.
pub fn tool_login_url(app_conf: &ApplicationConfiguration) -> String {
    app_conf.public_url("/api/v0/lti/tool/login")
}

/// The redirect URI of launches into this app, deep linking requests included.
pub fn tool_launch_url(app_conf: &ApplicationConfiguration) -> String {
    app_conf.public_url("/api/v0/lti/tool/launch")
}

/// Where a platform sends deep linking requests.
pub fn tool_deep_link_url(app_conf: &ApplicationConfiguration) -> String {
    app_conf.public_url("/api/v0/lti/tool/deep-link")
}

/// The keys that verify what this app signs as a tool.
pub fn tool_jwks_url(app_conf: &ApplicationConfiguration) -> String {
    app_conf.public_url("/api/v0/lti/tool/jwks.json")
}

const MAX_EXTRA_ORIGINS: usize = 100;
const MAX_ORIGIN_CHARS: usize = 255;

/// The origins an admin typed, one per entry, normalized and without duplicates or empty entries.
/// The error says what to fix.
fn normalize_origins(typed: &[String], targets: AllowedTargets) -> Result<Vec<String>, String> {
    let mut origins: Vec<String> = Vec::new();
    for text in typed.iter().map(|text| text.trim()) {
        if text.is_empty() {
            continue;
        }
        if text.chars().count() > MAX_ORIGIN_CHARS {
            return Err(format!(
                "An allowed address can be at most {MAX_ORIGIN_CHARS} characters."
            ));
        }
        require_url("Allowed address", Some(text), targets)?;
        let url = Url::parse(text).map_err(|_| "Allowed address is not a valid URL.")?;
        if url.path() != "/" || url.query().is_some() || text.contains(['*', '@']) {
            return Err(format!(
                "Allowed address can only have a scheme, host and port: {text}"
            ));
        }
        let origin = url.origin().ascii_serialization();
        if !origins.contains(&origin) {
            origins.push(origin);
        }
    }
    if origins.len() > MAX_EXTRA_ORIGINS {
        return Err(format!(
            "At most {MAX_EXTRA_ORIGINS} other addresses can be allowed."
        ));
    }
    Ok(origins)
}

/// The platform as it is stored, from what an admin typed. A draft needs no more than a name. The error
/// says what to fix.
pub fn checked_draft(
    typed: NewLtiPlatformRegistration,
    targets: AllowedTargets,
) -> Result<NewLtiPlatformRegistration, String> {
    require_name(&typed.name)?;
    Ok(NewLtiPlatformRegistration {
        name: typed.name.trim().to_string(),
        issuer: non_empty_trimmed_owned(typed.issuer),
        client_id: non_empty_trimmed_owned(typed.client_id),
        auth_login_url: non_empty_trimmed_owned(typed.auth_login_url),
        auth_token_url: non_empty_trimmed_owned(typed.auth_token_url),
        token_audience: non_empty_trimmed_owned(typed.token_audience),
        jwks_url: non_empty_trimmed_owned(typed.jwks_url),
        public_key_pem: non_empty_trimmed_owned(typed.public_key_pem),
        extra_origins: normalize_origins(&typed.extra_origins, targets)?,
    })
}

/// As [`checked_draft`], for a platform that can be active.
pub fn checked_platform(
    typed: NewLtiPlatformRegistration,
    targets: AllowedTargets,
) -> Result<NewLtiPlatformRegistration, String> {
    let platform = checked_draft(typed, targets)?;
    require_url("Issuer", platform.issuer.as_deref(), targets)?;
    require_text("Client ID", platform.client_id.as_deref())?;
    require_url(
        "Authentication request URL",
        platform.auth_login_url.as_deref(),
        targets,
    )?;
    if platform.auth_token_url.is_some() {
        require_url(
            "Access token URL",
            platform.auth_token_url.as_deref(),
            targets,
        )?;
    }
    require_one_key(
        platform.jwks_url.as_deref(),
        platform.public_key_pem.as_deref(),
        targets,
    )?;
    Ok(platform)
}

const MAX_OPERATOR_CHARS: usize = 200;

/// What an admin typed about a tool, trimmed, with blank values as `None`. The error says what to fix.
pub fn checked_tool(
    typed: NewLtiToolRegistration,
    targets: AllowedTargets,
) -> Result<NewLtiToolRegistration, String> {
    let mut redirect_uris: Vec<String> = Vec::new();
    for uri in typed
        .redirect_uris
        .iter()
        .filter_map(|uri| non_empty_trimmed(uri))
    {
        if !redirect_uris.iter().any(|known| known == uri) {
            redirect_uris.push(uri.to_string());
        }
    }
    let tool = NewLtiToolRegistration {
        name: typed.name.trim().to_string(),
        login_url: typed.login_url.trim().to_string(),
        target_link_uri: typed.target_link_uri.trim().to_string(),
        deep_linking_url: non_empty_trimmed_owned(typed.deep_linking_url),
        redirect_uris,
        jwks_url: non_empty_trimmed_owned(typed.jwks_url),
        public_key_pem: non_empty_trimmed_owned(typed.public_key_pem),
        operator_name: non_empty_trimmed_owned(typed.operator_name),
        privacy_policy_url: non_empty_trimmed_owned(typed.privacy_policy_url),
        ..typed
    };
    require_name(&tool.name)?;
    require_url("Login initiation URL", Some(&tool.login_url), targets)?;
    require_url("Target link URI", Some(&tool.target_link_uri), targets)?;
    if let Some(url) = &tool.deep_linking_url {
        require_url("Deep linking URL", Some(url), targets)?;
    }
    if tool.redirect_uris.is_empty() {
        return Err("At least one redirect URI is required.".to_string());
    }
    for uri in &tool.redirect_uris {
        require_url("Redirect URI", Some(uri), targets)?;
    }
    if let Some(scope) = tool
        .allowed_scopes
        .iter()
        .find(|scope| !GRANTABLE_SCOPES.contains(&scope.as_str()))
    {
        return Err(format!("The tool cannot be given this scope: {scope}"));
    }
    if let Some(url) = &tool.privacy_policy_url {
        require_url("Privacy policy URL", Some(url), targets)?;
    }
    // Learners read it in the notice about the tool.
    if let Some(operator) = &tool.operator_name
        && (operator.chars().count() > MAX_OPERATOR_CHARS || operator.chars().any(is_misleading))
    {
        return Err("Operator must be short and have no control characters.".to_string());
    }
    if !tool.custom_parameters.iter().all(is_writable) {
        return Err("Custom parameters must fit on a line each, as name=value.".to_string());
    }
    require_one_key(
        tool.jwks_url.as_deref(),
        tool.public_key_pem.as_deref(),
        targets,
    )?;
    Ok(tool)
}

/// Whether a custom parameter fits on a line as `name=value`, which is how forms show them.
pub fn is_writable((name, value): (&String, &String)) -> bool {
    !name.is_empty()
        && name.trim() == name
        && !name.contains('=')
        && !name.chars().chain(value.chars()).any(is_misleading)
}

/// Control characters, and those that are invisible or change the direction of the text around them.
/// Not the joiners U+200C and U+200D, which Persian and Indic names need.
pub(super) fn is_misleading(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '\u{ad}' | '\u{200b}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{3164}' | '\u{feff}'
        )
}

fn require_name(name: &str) -> Result<(), String> {
    require_text("Name", Some(name))
}

fn require_text(label: &str, value: Option<&str>) -> Result<(), String> {
    match value {
        Some(value) if !value.trim().is_empty() => Ok(()),
        _ => Err(format!("{label} is required.")),
    }
}

/// HTTPS, or also HTTP where local targets are allowed. Fragments and credentials are refused.
pub(super) fn require_url(
    label: &str,
    value: Option<&str>,
    targets: AllowedTargets,
) -> Result<(), String> {
    require_text(label, value)?;
    let url = Url::parse(value.unwrap_or_default())
        .map_err(|_| format!("{label} is not a valid URL."))?;
    let scheme_allowed =
        url.scheme() == "https" || (url.scheme() == "http" && targets == AllowedTargets::AlsoLocal);
    if !scheme_allowed {
        return Err(format!("{label} must use https."));
    }
    if url.host_str().is_none()
        || url.fragment().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err(format!("{label} is not a valid URL."));
    }
    Ok(())
}

fn require_one_key(
    jwks_url: Option<&str>,
    public_key_pem: Option<&str>,
    targets: AllowedTargets,
) -> Result<(), String> {
    match (jwks_url, public_key_pem) {
        (Some(url), None) => require_url("Key set URL", Some(url), targets),
        (None, Some(pem)) => rsa_public_key_from_pem(pem)
            .map(|_| ())
            .map_err(|_| "The public key is not an RSA public key in PEM format.".to_string()),
        _ => Err("Give either a key set URL or a public key.".to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::ags;

    const PEM: &str = include_str!("../keys_test_public_key.pem");

    fn platform() -> NewLtiPlatformRegistration {
        NewLtiPlatformRegistration {
            name: "Moodle".to_string(),
            issuer: Some("https://moodle.example.com".to_string()),
            client_id: Some("abc".to_string()),
            auth_login_url: Some("https://moodle.example.com/auth".to_string()),
            auth_token_url: Some("https://moodle.example.com/token".to_string()),
            jwks_url: Some("https://moodle.example.com/jwks".to_string()),
            ..Default::default()
        }
    }

    fn tool() -> NewLtiToolRegistration {
        NewLtiToolRegistration {
            name: "Tool".to_string(),
            login_url: "https://tool.example.com/login".to_string(),
            target_link_uri: "https://tool.example.com/launch".to_string(),
            redirect_uris: vec!["https://tool.example.com/launch".to_string()],
            public_key_pem: Some(PEM.trim().to_string()),
            ..Default::default()
        }
    }

    #[test]
    fn extra_origins_are_normalized_or_refused() {
        let normalize = |lines: &[&str]| {
            let typed: Vec<String> = lines.iter().map(|line| line.to_string()).collect();
            normalize_origins(&typed, AllowedTargets::PublicHttps)
        };
        assert_eq!(
            normalize(&[
                " HTTPS://School.Example.com:443/ ",
                "",
                "https://school.example.com",
                "https://other.example.com:8443",
            ]),
            Ok(vec![
                "https://school.example.com".to_string(),
                "https://other.example.com:8443".to_string()
            ])
        );
        for line in [
            "school.example.com",
            "http://school.example.com",
            "https://school.example.com/lms",
            "https://school.example.com?a=1",
            "https://school.example.com#a",
            "https://user@school.example.com",
            "https://*.school.example.com",
        ] {
            assert!(normalize(&[line]).is_err(), "{line}");
        }
        let many: Vec<String> = (0..=MAX_EXTRA_ORIGINS)
            .map(|i| format!("https://{i}.example.com"))
            .collect();
        assert!(normalize_origins(&many, AllowedTargets::PublicHttps).is_err());
    }

    #[test]
    fn complete_registrations_pass() {
        let typed = NewLtiPlatformRegistration {
            name: " Moodle ".to_string(),
            client_id: Some("abc\n".to_string()),
            public_key_pem: Some(" ".to_string()),
            ..platform()
        };
        assert_eq!(
            checked_platform(typed, AllowedTargets::PublicHttps),
            Ok(platform())
        );
        let takes_no_scores = NewLtiPlatformRegistration {
            auth_token_url: None,
            ..platform()
        };
        assert_eq!(
            checked_platform(takes_no_scores.clone(), AllowedTargets::PublicHttps),
            Ok(takes_no_scores)
        );
        let typed = NewLtiToolRegistration {
            login_url: " https://tool.example.com/login\n".to_string(),
            redirect_uris: [
                " ",
                "https://tool.example.com/launch",
                "https://tool.example.com/launch ",
            ]
            .map(str::to_string)
            .into(),
            operator_name: Some(" ".to_string()),
            ..tool()
        };
        assert_eq!(checked_tool(typed, AllowedTargets::PublicHttps), Ok(tool()));
    }

    #[test]
    fn plain_http_needs_local_targets() {
        let mut new = tool();
        new.login_url = "http://localhost:3000/login".to_string();
        assert!(checked_tool(new.clone(), AllowedTargets::PublicHttps).is_err());
        assert!(checked_tool(new, AllowedTargets::AlsoLocal).is_ok());
    }

    #[test]
    fn exactly_one_usable_key_is_required() {
        for (jwks_url, pem) in [
            (None, None),
            (Some("https://tool.example.com/jwks"), Some(PEM)),
            (None, Some("-----BEGIN PUBLIC KEY-----\nnope")),
            (Some("not a url"), None),
        ] {
            let mut new = tool();
            new.jwks_url = jwks_url.map(str::to_string);
            new.public_key_pem = pem.map(str::to_string);
            assert!(checked_tool(new, AllowedTargets::PublicHttps).is_err());
        }
    }

    #[test]
    fn tools_need_redirect_uris_without_fragments() {
        let mut new = tool();
        new.redirect_uris.clear();
        assert!(checked_tool(new, AllowedTargets::PublicHttps).is_err());
        let mut new = tool();
        new.redirect_uris = vec!["https://tool.example.com/#x".to_string()];
        assert!(checked_tool(new, AllowedTargets::PublicHttps).is_err());
    }

    #[test]
    fn a_tool_gets_only_offered_scopes() {
        for (scope, is_offered) in [
            (ags::SCOPE_LINE_ITEM_READONLY, true),
            (ags::SCOPE_SCORE, true),
            (ags::SCOPE_LINE_ITEM, false),
            ("everything", false),
        ] {
            let mut new = tool();
            new.allowed_scopes = vec![scope.to_string()];
            let checked = checked_tool(new, AllowedTargets::PublicHttps);
            assert_eq!(checked.is_ok(), is_offered, "{scope}");
        }
    }

    #[test]
    fn a_privacy_policy_must_be_a_usable_link() {
        for (url, is_valid) in [
            ("https://tool.example.com/privacy", true),
            ("http://tool.example.com/privacy", false),
            ("javascript:alert(1)", false),
        ] {
            let mut new = tool();
            new.privacy_policy_url = Some(url.to_string());
            let checked = checked_tool(new, AllowedTargets::PublicHttps);
            assert_eq!(checked.is_ok(), is_valid, "{url}");
        }
    }

    #[test]
    fn an_operator_is_short_and_plain() {
        for (operator, is_valid) in [
            ("Työkalu Oy & Co.".to_string(), true),
            ("a".repeat(MAX_OPERATOR_CHARS), true),
            ("a".repeat(MAX_OPERATOR_CHARS + 1), false),
            ("Tool\nLtd".to_string(), false),
            ("Tool\u{202e}Ltd".to_string(), false),
        ] {
            let mut new = tool();
            new.operator_name = Some(operator.clone());
            let checked = checked_tool(new, AllowedTargets::PublicHttps);
            assert_eq!(checked.is_ok(), is_valid, "{operator:?}");
        }
    }

    /// The admin form shows one per line, so nothing may look like another parameter there.
    #[test]
    fn custom_parameters_fit_on_a_line_each() {
        for (name, value, is_valid) in [
            ("tenant", "a=b, c", true),
            ("tenant", "", true),
            ("", "1", false),
            (" tenant", "1", false),
            ("a=b", "1", false),
            ("a\nb", "1", false),
            ("tenant", "1\nuser=2", false),
            ("tenant", "\u{202e}1", false),
            ("ten\u{200b}ant", "1", false),
            ("ten\u{ad}ant", "1", false),
            ("tenant", "\u{3164}", false),
            ("tenant", "\u{645}\u{6cc}\u{200c}\u{62e}", true),
            ("tenant", "\0", false),
        ] {
            let mut new = tool();
            new.custom_parameters = [(name.to_string(), value.to_string())].into();
            let checked = checked_tool(new, AllowedTargets::PublicHttps);
            assert_eq!(checked.is_ok(), is_valid, "{name:?} {value:?}");
        }
    }

    #[test]
    fn a_pasted_private_key_is_refused() {
        let private_key = include_str!("../protocol/validation/test_other_key.pem");
        let mut new_tool = tool();
        new_tool.jwks_url = None;
        new_tool.public_key_pem = Some(private_key.to_string());
        assert!(checked_tool(new_tool, AllowedTargets::PublicHttps).is_err());
        let mut new_platform = platform();
        new_platform.jwks_url = None;
        new_platform.public_key_pem = Some(private_key.to_string());
        assert!(checked_platform(new_platform, AllowedTargets::PublicHttps).is_err());
    }
}
