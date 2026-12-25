use headless_lms_utils::secret_string::expose_option;
use jsonwebtoken::EncodingKey;
use serde_json::json;

use super::super::roles::LtiClaimedRole;
use super::*;

// Made for these tests and used nowhere else.
const PLATFORM_KEY: &[u8] = include_bytes!("test_platform_key.pem");
const OTHER_KEY: &[u8] = include_bytes!("test_other_key.pem");

const NOW: i64 = 1_800_000_000;
const KID: &str = "platform-key";

const MESSAGE_TYPE: &str = "https://purl.imsglobal.org/spec/lti/claim/message_type";
const VERSION: &str = "https://purl.imsglobal.org/spec/lti/claim/version";
const DEPLOYMENT_ID: &str = "https://purl.imsglobal.org/spec/lti/claim/deployment_id";
const TARGET_LINK_URI: &str = "https://purl.imsglobal.org/spec/lti/claim/target_link_uri";
const RESOURCE_LINK: &str = "https://purl.imsglobal.org/spec/lti/claim/resource_link";
const ROLES: &str = "https://purl.imsglobal.org/spec/lti/claim/roles";
const CONTEXT: &str = "https://purl.imsglobal.org/spec/lti/claim/context";
const CUSTOM: &str = "https://purl.imsglobal.org/spec/lti/claim/custom";
const PRESENTATION: &str = "https://purl.imsglobal.org/spec/lti/claim/launch_presentation";
const TOOL_PLATFORM: &str = "https://purl.imsglobal.org/spec/lti/claim/tool_platform";
const DEEP_LINKING_SETTINGS: &str =
    "https://purl.imsglobal.org/spec/lti-dl/claim/deep_linking_settings";
const AGS: &str = "https://purl.imsglobal.org/spec/lti-ags/claim/endpoint";

/// A resource link launch with the claims a platform usually sends.
fn launch() -> Value {
    json!({
        "iss": "https://lms.example.com",
        "aud": "client-1",
        "sub": "42",
        "nonce": "nonce-1",
        "iat": NOW,
        "exp": NOW + 60,
        "name": "Ada Lovelace",
        "given_name": "Ada",
        "family_name": "Lovelace",
        "email": "ada@example.com",
        MESSAGE_TYPE: "LtiResourceLinkRequest",
        VERSION: "1.3.0",
        DEPLOYMENT_ID: "1",
        TARGET_LINK_URI: "https://tool.example.com/launch",
        RESOURCE_LINK: { "id": "7", "title": "Exam", "description": null },
        ROLES: ["http://purl.imsglobal.org/vocab/lis/v2/membership#Learner"],
        CONTEXT: { "id": "2", "label": "C1", "title": "Course", "type": ["CourseSection"] },
        CUSTOM: { "target": "exam:x", "count": 3, "nested": {}, "nothing": null },
        PRESENTATION: { "locale": "en", "document_target": "window",
                        "return_url": "https://lms.example.com/return" },
        TOOL_PLATFORM: { "guid": "lms.example.com", "name": "Example LMS" },
        AGS: { "scope": ["https://purl.imsglobal.org/spec/lti-ags/scope/score"],
               "lineitem": "https://lms.example.com/1/lineitem?type_id=1" },
    })
}

fn deep_linking() -> Value {
    with(
        without(launch(), RESOURCE_LINK),
        &[
            (MESSAGE_TYPE, json!("LtiDeepLinkingRequest")),
            (
                DEEP_LINKING_SETTINGS,
                json!({
                    "deep_link_return_url": "https://lms.example.com/deep-link",
                    "accept_types": ["ltiResourceLink"],
                    "accept_presentation_document_targets": ["window"],
                    "accept_multiple": true,
                    "data": "opaque",
                }),
            ),
        ],
    )
}

fn with(mut claims: Value, changes: &[(&str, Value)]) -> Value {
    for (name, value) in changes {
        claims[*name] = value.clone();
    }
    claims
}

fn without(mut claims: Value, name: &str) -> Value {
    claims.as_object_mut().unwrap().remove(name);
    claims
}

fn header(kid: Option<&str>) -> Header {
    let mut header = Header::new(Algorithm::RS256);
    header.kid = kid.map(str::to_string);
    header
}

fn sign_with(header: &Header, claims: &Value, pem: &[u8]) -> String {
    let key = EncodingKey::from_rsa_pem(pem).unwrap();
    jsonwebtoken::encode(header, claims, &key).unwrap()
}

fn sign(claims: &Value) -> String {
    sign_with(&header(Some(KID)), claims, PLATFORM_KEY)
}

