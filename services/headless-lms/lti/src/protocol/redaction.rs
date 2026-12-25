//! What the launch log may keep of a launch message.

use serde_json::{Map, Value};
use url::Url;

use super::claims::LaunchClaims;

const CUSTOM: &str = "https://purl.imsglobal.org/spec/lti/claim/custom";
/// Stands in for the value of every custom parameter.
const REDACTED: &str = "[redacted]";

/// The kept fields that hold the URL of a service. The query can tell which column it is.
const SERVICE_URL_FIELDS: &[&str] = &["lineitems", "lineitem"];

/// The kept fields that hold the way back for the browser. Some platforms put the person's session key
/// (`sesskey`) in the query.
const RETURN_URL_FIELDS: &[&str] = &["return_url", "deep_link_return_url"];

/// The claims to keep, and which of their fields when the claim is an object. `custom` is apart,
/// because its fields are named by the sender.
const KEPT_CLAIMS: &[(&str, &[&str])] = &[
    ("iss", &[]),
    ("aud", &[]),
    ("sub", &[]),
    (
        "https://purl.imsglobal.org/spec/lti/claim/deployment_id",
        &[],
    ),
    (
        "https://purl.imsglobal.org/spec/lti/claim/message_type",
        &[],
    ),
    ("https://purl.imsglobal.org/spec/lti/claim/version", &[]),
    ("https://purl.imsglobal.org/spec/lti/claim/roles", &[]),
    (
        "https://purl.imsglobal.org/spec/lti/claim/context",
        &["id", "label", "title", "type"],
    ),
    (
        "https://purl.imsglobal.org/spec/lti/claim/resource_link",
        &["id", "title", "description"],
    ),
    (
        "https://purl.imsglobal.org/spec/lti/claim/launch_presentation",
        &["document_target", "locale", "return_url"],
    ),
    (
        "https://purl.imsglobal.org/spec/lti/claim/tool_platform",
        &["guid", "name", "product_family_code", "version"],
    ),
    (
        "https://purl.imsglobal.org/spec/lti-ags/claim/endpoint",
        &["scope", "lineitems", "lineitem"],
    ),
    // Without `data`: it is opaque, so it could hold anything.
    (
        "https://purl.imsglobal.org/spec/lti-dl/claim/deep_linking_settings",
        &[
            "deep_link_return_url",
            "accept_types",
            "accept_presentation_document_targets",
            "accept_multiple",
            "accept_lineitem",
        ],
    ),
];

/// The allowlisted claims under their names on the wire. Custom parameters keep only their names:
/// a value can be anything, such as a substituted username or an API key.
pub(crate) fn redacted_claims(claims: &LaunchClaims) -> Value {
    let Ok(Value::Object(mut all)) = serde_json::to_value(claims) else {
        return Value::Object(Map::new());
    };
    let mut kept = Map::new();
    for (name, fields) in KEPT_CLAIMS {
        match all.remove(*name) {
            Some(Value::Object(mut claim)) => {
                claim.retain(|field, value| {
                    fields.contains(&field.as_str()) && strip_url_secrets(field, value)
                });
                kept.insert((*name).to_string(), Value::Object(claim));
            }
            Some(claim) => {
                kept.insert((*name).to_string(), claim);
            }
            None => {}
        }
    }
    let custom: Map<String, Value> = claims
        .custom
        .keys()
        .map(|name| (name.clone(), Value::from(REDACTED)))
        .collect();
    if !custom.is_empty() {
        kept.insert(CUSTOM.to_string(), Value::Object(custom));
    }
    Value::Object(kept)
}

