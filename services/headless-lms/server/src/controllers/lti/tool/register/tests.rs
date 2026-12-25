use std::time::Duration;

use actix_web::test::{self, TestRequest};
use actix_web::{App, http::header};
use headless_lms_models::lti::lti_platform_registrations::{
    self, LtiPlatformRegistration, NewLtiPlatformRegistration,
};
use headless_lms_models::lti::{LtiRegistrationState, lti_platform_deployments};
use mockito::{Matcher, Mock, ServerGuard};
use secrecy::ExposeSecret;
use serde_json::{Value, json};

use super::*;
use crate::test_helper::lti::{Answer, TestApp};
use crate::test_helper::*;

const PLATFORM_CONFIGURATION: &str = "https://purl.imsglobal.org/spec/lti-platform-configuration";
const TOOL_CONFIGURATION: &str = "https://purl.imsglobal.org/spec/lti-tool-configuration";
const CLOSES_ITSELF: &str = "close();\n})();";

/// This server with a draft registration, and a platform to register with.
struct Setup {
    app: TestApp,
    draft: Uuid,
    platform: ServerGuard,
    /// Unique, because platforms of different tests can get the same port and so the same issuer.
    client_id: String,
}

impl Setup {
    async fn new() -> Self {
        let app = TestApp::new().await;
        let new = NewLtiPlatformRegistration {
            name: "Moodle".to_string(),
            ..Default::default()
        };
        let pending = LtiRegistrationState::Pending;
        let mut conn = app.pool.acquire().await.unwrap();
        let draft =
            lti_platform_registrations::insert(&mut conn, PKeyPolicy::Generate, pending, &new)
                .await
                .unwrap();
        Self {
            app,
            draft: draft.id,
            platform: mockito::Server::new_async().await,
            client_id: Uuid::new_v4().to_string(),
        }
    }

    /// The token of a new link.
    async fn token(&self) -> String {
        let mut conn = self.app.pool.acquire().await.unwrap();
        let app_conf = init_app_conf().unwrap();
        let link = registration::new_registration_link(&mut conn, &app_conf, self.draft)
            .await
            .unwrap()
            .unwrap();
        let (_, token) = link
            .url
            .expose_secret()
            .split_once("/register?token=")
            .unwrap();
        token.to_string()
    }

    fn configuration(&self) -> Value {
        let root = self.platform.url();
        json!({
            "issuer": root,
            "token_endpoint": format!("{root}/token"),
            "jwks_uri": format!("{root}/certs"),
            "authorization_endpoint": format!("{root}/auth"),
            "registration_endpoint": format!("{root}/registrations"),
            PLATFORM_CONFIGURATION: { "product_family_code": "moodle" },
        })
    }

    async fn serve_configuration(&mut self, configuration: &Value) {
        self.platform
            .mock("GET", "/config")
            .with_body(configuration.to_string())
            .create_async()
            .await;
    }

    async fn serve_registration(&mut self, status: usize, body: &str, hits: usize) -> Mock {
        self.platform
            .mock("POST", "/registrations")
            .with_status(status)
            .with_body(body)
            .expect(hits)
            .create_async()
            .await
    }

    async fn open(&self, token: &str) -> Answer {
        let configuration = format!("{}/config", self.platform.url());
        self.open_with(&[
            ("token", token),
            ("openid_configuration", &configuration),
            ("registration_token", "platform-token"),
        ])
        .await
    }

    async fn open_with(&self, query: &[(&str, &str)]) -> Answer {
        let query = url::form_urlencoded::Serializer::new(String::new())
            .extend_pairs(query)
            .finish();
        let request = TestRequest::get().uri(&format!("/api/v0/lti/tool/register?{query}"));
        let answer = self.app.guest().send(request).await;
        assert_eq!(
            answer.headers.get(header::CACHE_CONTROL).unwrap(),
            "no-store"
        );
        assert_eq!(
            answer.headers.get(header::CONTENT_TYPE).unwrap(),
            "text/html; charset=utf-8"
        );
        answer
    }