fn jwk(kid: &str, pem: &[u8]) -> Jwk {
    let key = EncodingKey::from_rsa_pem(pem).unwrap();
    let mut jwk = Jwk::from_encoding_key(&key, Algorithm::RS256).unwrap();
    jwk.common.key_id = Some(kid.to_string());
    jwk
}

fn key_set() -> JwkSet {
    JwkSet {
        keys: vec![jwk("other-key", OTHER_KEY), jwk(KID, PLATFORM_KEY)],
    }
}

fn validate(token: &str) -> Result<ValidatedLaunch, LtiErrorCode> {
    validate_with(token, &key_set())
}

fn validate_with(token: &str, keys: &JwkSet) -> Result<ValidatedLaunch, LtiErrorCode> {
    let deployment_ids = ["1".to_string(), "2".to_string()];
    let expected = Expected {
        issuer: "https://lms.example.com",
        client_id: "client-1",
        nonce: &"nonce-1".into(),
        deployment_ids: &deployment_ids,
    };
    validate_payload_at(&verify_signature(&token.into(), keys)?, &expected, NOW)
}

#[track_caller]
fn assert_rejected(claims: &Value, code: LtiErrorCode) {
    assert_eq!(validate(&sign(claims)).err(), Some(code));
}

#[track_caller]
fn assert_accepted(claims: &Value) {
    assert_eq!(validate(&sign(claims)).err(), None);
}

#[test]
fn a_valid_launch_gives_its_claims() {
    let launch = validate(&sign(&launch())).unwrap();
    assert_eq!(launch.message_type, LtiMessageType::ResourceLinkRequest);
    assert_eq!(launch.deployment_id, "1");
    assert_eq!(launch.sub.as_deref(), Some("42"));
    assert_eq!(launch.roles, [LtiClaimedRole::Learner]);
    let link = launch.resource_link.unwrap();
    assert_eq!(
        (link.id.as_str(), link.title.as_deref()),
        ("7", Some("Exam"))
    );
    assert_eq!(launch.context.unwrap().id.as_str(), "2");
    assert_eq!(
        launch.custom.into_iter().collect::<Vec<_>>(),
        [
            ("count".to_string(), "3".to_string()),
            ("target".to_string(), "exam:x".to_string()),
        ]
    );
    assert_eq!(
        launch.return_url.as_deref(),
        Some("https://lms.example.com/return")
    );
    assert_eq!(launch.locale.as_deref(), Some("en"));
    assert_eq!(launch.platform_name.as_deref(), Some("Example LMS"));
    assert_eq!(
        expose_option(&launch.identity.email),
        Some("ada@example.com")
    );
    assert_eq!(
        launch.ags.unwrap().lineitem.as_deref(),
        Some("https://lms.example.com/1/lineitem?type_id=1")
    );
    assert!(launch.deep_linking_settings.is_none());
    assert_eq!(launch.redacted_claims["sub"], "42");
    assert!(launch.redacted_claims.get("name").is_none());
}

/// The claims are from a real platform, with other names and addresses.
#[test]
fn a_recorded_launch_is_valid() {
    let claims: Value = serde_json::from_str(include_str!("recorded_launch.json")).unwrap();
    let expected = Expected {
        issuer: "https://moodle.example.com",
        client_id: "client-1",
        nonce: &"nonce-1".into(),
        deployment_ids: &["1".to_string()],
    };
    let now = claims["iat"].as_i64().unwrap();
    let payload = verify_signature(&sign(&claims).into(), &key_set()).unwrap();
    let launch = validate_payload_at(&payload, &expected, now).unwrap();

    assert_eq!(launch.message_type, LtiMessageType::ResourceLinkRequest);
    assert_eq!(launch.sub.as_deref(), Some("5"));
    assert_eq!(launch.roles, [LtiClaimedRole::Learner]);
    assert_eq!(launch.resource_link.unwrap().id.as_str(), "2");
    assert_eq!(launch.context.unwrap().id.as_str(), "2");
    assert_eq!(launch.platform_name.as_deref(), Some("trial"));
    assert_eq!(expose_option(&launch.identity.name), Some("Leo Lukija"));
    assert_eq!(
        launch.ags.unwrap().lineitem.as_deref(),
        Some("https://moodle.example.com/mod/lti/services.php/2/lineitems/3/lineitem?type_id=1")
    );
}