/// Removes the user and password from a URL field, and the query and fragment from a return URL. False
/// if such a field holds no URL that can have a user. Leaves other fields alone.
fn strip_url_secrets(field: &str, value: &mut Value) -> bool {
    let is_return_url = RETURN_URL_FIELDS.contains(&field);
    if !is_return_url && !SERVICE_URL_FIELDS.contains(&field) {
        return true;
    }
    let Some(mut url) = value.as_str().and_then(|url| Url::parse(url).ok()) else {
        return false;
    };
    if url.set_username("").is_err() || url.set_password(None).is_err() {
        return false;
    }
    if is_return_url {
        url.set_query(None);
        url.set_fragment(None);
    }
    *value = Value::from(String::from(url));
    true
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// Every personal value contains this.
    const MARK: &str = "zqx";

    fn claim(name: &str) -> String {
        format!("https://purl.imsglobal.org/spec/lti/claim/{name}")
    }

    /// Claims that must not survive at all.
    fn dropped_claims() -> Map<String, Value> {
        let claims = json!({
            "azp": "client-1",
            "nonce": "nonce-1",
            "iat": 1,
            "exp": 2,
            "name": "Zqxa Zqxb",
            "given_name": "Zqxa",
            "family_name": "Zqxb",
            "middle_name": "zqx",
            "nickname": "zqx",
            "preferred_username": "zqx",
            "email": "zqx@example.com",
            "email_verified": "zqx",
            "picture": "https://lms.example.com/zqx.png",
            "phone_number": "zqx",
            "address": { "formatted": "zqx" },
            "https://vendor.example.com/claim/person": { "name": "zqx" },
            "https://purl.imsglobal.org/spec/lti/claim/lis": { "person_sourcedid": "zqx" },
            "https://purl.imsglobal.org/spec/lti/claim/ext": { "user_username": "zqx" },
            "https://purl.imsglobal.org/spec/lti/claim/role_scope_mentor": ["zqx"],
            claim("for_user"): { "user_id": "zqx", "name": "zqx", "email": "zqx@example.com" },
            claim("target_link_uri"): "https://tool.example.com/zqx",
        });
        claims.as_object().unwrap().clone()
    }

    /// A launch with personal data in every place a platform can put it.
    fn launch() -> Value {
        let mut claims = json!({
            "iss": "https://lms.example.com",
            "aud": ["client-1"],
            "sub": "42",
            claim("message_type"): "LtiDeepLinkingRequest",
            claim("version"): "1.3.0",
            claim("deployment_id"): "1",
            claim("roles"): ["http://purl.imsglobal.org/vocab/lis/v2/membership#Learner"],
            claim("context"): { "id": "2", "label": "C1", "title": "Course", "owner": "zqx" },
            claim("resource_link"): { "id": "7", "title": "Exam", "author": "zqx" },
            claim("custom"): {
                "target": "exam:x",
                "first": "zqxa",
                "contact": "other.zqx@example.com",
                "username": "zqx1",
                "api_key": "zqx-secret",
                "count": 3,
            },
            claim("launch_presentation"): { "locale": "fi", "user": "zqx" },
            claim("tool_platform"): { "guid": "g", "name": "LMS", "contact_email": "zqx@example.com" },
            "https://purl.imsglobal.org/spec/lti-dl/claim/deep_linking_settings": {
                "deep_link_return_url": "https://lms.example.com/deep-link",
                "accept_types": ["ltiResourceLink"],
                "accept_presentation_document_targets": ["window"],
                "data": "zqx",
            },
            "https://purl.imsglobal.org/spec/lti-ags/claim/endpoint": {
                "scope": ["score"], "lineitem": "https://lms.example.com/lineitem", "user": "zqx"
            },
        });
        claims.as_object_mut().unwrap().extend(dropped_claims());
        claims
    }

    fn redact(claims: Value) -> Value {
        redacted_claims(&serde_json::from_value(claims).unwrap())
    }

    #[test]
    fn only_the_allowlist_survives() {
        let redacted = redact(launch());
        assert_eq!(
            redacted,
            json!({
                "iss": "https://lms.example.com",
                "aud": ["client-1"],
                "sub": "42",
                claim("message_type"): "LtiDeepLinkingRequest",
                claim("version"): "1.3.0",
                claim("deployment_id"): "1",
                claim("roles"): ["http://purl.imsglobal.org/vocab/lis/v2/membership#Learner"],
                claim("context"): { "id": "2", "label": "C1", "title": "Course" },
                claim("resource_link"): { "id": "7", "title": "Exam" },
                claim("custom"): {
                    "target": REDACTED,
                    "first": REDACTED,
                    "contact": REDACTED,
                    "username": REDACTED,
                    "api_key": REDACTED,
                    "count": REDACTED,
                },
                claim("launch_presentation"): { "locale": "fi" },
                claim("tool_platform"): { "guid": "g", "name": "LMS" },
                "https://purl.imsglobal.org/spec/lti-dl/claim/deep_linking_settings": {
                    "deep_link_return_url": "https://lms.example.com/deep-link",
                    "accept_types": ["ltiResourceLink"],
                    "accept_presentation_document_targets": ["window"],
                },
                "https://purl.imsglobal.org/spec/lti-ags/claim/endpoint": {
                    "scope": ["score"], "lineitem": "https://lms.example.com/lineitem"
                },
            })
        );
        assert!(!redacted.to_string().to_lowercase().contains(MARK));
    }

    #[test]
    fn custom_values_are_dropped_when_the_platform_claims_no_name() {
        let mut claims = launch();
        for name in ["name", "given_name", "family_name", "email"] {
            claims.as_object_mut().unwrap().remove(name);
        }
        let redacted = redact(claims);
        assert_eq!(redacted[claim("custom")]["first"], REDACTED);
        assert!(!redacted.to_string().to_lowercase().contains(MARK));
    }

    #[test]
    fn a_launch_without_custom_parameters_gets_none() {
        let mut claims = launch();
        claims.as_object_mut().unwrap().remove(&claim("custom"));
        assert!(redact(claims).get(claim("custom")).is_none());
    }

    /// Every kept URL and the claim it is in.
    const URLS: [(&str, &str); 4] = [
        (
            "https://purl.imsglobal.org/spec/lti/claim/launch_presentation",
            "return_url",
        ),
        (
            "https://purl.imsglobal.org/spec/lti-ags/claim/endpoint",
            "lineitems",
        ),
        (
            "https://purl.imsglobal.org/spec/lti-ags/claim/endpoint",
            "lineitem",
        ),
        (
            "https://purl.imsglobal.org/spec/lti-dl/claim/deep_linking_settings",
            "deep_link_return_url",
        ),
    ];

    #[test]
    fn urls_lose_their_user_info_and_return_urls_their_query_too() {
        for (name, field) in URLS {
            for user_info in ["zqx:zqx-secret@", "zqx@", ":zqx-secret@", ""] {
                let mut claims = launch();
                claims[name][field] = json!(format!(
                    "https://{user_info}lms.example.com:8443/a/b?type_id=1&c=2#part"
                ));
                let expected = match field {
                    "return_url" | "deep_link_return_url" => "https://lms.example.com:8443/a/b",
                    _ => "https://lms.example.com:8443/a/b?type_id=1&c=2#part",
                };
                assert_eq!(
                    redact(claims)[name][field],
                    expected,
                    "{field} with {user_info}"
                );
            }
        }
    }

    #[test]
    fn values_that_are_not_urls_with_a_host_are_dropped() {
        for (name, field) in URLS {
            for value in [
                "zqx:zqx-secret@lms.example.com/a",
                "//zqx:zqx@lms.example.com",
                "zqx",
                "",
            ] {
                let mut claims = launch();
                claims[name][field] = json!(value);
                let redacted = redact(claims);
                assert!(redacted[name].get(field).is_none(), "{field}: {value}");
                assert!(!redacted.to_string().contains(MARK));
            }
        }
    }
}