    async fn stored(&self) -> LtiPlatformRegistration {
        let mut conn = self.app.pool.acquire().await.unwrap();
        lti_platform_registrations::get_by_id(&mut conn, self.draft)
            .await
            .unwrap()
    }

    async fn deployment_ids(&self) -> Vec<String> {
        let mut conn = self.app.pool.acquire().await.unwrap();
        lti_platform_deployments::get_by_registration(&mut conn, self.draft)
            .await
            .unwrap()
            .into_iter()
            .map(|deployment| deployment.deployment_id)
            .collect()
    }

    /// Opens the link and checks that it was refused and the draft not filled in.
    async fn assert_refused(&self, token: &str, refusal: RegistrationRefusal) {
        assert_refusal_page(&self.open(token).await, refusal);
        self.assert_still_a_draft().await;
    }

    async fn assert_still_a_draft(&self) {
        let stored = self.stored().await;
        assert_eq!(
            (stored.state, stored.issuer, stored.client_id),
            (LtiRegistrationState::Pending, None, None)
        );
        assert!(self.deployment_ids().await.is_empty());
    }
}

#[track_caller]
fn assert_refusal_page(answer: &Answer, refusal: RegistrationRefusal) {
    let html = &answer.body;
    assert_eq!(answer.status, StatusCode::BAD_REQUEST, "{html}");
    assert!(html.contains(explanation(refusal)), "{refusal:?}: {html}");
    // What the tests put into queries and answers.
    assert!(!html.contains("alert(1)") && !html.contains("secret"));
    // The page must stay open for its text to be read.
    assert!(!html.contains(CLOSES_ITSELF));
}

fn answer(client_id: &str) -> String {
    json!({ "client_id": client_id, TOOL_CONFIGURATION: { "deployment_id": "7" } }).to_string()
}

#[actix_web::test]
async fn a_platform_fills_in_the_draft_and_waits_for_activation() {
    let mut setup = Setup::new().await;
    let configuration = setup.configuration();
    setup.serve_configuration(&configuration).await;
    let registration = setup
        .platform
        .mock("POST", "/registrations")
        .match_header("authorization", "Bearer platform-token")
        .match_header("content-type", "application/json")
        .match_body(Matcher::PartialJson(json!({
            "redirect_uris": ["http://project-331.local/api/v0/lti/tool/launch"],
            "initiate_login_uri": "http://project-331.local/api/v0/lti/tool/login",
            "jwks_uri": "http://project-331.local/api/v0/lti/tool/jwks.json",
        })))
        .with_status(201)
        .with_body(answer(&setup.client_id))
        .expect(1)
        .create_async()
        .await;
    let token = setup.token().await;

    let answer = setup.open(&token).await;
    assert_eq!(answer.status, StatusCode::OK, "{}", answer.body);
    assert!(answer.body.contains("org.imsglobal.lti.close"));
    assert!(answer.body.contains(CLOSES_ITSELF));

    let stored = setup.stored().await;
    let root = setup.platform.url();
    assert_eq!(stored.state, LtiRegistrationState::Pending);
    assert_eq!(stored.issuer.as_deref(), Some(root.as_str()));
    assert_eq!(stored.client_id.as_ref(), Some(&setup.client_id));
    assert_eq!(stored.auth_login_url, Some(format!("{root}/auth")));
    assert_eq!(stored.auth_token_url, Some(format!("{root}/token")));
    assert_eq!(stored.jwks_url, Some(format!("{root}/certs")));
    assert_eq!(stored.token_audience, None);
    assert_eq!(stored.name, "Moodle");
    assert_eq!(setup.deployment_ids().await, ["7"]);

    // The link neither changes the finished registration nor asks the platform again.
    let again = setup.open(&token).await;
    assert_refusal_page(&again, RegistrationRefusal::LinkInvalid);
    assert_eq!(setup.stored().await, stored);
    let mut conn = setup.app.pool.acquire().await.unwrap();
    let app_conf = init_app_conf().unwrap();
    let link = registration::new_registration_link(&mut conn, &app_conf, setup.draft).await;
    assert!(link.unwrap().is_none());
    registration.assert_async().await;
}

