use actix_web::test::{self, TestRequest};
use actix_web::{App, http::header};
use headless_lms_lti::protocol::ags::{SCOPE_LINE_ITEM, SCOPE_SCORE};
use headless_lms_utils::safe_fetch::AllowedTargets;
use models::lti::LtiRegistrationState;
use models::lti::lti_tool_registrations::{self, LtiToolRegistration, NewLtiToolRegistration};
use secrecy::ExposeSecret;
use serde_json::{Value, json};

use super::*;
use crate::test_helper::lti::*;
use crate::test_helper::*;

/// The public half of the test configuration's key, with which these tests sign.
const PUBLIC_KEY_PEM: &str =
    include_str!("../../../../programs/seed/seed_lti/services_tool_public_key.pem");
const TOKEN_PATH: &str = "/api/v0/lti/platform/token";

async fn insert_tool(state: LtiRegistrationState) -> LtiToolRegistration {
    let mut conn = IsolatedConn::init().await;
    let mut tx = conn.begin().await;
    let tool = NewLtiToolRegistration {
        jwks_url: None,
        public_key_pem: Some(PUBLIC_KEY_PEM.to_string()),
        allowed_scopes: vec![SCOPE_SCORE.to_string(), SCOPE_LINE_ITEM.to_string()],
        ..a_tool()
    };
    let client_id = Uuid::new_v4().to_string();
    let tool =
        lti_tool_registrations::insert(tx.as_mut(), PKeyPolicy::Generate, &client_id, state, &tool)
            .await
            .unwrap();
    tx.commit().await;
    tool
}

fn claims(client_id: &str) -> Value {
    let now = Utc::now().timestamp();
    json!({
        "iss": client_id, "sub": client_id, "aud": format!("{SITE}{TOKEN_PATH}"),
        "iat": now, "exp": now + 60, "jti": Uuid::new_v4().to_string(),
    })
}

fn sign(app: &TestApp, claims: &Value) -> String {
    app.signer.sign(claims).unwrap().expose_secret().to_string()
}

fn form<'a>(assertion: &'a str, scope: &'a str) -> Vec<(&'static str, &'a str)> {
    vec![
        ("grant_type", "client_credentials"),
        ("client_assertion_type", JWT_BEARER),
        ("client_assertion", assertion),
        ("scope", scope),
    ]
}

fn post(form: &[(&str, &str)]) -> TestRequest {
    TestRequest::post().uri(TOKEN_PATH).set_form(form)
}

/// The status and the body of an answer that says it must not be cached.
fn uncached(answer: &Answer) -> (u16, Value) {
    assert!(answer.headers.contains_key(header::CACHE_CONTROL));
    let body = serde_json::from_str(&answer.body).unwrap();
    (answer.status.as_u16(), body)
}

#[actix_web::test]
async fn a_tool_gets_a_token_once_per_assertion() {
    let app = TestApp::new().await;
    let tool = insert_tool(LtiRegistrationState::Active).await;
    let assertion = sign(&app, &claims(&tool.client_id));
    let requested = format!("{SCOPE_SCORE} {SCOPE_LINE_ITEM} x");
    let request = || post(&form(&assertion, &requested));

    let (status, body) = uncached(&app.guest().send(request()).await);
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["token_type"], "Bearer");
    assert_eq!(body["expires_in"], 3600);
    // Nobody may create line items, whatever the registration allows.
    assert_eq!(body["scope"], SCOPE_SCORE);
    let app_conf = init_app_conf().unwrap();
    let hmac_key = &app_conf.oauth_server_configuration.oauth_token_hmac_key;
    let access_token = body["access_token"].as_str().unwrap().into();
    let stored = token::find(&mut connection().await, &access_token, hmac_key).await;
    let stored = stored.unwrap().unwrap();
    assert_eq!(stored.lti_tool_registration_id, tool.id);
    assert_eq!(stored.scopes, [SCOPE_SCORE]);

    let (status, body) = uncached(&app.guest().send(request()).await);
    assert_eq!((status, &body["error"]), (401, &json!("invalid_client")));
}