#[test]
fn the_public_entry_point_uses_the_current_time() {
    let now = Utc::now().timestamp();
    let deployment_ids = ["1".to_string()];
    let expected = Expected {
        issuer: "https://lms.example.com",
        client_id: "client-1",
        nonce: &"nonce-1".into(),
        deployment_ids: &deployment_ids,
    };
    let fresh = with(launch(), &[("iat", json!(now)), ("exp", json!(now + 60))]);
    let validate = |claims: &Value| {
        let payload = verify_signature(&sign(claims).into(), &key_set())?;
        validate_payload(&payload, &expected)
    };
    assert!(validate(&fresh).is_ok());
    let old = with(
        launch(),
        &[("iat", json!(now - 300)), ("exp", json!(now - 200))],
    );
    assert_eq!(validate(&old).err(), Some(LtiErrorCode::TokenExpired));
}

#[test]
fn launch_claims_serialize_to_what_validation_reads() {
    let claims: LaunchClaims = VerifiedPayload::unsigned(launch()).claims().unwrap();
    let json = serde_json::to_value(claims).unwrap();
    assert_eq!(json["exp"], NOW + 60);
    let expected = with(
        launch(),
        &[
            (CUSTOM, json!({ "target": "exam:x", "count": "3" })),
            (RESOURCE_LINK, json!({ "id": "7", "title": "Exam" })),
        ],
    );
    assert_eq!(json, expected);
    assert!(validate(&sign(&json)).is_ok());
}

#[test]
fn anonymous_and_minimal_launches_are_valid() {
    let mut claims = launch();
    for name in [
        "sub",
        "name",
        "given_name",
        "family_name",
        "email",
        CONTEXT,
        CUSTOM,
        PRESENTATION,
        TOOL_PLATFORM,
        AGS,
    ] {
        claims = without(claims, name);
    }
    claims[ROLES] = json!([]);
    let launch = validate(&sign(&claims)).unwrap();
    assert_eq!(launch.sub, None);
    assert!(launch.roles.is_empty() && launch.custom.is_empty());
}

#[test]
fn deep_linking_requests_are_valid() {
    let launch = validate(&sign(&without(deep_linking(), ROLES))).unwrap();
    assert_eq!(launch.message_type, LtiMessageType::DeepLinkingRequest);
    let settings = launch.deep_linking_settings.unwrap();
    assert_eq!(expose_option(&settings.data), Some("opaque"));
    assert_eq!(settings.accept_multiple, Some(true));
}

#[test]
fn malformed_tokens() {
    let valid = sign(&launch());
    let (_, payload_and_signature) = valid.split_once('.').unwrap();
    // {"alg":"none","kid":"platform-key"}
    let unsigned =
        format!("eyJhbGciOiJub25lIiwia2lkIjoicGxhdGZvcm0ta2V5In0.{payload_and_signature}");
    let mut critical = header(Some(KID));
    critical.crit = Some(vec!["exp".to_string()]);
    let mut other_rsa = header(Some(KID));
    other_rsa.alg = Algorithm::RS512;
    for token in [
        String::new(),
        "a.b.c".to_string(),
        payload_and_signature.to_string(),
        unsigned,
        sign_with(&critical, &launch(), PLATFORM_KEY),
        sign_with(&other_rsa, &launch(), PLATFORM_KEY),
        sign(&json!("not an object")),
    ] {
        assert_eq!(
            validate(&token).err(),
            Some(LtiErrorCode::MalformedToken),
            "{token}"
        );
    }
}

#[test]
fn a_public_key_used_as_an_hmac_secret_is_refused() {
    let mut hmac = header(Some(KID));
    hmac.alg = Algorithm::HS256;
    let AlgorithmParameters::RSA(public_key) = jwk(KID, PLATFORM_KEY).algorithm else {
        panic!("not an RSA key");
    };
    let secret = EncodingKey::from_secret(public_key.n.as_bytes());
    let token = jsonwebtoken::encode(&hmac, &launch(), &secret).unwrap();
    assert_eq!(validate(&token).err(), Some(LtiErrorCode::MalformedToken));
}

#[test]
fn unknown_keys() {
    let no_kid = sign_with(&header(None), &launch(), PLATFORM_KEY);
    assert_eq!(validate(&no_kid).err(), Some(LtiErrorCode::UnknownKey));
    assert_eq!(key_id(&no_kid.into()), Err(LtiErrorCode::UnknownKey));

    let other_kid = sign_with(&header(Some("gone")), &launch(), PLATFORM_KEY);
    assert_eq!(validate(&other_kid).err(), Some(LtiErrorCode::UnknownKey));
    assert_eq!(key_id(&other_kid.into()).as_deref(), Ok("gone"));

    let mut encryption_key = jwk(KID, PLATFORM_KEY);
    encryption_key.common.public_key_use = Some(PublicKeyUse::Encryption);
    let keys = JwkSet {
        keys: vec![encryption_key],
    };
    assert_eq!(
        validate_with(&sign(&launch()), &keys).err(),
        Some(LtiErrorCode::UnknownKey)
    );
}