#[actix_web::test]
async fn a_missing_deployment_id_is_pointed_out() {
    let mut setup = Setup::new().await;
    let configuration = setup.configuration();
    setup.serve_configuration(&configuration).await;
    let body = json!({ "client_id": setup.client_id }).to_string();
    setup.serve_registration(200, &body, 1).await;

    let answer = setup.open(&setup.token().await).await;
    assert_eq!(answer.status, StatusCode::OK, "{}", answer.body);
    assert!(answer.body.contains("deployment ID"));
    assert!(!answer.body.contains(CLOSES_ITSELF));
    assert_eq!(
        setup.stored().await.client_id.as_ref(),
        Some(&setup.client_id)
    );
    assert!(setup.deployment_ids().await.is_empty());
}

#[actix_web::test]
async fn an_invalid_link_makes_no_request() {
    let mut setup = Setup::new().await;
    let fetches = setup
        .platform
        .mock("GET", "/config")
        .expect(0)
        .create_async()
        .await;
    let replaced = setup.token().await;
    let token = setup.token().await;
    let tampered = format!("{token}x");
    for token in ["", "guess", &replaced, &tampered] {
        setup
            .assert_refused(token, RegistrationRefusal::LinkInvalid)
            .await;
    }
    let answer = setup.open_with(&[]).await;
    assert_refusal_page(&answer, RegistrationRefusal::LinkInvalid);

    let mut conn = setup.app.pool.acquire().await.unwrap();
    lti_platform_registrations::delete(&mut conn, setup.draft)
        .await
        .unwrap();
    let answer = setup.open(&token).await;
    assert_refusal_page(&answer, RegistrationRefusal::LinkInvalid);
    fetches.assert_async().await;
}

#[actix_web::test]
async fn a_foreign_address_is_refused_before_registering_and_keeps_the_link() {
    let mut setup = Setup::new().await;
    let body = answer(&setup.client_id);
    let registration = setup.serve_registration(200, &body, 1).await;
    let token = setup.token().await;
    let foreign = setup.platform.url().replace("127.0.0.1", "localhost");
    for field in ["issuer", "jwks_uri", "registration_endpoint"] {
        let mut configuration = setup.configuration();
        configuration[field] = json!(format!("{foreign}/registrations"));
        setup.serve_configuration(&configuration).await;
        setup
            .assert_refused(&token, RegistrationRefusal::AddressMismatch)
            .await;
    }

    let configuration = setup.configuration();
    setup.serve_configuration(&configuration).await;
    assert_eq!(setup.open(&token).await.status, StatusCode::OK);
    registration.assert_async().await;
}

#[actix_web::test]
async fn plain_http_and_private_addresses_are_refused_without_the_local_switch() {
    let mut setup = Setup::new().await;
    let mut app_conf = init_app_conf().unwrap();
    app_conf.lti_configuration.allow_local_targets = false;
    let fetches = setup
        .platform
        .mock("GET", "/config")
        .expect(0)
        .create_async()
        .await;
    let token = setup.token().await;
    let draft = setup.stored().await;
    let served = format!("{}/config", setup.platform.url());
    for address in [
        served.as_str(),
        "https://127.0.0.1/config",
        "https://169.254.169.254/latest",
        "https://localhost:1/config",
        "file:///etc/passwd",
    ] {
        let request = RegistrationRequest {
            openid_configuration: address,
            registration_token: None,
        };
        let token = token.as_str().into();
        // The same refusal, so it does not tell what is behind an address.
        let refused =
            registration::register(&setup.app.pool, &app_conf, &draft, &token, request).await;
        assert!(
            matches!(
                refused,
                Err(RegistrationError::Refused(
                    RegistrationRefusal::ConfigurationUnavailable
                ))
            ),
            "{address}"
        );
    }
    fetches.assert_async().await;
}

