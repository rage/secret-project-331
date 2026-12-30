use std::collections::HashMap;

use actix_web::dev::{Service as ActixService, ServiceResponse};
use actix_web::http::{Method, StatusCode, header};
use actix_web::web::Data;
use actix_web::{App, test};
use headless_lms_lti::keys::{LtiSigner, rsa_public_key_from_pem};
use headless_lms_lti::protocol::ags::{
    ActivityProgress, GradingProgress, SCOPE_LINE_ITEM, SCOPE_SCORE, SCORE_MEDIA_TYPE, Score,
    scores_url,
};
use headless_lms_lti::protocol::claims::{
    Audience, ClientAssertionClaims, JwtClaims, ValidatedLaunch,
};
use headless_lms_lti::protocol::message_type::LtiMessageType;
use headless_lms_lti::protocol::roles::LtiClaimedRole;
use headless_lms_lti::protocol::validation::{
    Expected, key_id, validate_payload, verify_signature,
};
use headless_lms_lti::{LtiErrorCode, LtiTarget};
use headless_lms_utils::secret_string::expose_option;
use jsonwebtoken::jwk::JwkSet;
use models::lti::{lti_platform_deployments, lti_platform_registrations};
use secrecy::ExposeSecret;
use serde_json::{Value, json};

use super::state::{RecordedScoreRequest, SentLaunch};
use super::*;
use crate::controllers::configure_controllers;
use crate::prelude::*;
use crate::programs::seed::seed_lti::grades::{MOCK_PLATFORM_REGISTRATION_ID, seed_mock_platform};
use crate::test_helper::Conn;

const NONCE: &str = "issued-nonce";
const ROOT: &str = "/api/v0/mock-lti-platform";
const TOOL_LAUNCH_URL: &str = "http://project-331.local/api/v0/lti/tool/launch";

fn app_conf() -> ApplicationConfiguration {
    ApplicationConfiguration::mock_conf().unwrap()
}

fn signer() -> LtiSigner {
    LtiSigner::from_config(&app_conf().lti_configuration).unwrap()
}

/// The real controller tree, so that the tests see the same gate as production.
async fn app(
    app_conf: ApplicationConfiguration,
) -> impl ActixService<
    actix_http::Request,
    Response = ServiceResponse<impl actix_web::body::MessageBody>,
    Error = actix_web::Error,
> {
    let app_conf = Data::new(app_conf);
    test::init_service(
        App::new()
            .app_data(app_conf.clone())
            .app_data(Data::new(signer()))
            .service(web::scope("/api/v0").configure(|cfg| configure_controllers(cfg, app_conf))),
    )
    .await
}

/// A session no other test uses.
fn new_session() -> String {
    Uuid::new_v4().to_string()
}

/// The path and query of an absolute URL.
fn local(url: &str) -> String {
    let url = Url::parse(url).unwrap();
    match url.query() {
        Some(query) => format!("{}?{query}", url.path()),
        None => url.path().to_string(),
    }
}

macro_rules! get {
    ($app:expr, $uri:expr) => {
        test::call_service($app, test::TestRequest::get().uri(&$uri).to_request()).await
    };
}

macro_rules! put {
    ($app:expr, $uri:expr, $body:expr) => {{
        let request = test::TestRequest::put()
            .uri(&$uri)
            .set_json($body)
            .to_request();
        assert_eq!(
            test::call_service($app, request).await.status(),
            StatusCode::NO_CONTENT
        );
    }};
}

/// Sends a service request with a bearer token and an optional body of a media type.
macro_rules! call {
    ($app:expr, $method:expr, $url:expr, $token:expr, $media_type:expr, $body:expr) => {
        test::call_service(
            $app,
            test::TestRequest::with_uri(&local($url))
                .method($method)
                .insert_header((header::AUTHORIZATION, format!("Bearer {}", $token)))
                .insert_header((header::CONTENT_TYPE, $media_type))
                .set_payload($body)
                .to_request(),
        )
        .await
    };
}