#[test]
fn a_single_key_verifies_whatever_the_kid_is() {
    let key = jwk("unrelated", PLATFORM_KEY);
    for kid in [None, Some("any")] {
        let token = sign_with(&header(kid), &launch(), PLATFORM_KEY);
        assert_eq!(
            verify_signature_with_key(&token.into(), &key),
            Ok(VerifiedPayload::unsigned(launch()))
        );
        let forged = sign_with(&header(kid), &launch(), OTHER_KEY);
        assert_eq!(
            verify_signature_with_key(&forged.into(), &key),
            Err(LtiErrorCode::BadSignature)
        );
    }
    let mut other_algorithm = header(None);
    other_algorithm.alg = Algorithm::RS512;
    let token = sign_with(&other_algorithm, &launch(), PLATFORM_KEY);
    assert_eq!(
        verify_signature_with_key(&token.into(), &key),
        Err(LtiErrorCode::MalformedToken)
    );
}

#[test]
fn an_unreadable_key() {
    let mut broken = jwk(KID, PLATFORM_KEY);
    if let AlgorithmParameters::RSA(parameters) = &mut broken.algorithm {
        parameters.n = "not base64!".to_string();
    }
    let keys = JwkSet { keys: vec![broken] };
    assert_eq!(
        validate_with(&sign(&launch()), &keys).err(),
        Some(LtiErrorCode::KeySetUnreachable)
    );
}

#[test]
fn bad_signatures() {
    let other_signer = sign_with(&header(Some(KID)), &launch(), OTHER_KEY);
    assert_eq!(
        validate(&other_signer).err(),
        Some(LtiErrorCode::BadSignature)
    );

    // The payload of one token with the signature of another.
    let changed = sign(&with(launch(), &[("sub", json!("1"))]));
    let (message, _) = changed.rsplit_once('.').unwrap();
    let original = sign(&launch());
    let (_, signature) = original.rsplit_once('.').unwrap();
    assert_eq!(
        validate(&format!("{message}.{signature}")).err(),
        Some(LtiErrorCode::BadSignature)
    );
}

#[test]
fn wrong_issuers() {
    for issuer in ["https://evil.example.com", "https://lms.example.com/", ""] {
        let claims = with(launch(), &[("iss", json!(issuer))]);
        assert_rejected(&claims, LtiErrorCode::WrongIssuer);
    }
}

#[test]
fn audiences() {
    for (aud, azp) in [
        (json!("client-1"), json!("client-1")),
        (json!(["client-1"]), Value::Null),
        (json!(["other", "client-1"]), json!("client-1")),
    ] {
        assert_accepted(&with(launch(), &[("aud", aud), ("azp", azp)]));
    }
    for (aud, azp) in [
        (json!("other"), Value::Null),
        (json!("other"), json!("client-1")),
        (json!([]), json!("client-1")),
        (json!([]), Value::Null),
        (json!("client-1"), json!("other")),
        (json!(["client-1", "other"]), json!("other")),
        (json!(["client-1", "other"]), Value::Null),
    ] {
        assert_rejected(
            &with(launch(), &[("aud", aud), ("azp", azp)]),
            LtiErrorCode::WrongAudience,
        );
    }
}

#[test]
fn expiry_has_a_minute_of_leeway() {
    let expiring = |exp: i64| with(launch(), &[("iat", json!(NOW - 100)), ("exp", json!(exp))]);
    assert_accepted(&expiring(NOW - 59));
    assert_rejected(&expiring(NOW - 60), LtiErrorCode::TokenExpired);
    assert_rejected(&expiring(i64::MIN), LtiErrorCode::TokenExpired);
}

#[test]
fn issue_times_far_from_now_are_clock_skew() {
    let issued = |iat: Value| with(launch(), &[("iat", iat), ("exp", json!(NOW + 100_000))]);
    assert_accepted(&issued(json!(NOW + 60)));
    assert_accepted(&issued(json!(NOW as f64 + 0.5)));
    assert_accepted(&issued(json!(NOW - MAX_TOKEN_AGE_SECONDS)));
    assert_rejected(&issued(json!(NOW + 61)), LtiErrorCode::ClockSkew);
    assert_rejected(&issued(json!(u64::MAX)), LtiErrorCode::ClockSkew);
    assert_rejected(
        &issued(json!(NOW - MAX_TOKEN_AGE_SECONDS - 1)),
        LtiErrorCode::ClockSkew,
    );
}