#[actix_web::test]
async fn an_unusable_configuration_is_refused_without_showing_it() {
    let mut setup = Setup::new().await;
    let token = setup.token().await;
    let too_large = format!(r#"{{"issuer":"{}"}}"#, "secret".repeat(100_000));
    for (status, body) in [
        (500, "secret"),
        (404, "secret"),
        (302, ""),
        (200, "<b>secret</b>"),
        (200, r#"{"issuer":"secret"}"#),
        (200, too_large.as_str()),
    ] {
        setup
            .platform
            .mock("GET", "/config")
            .with_status(status)
            .with_header("location", "/registrations")
            .with_body(body)
            .create_async()
            .await;
        let answer = setup.open(&token).await;
        assert_refusal_page(&answer, RegistrationRefusal::ConfigurationUnavailable);
    }
    for address in [
        "",
        "not an address",
        r#""><script>alert(1)</script>"#,
        "http://127.0.0.1:1/config",
    ] {
        let query = [("token", token.as_str()), ("openid_configuration", address)];
        let answer = setup.open_with(&query).await;
        assert_refusal_page(&answer, RegistrationRefusal::ConfigurationUnavailable);
    }
    setup.assert_still_a_draft().await;
}

#[actix_web::test]
async fn a_failed_registration_spends_the_link_but_not_the_draft() {
    let mut setup = Setup::new().await;
    let configuration = setup.configuration();
    let too_large = format!(r#"{{"client_id":"{}"}}"#, "a".repeat(600_000));
    for (status, body, refusal) in [
        (
            400,
            "<script>alert(1)</script>",
            RegistrationRefusal::NotAccepted,
        ),
        (500, "secret", RegistrationRefusal::NotAccepted),
        (302, "", RegistrationRefusal::NotAccepted),
        (
            200,
            "<script>alert(1)</script>",
            RegistrationRefusal::AnswerInvalid,
        ),
        (
            200,
            r#"{"client_id":""}"#,
            RegistrationRefusal::AnswerInvalid,
        ),
        (200, too_large.as_str(), RegistrationRefusal::AnswerInvalid),
    ] {
        setup.platform.reset();
        setup.serve_configuration(&configuration).await;
        let landing = setup
            .platform
            .mock("GET", "/landing")
            .expect(0)
            .create_async()
            .await;
        let registration = setup
            .platform
            .mock("POST", "/registrations")
            .with_status(status)
            .with_header("location", "/landing")
            .with_body(body)
            .expect(1)
            .create_async()
            .await;
        let token = setup.token().await;
        setup.assert_refused(&token, refusal).await;
        setup
            .assert_refused(&token, RegistrationRefusal::LinkInvalid)
            .await;
        registration.assert_async().await;
        landing.assert_async().await;
    }

    setup.platform.reset();
    setup.serve_configuration(&configuration).await;
    let body = answer(&setup.client_id);
    setup.serve_registration(200, &body, 1).await;
    assert_eq!(
        setup.open(&setup.token().await).await.status,
        StatusCode::OK
    );
}

#[actix_web::test]
async fn a_client_id_that_is_already_registered_is_refused() {
    let mut setup = Setup::new().await;
    let configuration = setup.configuration();
    setup.serve_configuration(&configuration).await;
    let body = answer(&setup.client_id);
    setup.serve_registration(200, &body, 1).await;
    let mut conn = setup.app.pool.acquire().await.unwrap();
    let root = setup.platform.url();
    lti_platform_registrations::insert(
        &mut conn,
        PKeyPolicy::Generate,
        LtiRegistrationState::Inactive,
        &NewLtiPlatformRegistration {
            name: "The same platform".to_string(),
            issuer: Some(root.clone()),
            client_id: Some(setup.client_id.clone()),
            auth_login_url: Some(root.clone()),
            auth_token_url: Some(root),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    setup
        .assert_refused(&setup.token().await, RegistrationRefusal::AlreadyRegistered)
        .await;
}

#[actix_web::test]
async fn of_two_uses_of_a_link_at_once_one_reaches_the_platform() {
    let mut setup = Setup::new().await;
    let configuration = setup.configuration();
    setup.serve_configuration(&configuration).await;
    let body = answer(&setup.client_id);
    let registration = setup.serve_registration(200, &body, 1).await;
    let token = setup.token().await;
    let (first, second) = tokio::join!(setup.open(&token), setup.open(&token));
    let (won, lost) = if first.status == StatusCode::OK {
        (first, second)
    } else {
        (second, first)
    };
    assert_eq!(won.status, StatusCode::OK, "{}", won.body);
    assert_refusal_page(&lost, RegistrationRefusal::LinkInvalid);
    assert_eq!(setup.deployment_ids().await, ["7"]);
    registration.assert_async().await;
}

#[actix_web::test]
async fn attempts_are_limited_per_draft_without_spending_the_link() {
    let mut setup = Setup::new().await;
    let max = usize::try_from(MAX_ATTEMPTS_PER_DRAFT_IN_HOUR).unwrap();
    let fetches = setup
        .platform
        .mock("GET", "/config")
        .with_status(500)
        .expect(max)
        .create_async()
        .await;
    let mut token = setup.token().await;
    for attempt in 0..max {
        // A new link does not add attempts.
        if attempt == max / 2 {
            token = setup.token().await;
        }
        setup
            .assert_refused(&token, RegistrationRefusal::ConfigurationUnavailable)
            .await;
    }
    let limited = setup.open(&token).await;
    assert_eq!(limited.status, StatusCode::TOO_MANY_REQUESTS);
    // Refused before anything was fetched, and the link still works.
    fetches.assert_async().await;
    let mut conn = setup.app.pool.acquire().await.unwrap();
    let draft = registration::get_draft(&mut conn, &token.into()).await;
    assert_eq!(draft.unwrap().id, setup.draft);
}

#[actix_web::test]
async fn requests_are_limited_per_client_address() {
    let app = test::init_service(
        App::new().service(web::scope("/lti").configure(crate::controllers::lti::_add_routes)),
    )
    .await;
    let mut limited = 0;
    for _ in 0..=MAX_REQUESTS_PER_IP_IN_MINUTE {
        let request = TestRequest::get()
            .uri("/lti/tool/register")
            .peer_addr("192.0.2.1:1000".parse().unwrap())
            .to_request();
        let response = test::call_service(&app, request).await;
        limited += usize::from(response.status() == StatusCode::TOO_MANY_REQUESTS);
    }
    assert_eq!(limited, 1);
}

#[actix_web::test]
async fn an_issuer_the_database_refuses_does_not_spend_the_link() {
    let mut setup = Setup::new().await;
    let body = answer(&setup.client_id);
    let registration = setup.serve_registration(200, &body, 1).await;
    let token = setup.token().await;
    let mut configuration = setup.configuration();
    configuration["issuer"] = json!(format!("{}/\u{0}", setup.platform.url()));
    setup.serve_configuration(&configuration).await;
    setup
        .assert_refused(&token, RegistrationRefusal::AddressMismatch)
        .await;

    let configuration = setup.configuration();
    setup.serve_configuration(&configuration).await;
    assert_eq!(setup.open(&token).await.status, StatusCode::OK);
    registration.assert_async().await;
}

#[actix_web::test]
async fn a_link_renewed_while_the_platform_answers_refuses_the_answer() {
    let mut setup = Setup::new().await;
    let configuration = setup.configuration();
    setup.serve_configuration(&configuration).await;
    let (asked, was_asked) = std::sync::mpsc::channel();
    let (answer_now, may_answer) = std::sync::mpsc::channel();
    let may_answer = std::sync::Mutex::new(may_answer);
    let body = answer(&setup.client_id);
    setup
        .platform
        .mock("POST", "/registrations")
        .with_body_from_request(move |_| {
            asked.send(()).unwrap();
            may_answer
                .lock()
                .unwrap()
                .recv_timeout(Duration::from_secs(10))
                .unwrap();
            body.clone().into()
        })
        .create_async()
        .await;
    let old = setup.token().await;
    let renew = async {
        while was_asked.try_recv().is_err() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let new = setup.token().await;
        answer_now.send(()).unwrap();
        new
    };
    let (refused, new) = tokio::join!(setup.open(&old), renew);
    assert_refusal_page(&refused, RegistrationRefusal::LinkInvalid);
    setup.assert_still_a_draft().await;

    setup.platform.reset();
    setup.serve_configuration(&configuration).await;
    let body = answer(&setup.client_id);
    setup.serve_registration(200, &body, 1).await;
    assert_eq!(setup.open(&new).await.status, StatusCode::OK);
}