/// Runs a launch up to the form and returns what it posts. `query` goes to `launch` as is.
macro_rules! launch {
    ($app:expr, $session:expr, $query:expr) => {{
        let session = $session.clone();
        let uri = format!("{ROOT}/launch?session={session}&{}", $query);
        let response = get!($app, uri);
        assert_eq!(response.status(), StatusCode::SEE_OTHER);
        let location = response.headers().get(header::LOCATION).unwrap();
        let login = Url::parse(location.to_str().unwrap()).unwrap();
        assert_eq!(login.path(), "/api/v0/lti/tool/login");
        let response = get!($app, format!("{ROOT}/auth?{}", auth_query(&login)));
        assert_eq!(response.status(), StatusCode::OK);
        let html = String::from_utf8(test::read_body(response).await.to_vec()).unwrap();
        let sent: SentLaunch = test::read_body_json(get!(
            $app,
            format!("{ROOT}/control/sessions/{session}/last-launch")
        ))
        .await;
        assert!(html.contains(&format!(r#"name="id_token" value="{}""#, sent.id_token)));
        assert!(html.contains(r#"name="state" value="tool-state""#));
        assert!(html.contains(&format!(r#"action="{TOOL_LAUNCH_URL}""#)));
        sent
    }};
}

/// The authorization request a tool makes of a login.
fn auth_query(login: &Url) -> String {
    let login: HashMap<_, _> = login.query_pairs().into_owned().collect();
    assert_eq!(login["iss"], ISSUER);
    assert_eq!(login["lti_deployment_id"], DEPLOYMENT_ID);
    let request = [
        ("scope", "openid"),
        ("response_type", "id_token"),
        ("response_mode", "form_post"),
        ("prompt", "none"),
        ("client_id", &login["client_id"]),
        ("redirect_uri", TOOL_LAUNCH_URL),
        ("login_hint", &login["login_hint"]),
        ("lti_message_hint", &login["lti_message_hint"]),
        ("state", "tool-state"),
        ("nonce", NONCE),
    ];
    url::form_urlencoded::Serializer::new(String::new())
        .extend_pairs(request)
        .finish()
}

/// Validates as our launch endpoint should, with the given keys.
fn validate(
    id_token: &str,
    client_id: &str,
    keys: &JwkSet,
) -> Result<ValidatedLaunch, LtiErrorCode> {
    validate_payload(
        &verify_signature(&id_token.into(), keys)?,
        &Expected {
            issuer: ISSUER,
            client_id,
            nonce: &NONCE.into(),
            deployment_ids: &[DEPLOYMENT_ID.to_string()],
        },
    )
}

/// The published key under the token's own `kid`, as for a registration with a pasted key.
fn pem_keys(id_token: &str) -> JwkSet {
    let mut key = rsa_public_key_from_pem(PUBLIC_KEY_PEM).unwrap();
    key.common.key_id = Some(key_id(&id_token.into()).unwrap());
    JwkSet { keys: vec![key] }
}

fn assertion(client_id: &str, audience: &str) -> String {
    let now = Utc::now().timestamp();
    signer()
        .sign(&ClientAssertionClaims {
            jwt: JwtClaims {
                iss: client_id.to_string(),
                aud: Audience::One(audience.to_string()),
                azp: None,
                exp: now + 60,
                iat: now,
                nonce: None,
            },
            sub: client_id.to_string(),
            jti: Uuid::new_v4().to_string(),
        })
        .unwrap()
        .expose_secret()
        .to_string()
}

macro_rules! request_token {
    ($app:expr, $assertion:expr, $scope:expr) => {
        test::call_service(
            $app,
            test::TestRequest::post()
                .uri(&format!("{ROOT}/token"))
                .set_form([
                    ("grant_type", "client_credentials"),
                    (
                        "client_assertion_type",
                        "urn:ietf:params:oauth:client-assertion-type:jwt-bearer",
                    ),
                    ("client_assertion", $assertion.as_str()),
                    ("scope", $scope),
                ])
                .to_request(),
        )
        .await
    };
}

macro_rules! access_token {
    ($app:expr, $scope:expr) => {{
        let assertion = assertion(CLIENT_ID, &mock_url(&app_conf(), "token"));
        let response = request_token!($app, assertion, $scope);
        assert_eq!(response.status(), StatusCode::OK);
        let body: Value = test::read_body_json(response).await;
        assert_eq!(body["token_type"], "Bearer");
        assert_eq!(body["scope"], $scope);
        body["access_token"].as_str().unwrap().to_string()
    }};
}

fn score(user_id: &str, given: f64, timestamp: &str) -> String {
    serde_json::to_string(&Score {
        user_id: user_id.into(),
        score_given: Some(given),
        score_maximum: Some(10.0),
        activity_progress: ActivityProgress::Completed,
        grading_progress: GradingProgress::FullyGraded,
        timestamp: timestamp.parse().unwrap(),
        comment: None,
    })
    .unwrap()
}

#[actix_web::test]
async fn the_mock_is_absent_without_test_mode_or_lti() {
    let mut without_lti = app_conf();
    without_lti.lti_configuration.enabled = false;
    let without_test_mode = ApplicationConfiguration {
        test_mode: false,
        ..app_conf()
    };
    for (app_conf, status) in [
        (app_conf(), StatusCode::OK),
        (without_lti, StatusCode::NOT_FOUND),
        (without_test_mode, StatusCode::NOT_FOUND),
    ] {
        let app = app(app_conf).await;
        assert_eq!(get!(&app, format!("{ROOT}/jwks.json")).status(), status);
    }
}

#[actix_web::test]
async fn a_launch_validates_with_the_seeded_registration() {
    let mut conn = Conn::init().await;
    let mut tx = conn.begin().await;
    seed_mock_platform(tx.as_mut(), &app_conf()).await.unwrap();
    let registration =
        lti_platform_registrations::get_by_issuer_and_client_id(tx.as_mut(), ISSUER, CLIENT_ID)
            .await
            .unwrap()
            .unwrap();
    assert_eq!(registration.id, MOCK_PLATFORM_REGISTRATION_ID);
    let endpoints = registration.endpoints().unwrap();
    assert_eq!(local(&endpoints.auth_login_url), format!("{ROOT}/auth"));
    assert_eq!(
        local(endpoints.auth_token_url.as_deref().unwrap()),
        format!("{ROOT}/token")
    );
    assert!(
        lti_platform_deployments::get_by_registration_and_deployment_id(
            tx.as_mut(),
            registration.id,
            DEPLOYMENT_ID,
        )
        .await
        .unwrap()
        .is_some()
    );
    assert_eq!(registration.public_key_pem.as_deref(), Some(PUBLIC_KEY_PEM));

    let app = app(app_conf()).await;
    let session = new_session();
    let target = LtiTarget::Exam(Uuid::new_v4());
    let sent = launch!(
        &app,
        session,
        format!(
            "sub=learner&target={target}&roles=Learner,Instructor&name=A%20B&email=a@example.com\
             &return_url=https://lms.example/course&context_title=Physics"
        )
    );
    let keys = pem_keys(&sent.id_token);
    let launch = validate(&sent.id_token, CLIENT_ID, &keys).ok().unwrap();
    assert_eq!(launch.message_type, LtiMessageType::ResourceLinkRequest);
    assert_eq!(launch.sub.as_deref(), Some("learner"));
    assert_eq!(
        launch.roles,
        [LtiClaimedRole::Learner, LtiClaimedRole::Instructor]
    );
    assert_eq!(launch.custom["target"], target.to_string());
    assert_eq!(expose_option(&launch.identity.name), Some("A B"));
    assert_eq!(expose_option(&launch.identity.email), Some("a@example.com"));
    assert_eq!(
        launch.return_url.as_deref(),
        Some("https://lms.example/course")
    );
    assert_eq!(launch.context.unwrap().title.as_deref(), Some("Physics"));
    assert_eq!(
        launch.resource_link.unwrap().id.as_str(),
        format!("link-{session}")
    );
    let ags = launch.ags.unwrap();
    assert!(ags.lineitem.unwrap().contains(&session));
    assert!(ags.lineitems.unwrap().contains(&session));
}

#[actix_web::test]
async fn scores_need_the_token_and_media_type_and_are_recorded() {
    let app = app(app_conf()).await;
    let session = new_session();
    launch!(&app, session, "sub=learner&resource_link_id=exam-link");
    let line_item = ags::line_item_url(&app_conf(), &session, 1);
    let url = scores_url(&line_item);
    let token = access_token!(&app, SCOPE_SCORE);
    let line_item_token = access_token!(&app, SCOPE_LINE_ITEM);
    let first = score("learner", 5.0, "2026-01-01T10:00:00Z");
    let same_second = score("learner", 6.0, "2026-01-01T10:00:00.999Z");
    let second = score("learner", 7.0, "2026-01-01T10:00:01Z");
    let unknown_item = url.replace("lineitems/1", "lineitems/99");
    let without_query = url.replace("?type_id=1", "");
    for (url, token, media_type, body, status) in [
        (&url, "unknown", SCORE_MEDIA_TYPE, &first, 401),
        (&url, &*line_item_token, SCORE_MEDIA_TYPE, &first, 403),
        (&url, &*token, "application/json", &first, 415),
        (&url, &*token, SCORE_MEDIA_TYPE, &"{}".to_string(), 400),
        (&unknown_item, &*token, SCORE_MEDIA_TYPE, &first, 404),
        (&without_query, &*token, SCORE_MEDIA_TYPE, &first, 400),
        (&url, &*token, SCORE_MEDIA_TYPE, &first, 204),
        (&url, &*token, SCORE_MEDIA_TYPE, &first, 409),
        (&url, &*token, SCORE_MEDIA_TYPE, &same_second, 409),
        (&url, &*token, SCORE_MEDIA_TYPE, &second, 204),
    ] {
        let response = call!(&app, Method::POST, url, token, media_type, body.clone());
        assert_eq!(response.status().as_u16(), status);
    }

    let scores = format!("{ROOT}/control/sessions/{session}/scores");
    let recorded: Vec<RecordedScoreRequest> = test::read_body_json(get!(&app, scores)).await;
    let accepted: Vec<_> = recorded.iter().filter(|r| r.status == 204).collect();
    assert_eq!(recorded.len(), 10);
    assert_eq!(accepted.len(), 2);
    assert_eq!(accepted[1].score["scoreGiven"], 7.0);
    assert_eq!(accepted[1].line_item, line_item);
    assert_eq!(accepted[1].resource_link_id.as_deref(), Some("exam-link"));
}

#[actix_web::test]
async fn a_throttled_score_asks_to_retry() {
    let app = app(app_conf()).await;
    let (session, other_session) = (new_session(), new_session());
    let token = access_token!(&app, SCOPE_SCORE);
    put!(
        &app,
        format!("{ROOT}/control/sessions/{session}/faults/scores"),
        json!({ "status": 429, "retry_after_seconds": 7, "delay_ms": 1, "times": 1 })
    );
    for session in [&session, &other_session] {
        launch!(&app, session, "sub=learner");
    }
    for (session, status, retry_after) in [
        (&other_session, 204, None),
        (&session, 429, Some("7")),
        (&session, 204, None),
    ] {
        let url = scores_url(&ags::line_item_url(&app_conf(), session, 1));
        let body = score("learner", 5.0, "2026-01-01T10:00:00Z");
        let response = call!(&app, Method::POST, &url, token, SCORE_MEDIA_TYPE, body);
        assert_eq!(response.status().as_u16(), status);
        let header = response.headers().get(header::RETRY_AFTER);
        assert_eq!(header.map(|value| value.to_str().unwrap()), retry_after);
    }
}