#[actix_web::test]
async fn refused_assertions_all_get_the_same_answer() {
    let app = TestApp::new().await;
    let tool = insert_tool(LtiRegistrationState::Active).await;
    let pending = insert_tool(LtiRegistrationState::Pending).await;
    let signed = |claims: &Value| sign(&app, claims);
    let good = signed(&claims(&tool.client_id));
    let other = signed(&claims(&tool.client_id));
    let (_, other_signature) = other.rsplit_once('.').unwrap();
    let (good_message, _) = good.rsplit_once('.').unwrap();
    let mut wrong_audience = claims(&tool.client_id);
    wrong_audience["aud"] = json!("http://other.example");

    for (name, assertion, client_id) in [
        ("no assertion", String::new(), None),
        ("not a token", "x.y.z".to_string(), None),
        ("unknown client", signed(&claims("unknown")), None),
        ("inactive tool", signed(&claims(&pending.client_id)), None),
        (
            "bad signature",
            format!("{good_message}.{other_signature}"),
            None,
        ),
        ("audience", signed(&wrong_audience), None),
        ("other client_id", good.clone(), Some(&pending.client_id)),
    ] {
        let mut form = form(&assertion, SCOPE_SCORE);
        form.extend(client_id.map(|id| ("client_id", id.as_str())));
        let (status, body) = uncached(&app.guest().send(post(&form)).await);
        assert_eq!(status, 401, "{name}: {body}");
        let expected = json!({
            "error": "invalid_client",
            "error_description": "Client authentication failed",
        });
        assert_eq!(body, expected, "{name}");
    }
}

#[actix_web::test]
async fn nothing_is_granted_without_an_available_scope() {
    let app = TestApp::new().await;
    let tool = insert_tool(LtiRegistrationState::Active).await;
    // The registration allows the first, which is never granted.
    for scope in [SCOPE_LINE_ITEM, "x", ""] {
        let assertion = sign(&app, &claims(&tool.client_id));
        let answer = app.guest().send(post(&form(&assertion, scope))).await;
        let (status, body) = uncached(&answer);
        let expected = (400, &json!("invalid_scope"));
        assert_eq!((status, &body["error"]), expected, "{scope}");
    }
}

#[actix_web::test]
async fn an_unreachable_replay_check_fails_the_request() {
    let no_redis = Cache::new("redis://127.0.0.1:1").unwrap();
    let app = TestApp::with_cache(no_redis).await;
    let tool = insert_tool(LtiRegistrationState::Active).await;
    let assertion = sign(&app, &claims(&tool.client_id));
    let answer = app.guest().send(post(&form(&assertion, SCOPE_SCORE))).await;
    assert_eq!(answer.status, 500, "{}", answer.body);
    assert!(!answer.body.contains("access_token"));
}

#[actix_web::test]
async fn a_tool_over_its_limit_is_told_when_to_retry() {
    let app = TestApp::new().await;
    let tool = insert_tool(LtiRegistrationState::Active).await;
    let other_tool = insert_tool(LtiRegistrationState::Active).await;
    let limits = web::Data::new(EndpointLimiters::from_config(&RateLimitConfig {
        per_hour: Some(1),
        ..Default::default()
    }));
    let jwks_client = JwksClient::new(connected_test_cache().await, AllowedTargets::AlsoLocal);
    let limited = test::init_service(
        App::new()
            .app_data(web::Data::new(app.pool.clone()))
            .app_data(web::Data::new(init_app_conf().unwrap()))
            .app_data(web::Data::new(jwks_client))
            .app_data(web::Data::new(app.store.clone()))
            .service(web::scope("/api/v0/lti/platform").configure(|cfg| add_routes(cfg, limits))),
    )
    .await;
    for (tool, expected) in [(&tool, 200), (&tool, 429), (&other_tool, 200)] {
        let assertion = sign(&app, &claims(&tool.client_id));
        let request = post(&form(&assertion, SCOPE_SCORE)).to_request();
        let response = test::call_service(&limited, request).await;
        assert_eq!(response.status(), expected);
        let retry_after = response.headers().get(header::RETRY_AFTER);
        assert_eq!(retry_after.is_some(), expected == 429);
        // The quota comes back after an hour.
        let seconds = retry_after.map(|value| value.to_str().unwrap().parse().unwrap());
        assert!(seconds.is_none_or(|seconds: u64| (3000..=3600).contains(&seconds)));
    }
}

#[actix_web::test]
async fn malformed_requests() {
    let app = TestApp::new().await;
    for (field, value, status, error) in [
        ("grant_type", None, 400, "invalid_request"),
        (
            "grant_type",
            Some("authorization_code"),
            400,
            "unsupported_grant_type",
        ),
        ("client_assertion_type", None, 401, "invalid_client"),
        (
            "client_assertion_type",
            Some("saml2-bearer"),
            401,
            "invalid_client",
        ),
    ] {
        let mut form = form("x.y.z", SCOPE_SCORE);
        form.retain(|(name, _)| *name != field);
        form.extend(value.map(|value| (field, value)));
        let (got, body) = uncached(&app.guest().send(post(&form)).await);
        assert_eq!((got, &body["error"]), (status, &json!(error)), "{field}");
    }
    let mut repeated = form("x.y.z", SCOPE_SCORE);
    repeated.push(("scope", SCOPE_LINE_ITEM));
    let (status, body) = uncached(&app.guest().send(post(&repeated)).await);
    assert_eq!((status, &body["error"]), (400, &json!("invalid_request")));
}
