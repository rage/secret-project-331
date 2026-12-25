//! Deep Linking 2.0.

use std::collections::BTreeMap;

use headless_lms_utils::secret_string::serialize_exposed_option;
use secrecy::SecretString;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

use super::claims::{JwtClaims, custom_parameters};
use super::message_type::LtiMessageType;

/// The `accept_types` and content item type of a link that launches the tool.
pub const LTI_RESOURCE_LINK: &str = "ltiResourceLink";

/// The `deep_linking_settings` claim of a request.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeepLinkingSettings {
    pub deep_link_return_url: String,
    pub accept_types: Vec<String>,
    pub accept_presentation_document_targets: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accept_multiple: Option<bool>,
    /// Whether the platform reads `lineItem` of the returned items.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accept_lineitem: Option<bool>,
    /// Opaque to the tool, which must send it back unchanged. Our own is a one-time code.
    #[serde(
        default,
        serialize_with = "serialize_exposed_option",
        skip_serializing_if = "Option::is_none"
    )]
    pub data: Option<SecretString>,
}

/// The claims of an `LtiDeepLinkingResponse`. The tool issues it: `iss` is the client id and `aud`
/// the platform's issuer. The platform reads the items as [`ReceivedItem`].
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(bound(deserialize = "I: Deserialize<'de>"))]
pub struct DeepLinkingResponseClaims<I = ContentItem> {
    #[serde(flatten)]
    pub jwt: JwtClaims,
    #[serde(rename = "https://purl.imsglobal.org/spec/lti/claim/message_type")]
    pub message_type: LtiMessageType,
    #[serde(rename = "https://purl.imsglobal.org/spec/lti/claim/version")]
    pub version: String,
    #[serde(rename = "https://purl.imsglobal.org/spec/lti/claim/deployment_id")]
    pub deployment_id: String,
    /// Must equal the `data` of the request.
    #[serde(
        rename = "https://purl.imsglobal.org/spec/lti-dl/claim/data",
        default,
        serialize_with = "serialize_exposed_option",
        skip_serializing_if = "Option::is_none"
    )]
    pub data: Option<SecretString>,
    /// Empty when the user picked nothing.
    #[serde(
        rename = "https://purl.imsglobal.org/spec/lti-dl/claim/content_items",
        default = "Vec::new",
        deserialize_with = "null_as_empty"
    )]
    pub content_items: Vec<I>,
    /// Text to show to the user.
    #[serde(
        rename = "https://purl.imsglobal.org/spec/lti-dl/claim/msg",
        default,
        deserialize_with = "text_or_nothing",
        skip_serializing_if = "Option::is_none"
    )]
    pub msg: Option<String>,
    #[serde(
        rename = "https://purl.imsglobal.org/spec/lti-dl/claim/log",
        default,
        deserialize_with = "text_or_nothing",
        skip_serializing_if = "Option::is_none"
    )]
    pub log: Option<String>,
    /// Text to show to the user about a failure.
    #[serde(
        rename = "https://purl.imsglobal.org/spec/lti-dl/claim/errormsg",
        default,
        deserialize_with = "text_or_nothing",
        skip_serializing_if = "Option::is_none"
    )]
    pub errormsg: Option<String>,
    #[serde(
        rename = "https://purl.imsglobal.org/spec/lti-dl/claim/errorlog",
        default,
        deserialize_with = "text_or_nothing",
        skip_serializing_if = "Option::is_none"
    )]
    pub errorlog: Option<String>,
}

fn null_as_empty<'de, D: Deserializer<'de>, I: Deserialize<'de>>(
    deserializer: D,
) -> Result<Vec<I>, D::Error> {
    Ok(Option::deserialize(deserializer)?.unwrap_or_default())
}

/// The messages change nothing, so an odd one is left out and does not fail the response.
fn text_or_nothing<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<String>, D::Error> {
    match Value::deserialize(deserializer)? {
        Value::String(text) => Ok(Some(text)),
        _ => Ok(None),
    }
}