#[test]
fn nonces() {
    assert_rejected(&without(launch(), "nonce"), LtiErrorCode::NonceMismatch);
    for nonce in ["", "nonce-2"] {
        let claims = with(launch(), &[("nonce", json!(nonce))]);
        assert_rejected(&claims, LtiErrorCode::NonceMismatch);
    }
    let expected = Expected {
        issuer: "https://lms.example.com",
        client_id: "client-1",
        nonce: &"".into(),
        deployment_ids: &["1".to_string()],
    };
    let claims = with(launch(), &[("nonce", json!(""))]);
    assert_eq!(
        validate_payload_at(&VerifiedPayload::unsigned(claims), &expected, NOW).err(),
        Some(LtiErrorCode::NonceMismatch)
    );
}

#[test]
fn unknown_deployments() {
    for deployment in ["3", ""] {
        let claims = with(launch(), &[(DEPLOYMENT_ID, json!(deployment))]);
        assert_rejected(&claims, LtiErrorCode::UnknownDeployment);
    }
}

#[test]
fn unsupported_versions() {
    for version in ["1.3", "LTI-1p0", "2.0.0"] {
        let claims = with(launch(), &[(VERSION, json!(version))]);
        assert_rejected(&claims, LtiErrorCode::UnsupportedVersion);
    }
}

#[test]
fn unsupported_message_types() {
    for message_type in ["LtiStartProctoring", "LtiDeepLinkingResponse", ""] {
        let claims = with(launch(), &[(MESSAGE_TYPE, json!(message_type))]);
        assert_rejected(&claims, LtiErrorCode::UnsupportedMessageType);
    }
}

#[test]
fn texts_the_database_cannot_hold() {
    for claims in [
        with(launch(), &[("sub", json!("4\u{0}3"))]),
        with(launch(), &[(CONTEXT, json!({ "id": "4\u{0}3" }))]),
        with(launch(), &[(RESOURCE_LINK, json!({ "id": "4\u{0}3" }))]),
        with(
            launch(),
            &[(RESOURCE_LINK, json!({ "id": "7", "title": "a\u{0}b" }))],
        ),
        with(launch(), &[(CUSTOM, json!({ "a\u{0}": "1" }))]),
    ] {
        assert_rejected(&claims, LtiErrorCode::InvalidClaims);
    }
}

#[test]
fn missing_required_claims() {
    for name in [
        "iss",
        "aud",
        "exp",
        "iat",
        MESSAGE_TYPE,
        VERSION,
        DEPLOYMENT_ID,
        TARGET_LINK_URI,
        RESOURCE_LINK,
        ROLES,
    ] {
        assert_eq!(
            validate(&sign(&without(launch(), name))).err(),
            Some(LtiErrorCode::InvalidClaims),
            "{name}"
        );
    }
    assert_rejected(
        &without(deep_linking(), DEEP_LINKING_SETTINGS),
        LtiErrorCode::InvalidClaims,
    );
}

#[test]
fn claims_with_the_wrong_shape() {
    for (name, value) in [
        ("exp", json!("soon")),
        ("sub", json!(42)),
        ("sub", json!("")),
        (RESOURCE_LINK, json!({ "id": "" })),
        (RESOURCE_LINK, json!({ "title": "no id" })),
        (CONTEXT, json!({ "id": "" })),
        (ROLES, json!("Learner")),
        (CUSTOM, json!("target=x")),
    ] {
        assert_eq!(
            validate(&sign(&with(launch(), &[(name, value.clone())]))).err(),
            Some(LtiErrorCode::InvalidClaims),
            "{name} {value}"
        );
    }
}

#[test]
fn an_empty_php_array_is_no_custom_parameters() {
    let launch = validate(&sign(&with(launch(), &[(CUSTOM, json!([]))]))).unwrap();
    assert!(launch.custom.is_empty());
}

#[test]
fn script_urls_never_get_through() {
    let presentation = json!({ "return_url": "javascript:alert(1)" });
    let launch = validate(&sign(&with(launch(), &[(PRESENTATION, presentation)]))).unwrap();
    assert_eq!(launch.return_url, None);
    assert_eq!(launch.locale, None);

    let mut claims = deep_linking();
    claims[DEEP_LINKING_SETTINGS]["deep_link_return_url"] = json!("javascript:alert(1)");
    assert_rejected(&claims, LtiErrorCode::InvalidClaims);
}