/// An item as the platform reads it: only the fields it uses, so that nothing else can fail it.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub(crate) struct ReceivedItem {
    #[serde(rename = "type")]
    pub item_type: String,
    pub url: Option<String>,
    pub title: Option<String>,
    /// May contain HTML from the other system: show it as plain text.
    pub text: Option<String>,
    #[serde(default, deserialize_with = "custom_parameters")]
    pub custom: BTreeMap<String, String>,
    pub window: Option<Value>,
    pub iframe: Option<Value>,
}

/// Something the user picked in the tool.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum ContentItem {
    #[serde(rename = "ltiResourceLink")]
    LtiResourceLink(Box<LtiResourceLinkItem>),
}

/// A link that launches the tool, with the fields that this app sends.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LtiResourceLinkItem {
    /// The tool's default launch URL if absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// May contain HTML from the other system: show it as plain text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window: Option<ItemWindow>,
    #[serde(
        default,
        deserialize_with = "custom_parameters",
        skip_serializing_if = "BTreeMap::is_empty"
    )]
    pub custom: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line_item: Option<ItemLineItem>,
}

/// The window that the platform should open the link in.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemWindow {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window_features: Option<String>,
}

/// The line item the platform should create with the link.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemLineItem {
    /// The item's title if absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    pub score_maximum: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resource_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tag: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grades_released: Option<bool>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_response_round_trips_with_full_claim_names() {
        let json = json!({
            "iss": "client-1",
            "aud": "https://lms.example",
            "exp": 1600,
            "iat": 1000,
            "nonce": "n",
            "https://purl.imsglobal.org/spec/lti/claim/message_type": "LtiDeepLinkingResponse",
            "https://purl.imsglobal.org/spec/lti/claim/version": "1.3.0",
            "https://purl.imsglobal.org/spec/lti/claim/deployment_id": "1",
            "https://purl.imsglobal.org/spec/lti-dl/claim/data": "opaque",
            "https://purl.imsglobal.org/spec/lti-dl/claim/content_items": [{
                "type": "ltiResourceLink",
                "url": "https://tool.example/launch",
                "title": "Exam",
                "custom": { "target": "exam:1" },
                "lineItem": { "scoreMaximum": 10.0, "resourceId": "r" },
            }],
        });
        let claims: DeepLinkingResponseClaims = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(claims.jwt.iss, "client-1");
        assert_eq!(serde_json::to_value(claims).unwrap(), json);
    }

    #[test]
    fn the_platform_ignores_what_it_does_not_use() {
        let response = |items: Value, message: Value| {
            serde_json::from_value::<DeepLinkingResponseClaims<ReceivedItem>>(json!({
                "iss": "client-1",
                "aud": "https://lms.example",
                "exp": 1600,
                "iat": 1000,
                "https://purl.imsglobal.org/spec/lti/claim/message_type": "LtiDeepLinkingResponse",
                "https://purl.imsglobal.org/spec/lti/claim/version": "1.3.0",
                "https://purl.imsglobal.org/spec/lti/claim/deployment_id": "1",
                "https://purl.imsglobal.org/spec/lti-dl/claim/content_items": items,
                "https://purl.imsglobal.org/spec/lti-dl/claim/msg": message,
            }))
        };
        for odd in [json!([]), json!("600"), json!(-1), json!({}), Value::Null] {
            let item = json!({
                "type": "ltiResourceLink",
                "title": "Simulation",
                "icon": odd,
                "thumbnail": { "url": odd, "width": "60px" },
                "window": odd,
                "iframe": { "width": odd },
                "lineItem": { "scoreMaximum": "10", "resourceId": odd },
                "available": { "startDateTime": "tomorrow" },
                "submission": odd,
                "vendor": odd,
            });
            let read = response(json!([item]), odd.clone()).unwrap().content_items;
            assert_eq!(read[0].title.as_deref(), Some("Simulation"), "{odd}");
            assert_eq!(read[0].window.is_some(), !odd.is_null(), "{odd}");
        }
        assert_eq!(
            response(Value::Null, Value::Null).unwrap().content_items,
            []
        );
        assert!(
            response(
                json!([{ "type": "ltiResourceLink", "title": 1 }]),
                Value::Null
            )
            .is_err()
        );
    }
}
