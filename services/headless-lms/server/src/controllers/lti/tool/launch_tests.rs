//! The login and the launch, through the real routes. Needs `REDIS_URL` and fails without it.

use std::collections::HashMap;

use actix_web::http::{StatusCode, header};
use actix_web::test::TestRequest;
use headless_lms_base::config::{DEVELOPMENT_LTI_RSA_PRIVATE_PEM, LtiConfiguration};
use headless_lms_lti::LtiTarget;
use headless_lms_lti::keys::LtiSigner;
use headless_lms_lti::protocol::roles::LtiClaimedRole;
use headless_lms_lti::state::{LaunchContent, LaunchTicket};
use headless_lms_models::test_helper::{
    edit_lti_platform_registration, insert_lti_platform_registration, insert_lti_test_exam,
};
use headless_lms_utils::secret_string::expose_option;
use jsonwebtoken::{Algorithm, EncodingKey, Header};
use mockito::{Server, ServerGuard};
use models::lti::lti_launches::{self, LtiLaunch, LtiLaunchFilters, LtiLaunchOutcome};
use models::lti::lti_platform_registrations::{self, LtiPlatformRegistration};
use models::lti::{
    LtiRegistrationState, lti_exam_publications, lti_platform_deployments,
    lti_platform_resource_links, lti_service_calls,
};
use serde_json::{Value, json};

use super::super::login::LOGIN_PATH;
use super::*;
use crate::test_helper::lti::{Answer, Browser, SITE, TestApp, connection};
use crate::test_helper::*;

const LTI: &str = "https://purl.imsglobal.org/spec/lti/claim";
const LINE_ITEM: &str = "https://lms.example.com/lineitems/3/lineitem?type_id=1";
/// With the learner's session key, as some platforms send it.
const RETURN_URL: &str = "https://lms.example.com/return?course=1&sesskey=zqx#part";
const PASTED_PUBLIC_KEY: &str = include_str!("../../mock_lti_platform/test_public_key.pem");
const PASTED_PRIVATE_KEY: &str = include_str!("../../mock_lti_platform/test_private_key.pem");

/// A committed active registration with its key set served, one deployment and a published exam.
struct Platform {
    registration: LtiPlatformRegistration,
    deployment_id: Uuid,
    exam_id: Uuid,
    signer: LtiSigner,
    /// Serves the key set until dropped.
    _server: ServerGuard,
}

impl Platform {
    async fn create() -> Self {
        let signer = LtiSigner::from_config(&LtiConfiguration::mock_conf()).unwrap();
        let mut server = Server::new_async().await;
        server
            .mock("GET", "/jwks")
            .with_header("content-type", "application/json")
            .with_body(serde_json::to_string(&signer.public_keys()).unwrap())
            .create_async()
            .await;

        let mut conn = IsolatedConn::init().await;
        let mut tx = conn.begin().await;
        let organization_id = models::organizations::insert(
            tx.as_mut(),
            PKeyPolicy::Generate,
            "",
            &Uuid::new_v4().to_string(),
            None,
            false,
        )
        .await
        .unwrap();
        let draft = insert_lti_platform_registration(tx.as_mut()).await;
        let registration = edit_lti_platform_registration(tx.as_mut(), draft.id, |new| {
            new.jwks_url = Some(format!("{}/jwks", server.url()));
            // Only this makes the service URLs' host the platform's own.
            new.auth_token_url = Some("https://lms.example.com/token".to_string());
        })
        .await;
        let deployment_id = lti_platform_deployments::insert(
            tx.as_mut(),
            PKeyPolicy::Generate,
            registration.id,
            "1",
            None,
        )
        .await
        .unwrap()
        .id;
        let exam_id = insert_lti_test_exam(tx.as_mut(), organization_id).await;
        lti_exam_publications::upsert(tx.as_mut(), exam_id, registration.id, true)
            .await
            .unwrap();
        tx.commit().await;
        Self {
            registration,
            deployment_id,
            exam_id,
            signer,
            _server: server,
        }
    }

    fn issuer(&self) -> &str {
        self.registration.issuer.as_deref().unwrap()
    }

    fn client_id(&self) -> &str {
        self.registration.client_id.as_deref().unwrap()
    }

    fn login_uri(&self) -> String {
        login_uri(self.issuer(), self.client_id())
    }

    /// A launch into the exam with the claims a platform usually sends.
    fn claims(&self, login: &Login) -> Value {
        let now = Utc::now().timestamp();
        json!({
            "iss": self.issuer(),
            "aud": self.client_id(),
            "sub": "42",
            "nonce": login.nonce,
            "iat": now,
            "exp": now + 60,
            "name": "Ada Lovelace",
            "email": "ada@example.com",
            format!("{LTI}/message_type"): "LtiResourceLinkRequest",
            format!("{LTI}/version"): "1.3.0",
            format!("{LTI}/deployment_id"): "1",
            format!("{LTI}/target_link_uri"): "https://tool.example.com/launch",
            format!("{LTI}/resource_link"): { "id": "7", "title": "The exam link" },
            format!("{LTI}/roles"): ["http://purl.imsglobal.org/vocab/lis/v2/membership#Learner"],
            format!("{LTI}/context"): { "id": "2", "title": "Course" },
            format!("{LTI}/tool_platform"): { "guid": "g", "name": "A name the platform claims" },
            format!("{LTI}/custom"): { "target": format!("exam:{}", self.exam_id) },
            format!("{LTI}/launch_presentation"): { "return_url": RETURN_URL },
            "https://purl.imsglobal.org/spec/lti-ags/claim/endpoint": {
                "scope": ["https://purl.imsglobal.org/spec/lti-ags/scope/score"],
                "lineitem": LINE_ITEM,
            },
        })
    }

    async fn log_in(&self, browser: &Browser) -> Login {
        login_of(&browser.send(login_request(&self.login_uri())).await)
    }

    /// Logs in and launches with changed claims.
    async fn launch(&self, browser: &Browser, change: impl FnOnce(&mut Value)) -> Answer {
        let login = self.log_in(browser).await;
        let mut claims = self.claims(&login);
        change(&mut claims);
        let id_token = self.sign(&claims);
        browser.send(launch_request(&login, &id_token)).await
    }

    /// As [`Self::launch`], signed with something else than the platform's key set.
    async fn launch_signed(
        &self,
        browser: &Browser,
        sign: impl FnOnce(&Value) -> String,
    ) -> Answer {
        let login = self.log_in(browser).await;
        let id_token = sign(&self.claims(&login));
        browser.send(launch_request(&login, &id_token)).await
    }

    fn sign(&self, claims: &Value) -> String {
        self.signer
            .sign(claims)
            .unwrap()
            .expose_secret()
            .to_string()
    }

    async fn set_state(&self, state: LtiRegistrationState) {
        lti_platform_registrations::set_state(&mut connection().await, self.registration.id, state)
            .await
            .unwrap();
    }
}

fn login_uri(issuer: &str, client_id: &str) -> String {
    let query = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("iss", issuer)
        .append_pair("client_id", client_id)
        .append_pair("login_hint", "hint&\"1")
        .append_pair("lti_message_hint", "message hint")
        .append_pair("target_link_uri", "https://tool.example.com/launch")
        .finish();
    format!("{LOGIN_PATH}?{query}")
}

/// A login in a window of its own.
fn login_request(uri: &str) -> TestRequest {
    TestRequest::get()
        .uri(uri)
        .insert_header(("Sec-Fetch-Dest", "document"))
}

struct Login {
    state: String,
    nonce: String,
}

fn location(answer: &Answer) -> &str {
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);
    answer
        .headers
        .get(header::LOCATION)
        .unwrap()
        .to_str()
        .unwrap()
}

fn login_of(answer: &Answer) -> Login {
    let redirect = Url::parse(location(answer)).unwrap();
    let query: HashMap<_, _> = redirect.query_pairs().into_owned().collect();
    Login {
        state: query["state"].clone(),
        nonce: query["nonce"].clone(),
    }
}

fn launch_request(login: &Login, id_token: &str) -> TestRequest {
    TestRequest::post()
        .uri(LAUNCH_PATH)
        .set_form([("state", login.state.as_str()), ("id_token", id_token)])
}

/// The ticket of an accepted launch, whose secret is only in the cookie.
fn ticket_of(answer: &Answer) -> LaunchTicket {
    let (_, code) = location(answer).split_once("/lti/continue?code=").unwrap();
    let mut cookies = answer.cookies.iter();
    let cookie = cookies.find(|cookie| cookie.name().starts_with("lti_launch_"));
    let secret = cookie.unwrap().value();
    assert!(secret.len() >= 32);
    assert!(!location(answer).contains(secret) && !answer.body.contains(secret));
    LaunchTicket {
        code: code.into(),
        browser_secret: secret.into(),
    }
}

async fn waiting(app: &TestApp, answer: &Answer) -> PendingLaunch {
    let launch = app.store.take_pending_launch(&ticket_of(answer)).await;
    launch.unwrap().unwrap()
}

/// Checks the refusal, and that the browser can neither continue nor is signed in.
async fn refused(answer: &Answer, code: LtiErrorCode) -> LtiLaunch {
    let row = answer.refusal(code).await;
    assert_eq!(row.user_id, None);
    let is_dangerous =
        |cookie: &Cookie<'_>| cookie.name().starts_with("lti_launch_") || cookie.name() == "id";
    assert!(!answer.cookies.iter().any(is_dangerous));
    row
}

/// Nothing of a refused launch may stay behind.
async fn assert_nothing_stored(platform: &Platform) {
    let target = LtiTarget::Exam(platform.exam_id);
    let links = lti_platform_resource_links::get_by_target(&mut connection().await, target)
        .await
        .unwrap();
    assert!(links.is_empty());
    assert_eq!(enrollments(platform.exam_id).await, 0);
}

async fn enrollments(exam_id: Uuid) -> usize {
    models::exams::get_enrolled_user_ids(&mut connection().await, exam_id)
        .await
        .unwrap()
        .len()
}

#[actix_web::test]
async fn a_valid_launch_waits_on_the_continue_page() {
    let app = TestApp::new().await;
    let browser = app.guest();
    let platform = Platform::create().await;
    let answer = browser.send(login_request(&platform.login_uri())).await;
    // The popup relay of the content picker needs the opener.
    assert!(!answer.headers.contains_key("cross-origin-opener-policy"));
    let redirect = Url::parse(location(&answer)).unwrap();
    let auth_url = platform.registration.auth_login_url.clone().unwrap();
    assert!(redirect.as_str().starts_with(&format!("{auth_url}?")));
    let query: HashMap<_, _> = redirect.query_pairs().into_owned().collect();
    let redirect_uri = format!("{SITE}{LAUNCH_PATH}");
    for (name, value) in [
        ("scope", "openid"),
        ("response_type", "id_token"),
        ("response_mode", "form_post"),
        ("prompt", "none"),
        ("client_id", platform.client_id()),
        ("redirect_uri", &redirect_uri),
        ("login_hint", "hint&\"1"),
        ("lti_message_hint", "message hint"),
    ] {
        assert_eq!(query[name], value, "{name}");
    }

    let login = login_of(&answer);
    let id_token = platform.sign(&platform.claims(&login));
    let state_cookie = state_cookie_name(&login.state.as_str().into());
    assert!(browser.cookie(&state_cookie).is_some());
    let answer = browser.send(launch_request(&login, &id_token)).await;
    assert!(!answer.headers.contains_key("cross-origin-opener-policy"));
    assert_eq!(browser.cookie(&state_cookie), None);
    // No launch signs anyone in, so there is no session cookie either.
    assert_eq!(answer.cookies.len(), 2);
    let pending = waiting(&app, &answer).await;
    assert_eq!(pending.registration_id, platform.registration.id);
    assert_eq!(pending.deployment_id, platform.deployment_id);
    assert_eq!(pending.sub.as_deref(), Some("42"));
    let LaunchContent::Open {
        target,
        resource_link_id,
        return_url,
    } = pending.content
    else {
        panic!("not for a target");
    };
    assert_eq!(target, LtiTarget::Exam(platform.exam_id));
    assert_eq!(pending.roles, [LtiClaimedRole::Learner]);
    assert_eq!(return_url.as_deref(), Some(RETURN_URL));
    assert_eq!(pending.locale, None);
    // The confirm page presents it as fact.
    assert_eq!(pending.platform_name, platform.registration.name);
    assert_eq!(expose_option(&pending.identity.name), Some("Ada Lovelace"));

    let mut conn = connection().await;
    let link = lti_platform_resource_links::get_by_id(&mut conn, resource_link_id)
        .await
        .unwrap();
    assert_eq!(link.lti_platform_deployment_id, platform.deployment_id);
    assert_eq!(link.resource_link_id, "7");
    assert_eq!(link.target, LtiTarget::Exam(platform.exam_id));
    assert_eq!(link.title.as_deref(), Some("The exam link"));
    assert_eq!(link.context_id.as_deref(), Some("2"));
    // It is used once a check has passed.
    assert_eq!(link.line_item_url, None);
    assert_eq!(link.named_line_item_url.as_deref(), Some(LINE_ITEM));
    // The launch asks the platform nothing, so a service that is down cannot stop it.
    let calls = lti_service_calls::get_page(&mut conn, Some(platform.registration.id), false, 1, 0);
    assert_eq!(calls.await.unwrap(), []);

    let row = lti_launches::get_by_id(&mut conn, pending.launch_id)
        .await
        .unwrap();
    assert_eq!(row.outcome, LtiLaunchOutcome::Succeeded);
    assert_eq!(
        row.lti_platform_registration_id,
        Some(platform.registration.id)
    );
    assert_eq!(row.lti_platform_deployment_id, Some(platform.deployment_id));
    assert_eq!(row.message_type.as_deref(), Some("LtiResourceLinkRequest"));
    assert_eq!(row.target, Some(link.target.to_string()));
    assert_eq!(row.error_detail, None);
    let claims = row.claims.as_ref().unwrap();
    assert_eq!(claims["sub"], "42");
    let presentation = &claims[format!("{LTI}/launch_presentation")];
    assert_eq!(presentation["return_url"], "https://lms.example.com/return");
    // Neither row, the claims included, holds who the learner is.
    let stored = format!("{row:?} {link:?}");
    assert!(!stored.contains("Ada") && !stored.contains("ada@"));
    assert_eq!(enrollments(platform.exam_id).await, 0);

    // The same post again finds its state spent.
    let again = browser.send(launch_request(&login, &id_token)).await;
    refused(&again, LtiErrorCode::StateMissing).await;
}

#[actix_web::test]
async fn unusable_service_urls_are_left_out_of_a_launch_that_works() {
    let app = TestApp::new().await;
    let browser = app.guest();
    let platform = Platform::create().await;

    const AGS: &str = "https://purl.imsglobal.org/spec/lti-ags/claim/endpoint";
    let with_password = "https://user:hunter2@lms.example.com/x";
    let with_user = "https://user@lms.example.com/x";
    let elsewhere = "https://other.example.com/x?secret=1";
    let mut in_use = None;
    for (line_item, line_items, ignored) in [
        (LINE_ITEM, with_user, "lineitems"),
        (with_password, LINE_ITEM, "lineitem"),
        ("not a url", LINE_ITEM, "lineitem"),
        (elsewhere, LINE_ITEM, "lineitem"),
        (LINE_ITEM, elsewhere, "lineitems"),
        (
            "https://lms.example.com:8443/x",
            "http://lms.example.com/x",
            "lineitem, lineitems",
        ),
        (
            "https://lms.example.com@other.example.com/x",
            elsewhere,
            "lineitem. Ignored service URLs that are not on the platform's site: lineitems",
        ),
    ] {
        let answer = platform
            .launch(&browser, |claims| {
                claims[AGS]["lineitem"] = json!(line_item);
                claims[AGS]["lineitems"] = json!(line_items);
            })
            .await;
        let pending = waiting(&app, &answer).await;
        let LaunchContent::Open {
            resource_link_id, ..
        } = pending.content
        else {
            panic!("not for a target");
        };
        let mut conn = connection().await;
        let link = lti_platform_resource_links::get_by_id(&mut conn, resource_link_id)
            .await
            .unwrap();
        let kept = |url: &'static str| (url == LINE_ITEM).then_some(url);
        // Every launch is of the same link. One without a usable line item leaves the one in use.
        assert_eq!(link.line_item_url.as_deref(), in_use);
        let named = in_use.is_none().then_some(LINE_ITEM);
        assert_eq!(link.named_line_item_url.as_deref(), named);
        let mut tx = conn.begin().await.unwrap();
        lti_platform_resource_links::confirm_line_item(&mut tx, link.id, LINE_ITEM)
            .await
            .unwrap();
        tx.commit().await.unwrap();
        in_use = Some(LINE_ITEM);
        assert_eq!(link.line_items_url.as_deref(), kept(line_items));

        let row = lti_launches::get_by_id(&mut conn, pending.launch_id)
            .await
            .unwrap();
        assert_eq!(row.outcome, LtiLaunchOutcome::Succeeded);
        let detail = row.error_detail.unwrap();
        assert!(detail.ends_with(&format!(": {ignored}")), "{detail}");

        // The logged claims keep the URLs, but not who they log in as.
        let logged = |url: &'static str| match url {
            "not a url" => Value::Null,
            _ if url == with_password || url == with_user => json!("https://lms.example.com/x"),
            "https://lms.example.com@other.example.com/x" => json!("https://other.example.com/x"),
            _ => json!(url),
        };
        let claims = row.claims.unwrap();
        assert_eq!(claims[AGS]["lineitem"], logged(line_item));
        assert_eq!(claims[AGS]["lineitems"], logged(line_items));
        assert!(!detail.contains("other.example.com"), "{detail}");
        for text in [detail, claims.to_string()] {
            assert!(
                !text.contains("hunter2") && !text.contains("user@"),
                "{text}"
            );
        }
    }
}

#[actix_web::test]
async fn the_continue_page_knows_the_platforms_language() {
    let app = TestApp::new().await;
    let platform = Platform::create().await;
    let answer = platform
        .launch(&app.guest(), |claims| {
            claims[format!("{LTI}/launch_presentation")]["locale"] = json!("fi");
        })
        .await;
    assert_eq!(waiting(&app, &answer).await.locale.as_deref(), Some("fi"));
}

#[actix_web::test]
async fn a_student_preview_waits_as_nobody() {
    let app = TestApp::new().await;
    let platform = Platform::create().await;
    let answer = platform
        .launch(&app.guest(), |claims| {
            claims[format!("{LTI}/roles")] = json!([
                "http://purl.imsglobal.org/vocab/lis/v2/membership#Learner",
                "http://purl.imsglobal.org/vocab/lti/system/person#TestUser"
            ]);
        })
        .await;
    assert_eq!(waiting(&app, &answer).await.sub, None);
}

#[actix_web::test]
async fn the_continue_page_knows_whether_a_page_in_the_frame_waits() {
    let app = TestApp::new().await;
    let browser = app.guest();
    let platform = Platform::create().await;
    for (uri, expected) in [
        (platform.login_uri(), false),
        (format!("{}&from_frame=1", platform.login_uri()), true),
    ] {
        let login = login_of(&browser.send(login_request(&uri)).await);
        let id_token = platform.sign(&platform.claims(&login));
        let answer = browser.send(launch_request(&login, &id_token)).await;
        assert_eq!(waiting(&app, &answer).await.from_frame, expected);
    }
}

#[actix_web::test]
async fn login_also_works_as_a_post() {
    let app = TestApp::new().await;
    let browser = app.guest();
    let platform = Platform::create().await;
    let request = TestRequest::post()
        .uri(LOGIN_PATH)
        .insert_header(("Sec-Fetch-Dest", "document"))
        .set_form([
            ("iss", platform.issuer()),
            ("client_id", platform.client_id()),
            ("login_hint", "1"),
        ]);
    let login = login_of(&browser.send(request).await);
    let id_token = platform.sign(&platform.claims(&login));
    ticket_of(&browser.send(launch_request(&login, &id_token)).await);
}

#[actix_web::test]
async fn a_framed_login_offers_a_new_window() {
    let app = TestApp::new().await;
    let browser = app.guest();
    let platform = Platform::create().await;
    let uri = platform.login_uri();
    let button = format!(r#"<form method="post" action="{LOGIN_PATH}" target="_blank""#);

    let framed = TestRequest::get()
        .uri(&uri)
        .insert_header(("Sec-Fetch-Dest", "iframe"));
    let answer = browser.send(framed).await;
    assert_eq!(answer.status, StatusCode::OK);
    assert!(answer.cookies.is_empty());
    assert!(answer.body.contains(&button));
    assert!(!answer.body.contains("<script>"));
    for input in [
        format!(r#"name="iss" value="{}""#, platform.issuer()),
        format!(r#"name="client_id" value="{}""#, platform.client_id()),
        r#"name="login_hint" value="hint&amp;&quot;1""#.to_string(),
        r#"name="lti_message_hint" value="message hint""#.to_string(),
    ] {
        assert!(answer.body.contains(&input), "{input}: {}", answer.body);
    }

    // Without the header the page finds out itself, so it must be able to go either way.
    let answer = browser.send(TestRequest::get().uri(&uri)).await;
    assert_eq!(answer.status, StatusCode::OK);
    assert!(answer.body.contains(&button));
    assert!(answer.body.contains("window.top === window.self"));
    let auth_url = platform.registration.auth_login_url.as_deref().unwrap();
    let next = format!(r#"id="next" href="{auth_url}?"#);
    assert!(answer.body.contains(&next));
    assert!(answer.cookies[0].name().starts_with("lti_state_"));
}

#[actix_web::test]
async fn the_state_cookie_reaches_a_cross_site_post_over_https() {
    let cookie_on = |base_url: &str| {
        let mut app_conf = init_app_conf().unwrap();
        app_conf.base_url = base_url.to_string();
        let mut response = HttpResponse::Ok().finish();
        set_state_cookie(&mut response, &"state".into(), &app_conf).unwrap();
        response.cookies().next().unwrap().into_owned()
    };
    let https = cookie_on("https://courses.example.com");
    assert_eq!(https.http_only(), Some(true));
    assert_eq!(https.secure(), Some(true));
    assert_eq!(https.same_site(), Some(SameSite::None));
    assert_eq!(https.max_age(), Some(CookieDuration::minutes(10)));
    assert_eq!(https.path(), Some(LAUNCH_PATH));

    let http = cookie_on(SITE);
    assert_eq!(http.http_only(), Some(true));
    assert_eq!(http.same_site(), Some(SameSite::Lax));
    assert_ne!(http.secure(), Some(true));
}

#[actix_web::test]
async fn a_login_from_an_unknown_or_inactive_platform_is_refused() {
    let app = TestApp::new().await;
    let browser = app.guest();
    let platform = Platform::create().await;
    let other = Platform::create().await;

    for uri in [
        login_uri("https://unknown.example.com", platform.client_id()),
        // The issuer alone must not be enough.
        login_uri(platform.issuer(), "another-client"),
        login_uri(platform.issuer(), other.client_id()),
        login_uri("4\0", platform.client_id()),
        login_uri(platform.issuer(), "4\0"),
        format!("{LOGIN_PATH}?iss={}", platform.issuer()),
        LOGIN_PATH.to_string(),
    ] {
        let answer = browser.send(login_request(&uri)).await;
        assert!(
            answer
                .cookies
                .iter()
                .all(|cookie| cookie.name() == RETURN_COOKIE)
        );
        let row = refused(&answer, LtiErrorCode::UnknownRegistration).await;
        assert_eq!(row.lti_platform_registration_id, None);
        assert!(row.error_detail.is_some());
    }

    let without_hint = format!(
        "{LOGIN_PATH}?iss={}&client_id={}",
        platform.issuer(),
        platform.client_id()
    );
    let answer = browser.send(login_request(&without_hint)).await;
    refused(&answer, LtiErrorCode::InvalidClaims).await;

    for state in [
        LtiRegistrationState::Inactive,
        LtiRegistrationState::Pending,
    ] {
        platform.set_state(state).await;
        let answer = browser.send(login_request(&platform.login_uri())).await;
        let row = refused(&answer, LtiErrorCode::RegistrationInactive).await;
        assert_eq!(
            row.lti_platform_registration_id,
            Some(platform.registration.id)
        );
    }
}

#[actix_web::test]
async fn a_registration_deactivated_or_deleted_after_the_login_is_refused() {
    let app = TestApp::new().await;
    let browser = app.guest();
    let platform = Platform::create().await;
    let mut launches = vec![];
    for _ in 0..3 {
        let login = platform.log_in(&browser).await;
        let id_token = platform.sign(&platform.claims(&login));
        launches.push(launch_request(&login, &id_token));
    }
    let last = launches.pop().unwrap();

    let states = [
        LtiRegistrationState::Inactive,
        LtiRegistrationState::Pending,
    ];
    for (launch, state) in launches.into_iter().zip(states) {
        platform.set_state(state).await;
        let answer = browser.send(launch).await;
        refused(&answer, LtiErrorCode::RegistrationInactive).await;
    }

    lti_platform_registrations::delete(&mut connection().await, platform.registration.id)
        .await
        .unwrap();
    let answer = browser.send(last).await;
    refused(&answer, LtiErrorCode::UnknownRegistration).await;
    assert_nothing_stored(&platform).await;
}

#[actix_web::test]
async fn a_launch_without_its_own_login_is_refused() {
    let app = TestApp::new().await;
    let browser = app.guest();
    let platform = Platform::create().await;
    let login = platform.log_in(&browser).await;
    let id_token = platform.sign(&platform.claims(&login));
    let launch = || TestRequest::post().uri(LAUNCH_PATH);
    for request in [
        launch(),
        launch().set_form([("id_token", id_token.as_str())]),
        launch().set_form([("state", "unknown"), ("id_token", id_token.as_str())]),
    ] {
        let answer = browser.send(request).await;
        refused(&answer, LtiErrorCode::StateMissing).await;
    }
    let older = launch().set_form([
        ("lti_message_type", "basic-lti-launch-request"),
        ("lti_version", "LTI-1p0"),
    ]);
    let answer = browser.send(older).await;
    refused(&answer, LtiErrorCode::UnsupportedVersion).await;

    // Another browser has a login of its own, but not this one.
    let other = app.guest();
    platform.log_in(&other).await;
    let answer = other.send(launch_request(&login, &id_token)).await;
    let row = refused(&answer, LtiErrorCode::StateMismatch).await;
    assert_eq!(
        row.lti_platform_registration_id,
        Some(platform.registration.id)
    );
    // The attempt has spent the state.
    let answer = browser.send(launch_request(&login, &id_token)).await;
    refused(&answer, LtiErrorCode::StateMissing).await;

    // Without the cookie, and with another value in it.
    for value in [None, Some("something else")] {
        let login = platform.log_in(&browser).await;
        let id_token = platform.sign(&platform.claims(&login));
        let mut request = launch_request(&login, &id_token);
        if let Some(value) = value {
            let name = state_cookie_name(&login.state.as_str().into());
            request = request.cookie(Cookie::new(name, value));
        }
        let answer = app.guest().send(request).await;
        refused(&answer, LtiErrorCode::StateMismatch).await;
    }
    assert_nothing_stored(&platform).await;
}

#[actix_web::test]
async fn an_answer_without_a_token_is_logged_with_the_platforms_error() {
    let app = TestApp::new().await;
    let browser = app.guest();
    let platform = Platform::create().await;
    let login = platform.log_in(&browser).await;
    let request = TestRequest::post().uri(LAUNCH_PATH).set_form([
        ("state", login.state.as_str()),
        // Postgres refuses NUL, which must not cost the log row.
        ("error", "login_required\0"),
        ("error_description", "Invalid prompt"),
    ]);
    let answer = browser.send(request).await;
    let row = refused(&answer, LtiErrorCode::PlatformRefused).await;
    let detail = row.error_detail.unwrap();
    assert!(detail.contains("login_required") && detail.contains("Invalid prompt"));
}

#[actix_web::test]
async fn the_log_names_the_claim_with_the_wrong_type_but_not_its_value() {
    let app = TestApp::new().await;
    let browser = app.guest();
    let platform = Platform::create().await;
    let answer = platform
        .launch(&browser, |claims| {
            claims[format!("{LTI}/roles")] = json!("a-role-as-text");
        })
        .await;
    let row = refused(&answer, LtiErrorCode::InvalidClaims).await;
    let detail = row.error_detail.unwrap();
    assert!(detail.contains("claim/roles") && !detail.contains("a-role-as-text"));

    for (claim, value, named) in [
        ("name".to_string(), json!(5), "claim name"),
        ("email".to_string(), json!(["ada"]), "claim email"),
        ("iss".to_string(), json!(5), "claim iss"),
        ("exp".to_string(), json!("soon"), "claim exp"),
        (
            format!("{LTI}/roles"),
            Value::Null,
            "claim roles is missing",
        ),
        (
            format!("{LTI}/resource_link"),
            Value::Null,
            "claim resource_link is missing",
        ),
    ] {
        let answer = platform
            .launch(&browser, |claims| claims[&claim] = value)
            .await;
        let row = refused(&answer, LtiErrorCode::InvalidClaims).await;
        let detail = row.error_detail.unwrap();
        assert!(detail.contains(named), "{claim}: {detail}");
    }
}

/// Changes a launch into a request for content.
fn ask_for_content(claims: &mut Value, accepted_type: &str, return_url: &str) {
    claims[format!("{LTI}/message_type")] = json!("LtiDeepLinkingRequest");
    claims["https://purl.imsglobal.org/spec/lti-dl/claim/deep_linking_settings"] = json!({
        "deep_link_return_url": return_url,
        "accept_types": [accepted_type],
        "accept_presentation_document_targets": ["window"],
        "data": "the platform's own",
    });
}

#[actix_web::test]
async fn a_request_for_content_that_cannot_be_answered_goes_back_to_the_platform() {
    let app = TestApp::new().await;
    let browser = app.guest();
    let platform = Platform::create().await;
    let back = format!("{}/content", platform.issuer());

    for (accepted_type, has_user) in [("file", true), ("ltiResourceLink", false)] {
        let answer = platform
            .launch(&browser, |claims| {
                ask_for_content(claims, accepted_type, &back);
                if !has_user {
                    claims["sub"] = Value::Null;
                }
            })
            .await;
        let (action, form) = answer.form();
        assert_eq!(action, back);
        let answer = SecretString::from(form["JWT"].clone());
        let claims = app.signer.verify(&answer).unwrap().into_value();
        let claim =
            |name: &str| &claims[format!("https://purl.imsglobal.org/spec/lti-dl/claim/{name}")];
        assert_eq!(claim("content_items"), &json!([]));
        assert_eq!(claim("data"), &json!("the platform's own"));
        let reason = claim("errormsg").as_str();
        assert!(reason.is_some_and(|text| !text.is_empty()));
    }
    assert_eq!(logged_refusals(&platform).await, 2);

    let elsewhere = platform
        .launch(&browser, |claims| {
            ask_for_content(claims, "file", "https://evil.example.com/content");
        })
        .await;
    assert!(!elsewhere.body.contains("evil.example.com"));
    refused(&elsewhere, LtiErrorCode::InvalidClaims).await;
}

#[actix_web::test]
async fn a_nul_in_a_claim_is_refused_and_no_failure_of_ours() {
    let app = TestApp::new().await;
    let browser = app.guest();
    let platform = Platform::create().await;
    let nul = "4\u{0}2";
    for (claim, value) in [
        ("sub".to_string(), json!(nul)),
        (format!("{LTI}/context"), json!({ "id": nul })),
        (format!("{LTI}/resource_link"), json!({ "id": nul })),
        (
            format!("{LTI}/resource_link"),
            json!({ "id": "1", "title": nul }),
        ),
    ] {
        let answer = platform
            .launch(&browser, |claims| claims[claim] = value)
            .await;
        refused(&answer, LtiErrorCode::InvalidClaims).await;
    }
}

#[actix_web::test]
async fn a_launch_refused_after_a_valid_token_keeps_the_way_back() {
    let app = TestApp::new().await;
    let platform = Platform::create().await;
    let back = format!("{}/return", platform.issuer());
    let request = |login: &Login, back: &str| {
        let mut claims = platform.claims(login);
        claims[format!("{LTI}/launch_presentation")] = json!({ "return_url": back });
        claims[format!("{LTI}/custom")] = json!({ "target": "nonsense" });
        launch_request(login, &platform.sign(&claims))
    };
    let elsewhere = "https://evil.example.com/return";
    for (url, expected) in [(back.as_str(), Some(back.as_str())), (elsewhere, None)] {
        // The localized page reads a cookie; the plain one has the link itself.
        let browser = app.guest();
        let login = platform.log_in(&browser).await;
        let window = request(&login, url).insert_header(("Sec-Fetch-Dest", "document"));
        let answer = browser.send(window).await;
        refused(&answer, LtiErrorCode::InvalidTarget).await;
        let cookie = browser.cookie(RETURN_COOKIE);
        let kept = cookie.map(|value| {
            let pairs = format!("url={value}");
            let mut pairs = url::form_urlencoded::parse(pairs.as_bytes()).into_owned();
            pairs.next().unwrap().1
        });
        assert_eq!(kept.as_deref(), expected);

        let login = platform.log_in(&browser).await;
        let answer = browser.send(request(&login, url)).await;
        refused(&answer, LtiErrorCode::InvalidTarget).await;
        let link = format!("<a href=\"{url}\">");
        assert_eq!(answer.body.contains(&link), expected.is_some());
    }
}

#[actix_web::test]
async fn a_token_with_wrong_claims_is_refused() {
    let app = TestApp::new().await;
    let browser = app.guest();
    let platform = Platform::create().await;
    let now = Utc::now().timestamp();
    let jwt = |name: &str| name.to_string();
    let lti = |name: &str| format!("{LTI}/{name}");
    let target = |target: String| json!({ "target": target });
    for (claim, value, code) in [
        (jwt("iss"), json!("https://x"), LtiErrorCode::WrongIssuer),
        (jwt("aud"), json!("other"), LtiErrorCode::WrongAudience),
        (jwt("exp"), json!(now - 120), LtiErrorCode::TokenExpired),
        (jwt("iat"), json!(now + 600), LtiErrorCode::ClockSkew),
        (jwt("iat"), json!(now - 7200), LtiErrorCode::ClockSkew),
        (jwt("nonce"), json!("other"), LtiErrorCode::NonceMismatch),
        (jwt("nonce"), Value::Null, LtiErrorCode::NonceMismatch),
        (
            lti("version"),
            json!("1.1"),
            LtiErrorCode::UnsupportedVersion,
        ),
        (
            lti("message_type"),
            json!("LtiStartProctoring"),
            LtiErrorCode::UnsupportedMessageType,
        ),
        (
            lti("message_type"),
            json!("LtiDeepLinkingResponse"),
            LtiErrorCode::UnsupportedMessageType,
        ),
        (
            lti("resource_link"),
            Value::Null,
            LtiErrorCode::InvalidClaims,
        ),
        (lti("custom"), json!({}), LtiErrorCode::InvalidTarget),
        (
            lti("custom"),
            target("exam:1".to_string()),
            LtiErrorCode::InvalidTarget,
        ),
        (
            lti("custom"),
            target(format!("exam:{}", Uuid::new_v4())),
            LtiErrorCode::TargetNotFound,
        ),
        (
            lti("custom"),
            target(format!("page:{}", Uuid::new_v4())),
            LtiErrorCode::TargetNotFound,
        ),
    ] {
        let answer = platform
            .launch(&browser, |claims| claims[&claim] = value)
            .await;
        let row = refused(&answer, code).await;
        assert_eq!(
            row.lti_platform_registration_id,
            Some(platform.registration.id)
        );
        assert!(!format!("{row:?}").contains("Ada"));
        // The code of a target that is not found says enough.
        if code != LtiErrorCode::TargetNotFound {
            assert!(row.error_detail.is_some(), "{claim}: {code}");
        }
    }

    let answer = platform
        .launch(&browser, |claims| {
            claims[lti("deployment_id")] = json!("99");
        })
        .await;
    let row = refused(&answer, LtiErrorCode::UnknownDeployment).await;
    assert_eq!(row.error_detail.as_deref(), Some("Deployment id 99"));
    assert_nothing_stored(&platform).await;
}

/// An `id_token` signed with a key given as PEM.
fn signed_with(pem: &str, algorithm: Algorithm, kid: Option<&str>, claims: &Value) -> String {
    let mut header = Header::new(algorithm);
    header.kid = kid.map(str::to_string);
    let key = EncodingKey::from_rsa_pem(pem.as_bytes()).unwrap();
    jsonwebtoken::encode(&header, claims, &key).unwrap()
}

#[actix_web::test]
async fn a_token_the_platform_did_not_sign_is_refused() {
    let app = TestApp::new().await;
    let browser = app.guest();
    let platform = Platform::create().await;
    let answer = platform
        .launch_signed(&browser, |claims| {
            let signed = platform.sign(claims);
            let mut other = claims.clone();
            other["sub"] = json!("43");
            let other = platform.sign(&other);
            let (unsigned, _) = signed.rsplit_once('.').unwrap();
            let (_, signature) = other.rsplit_once('.').unwrap();
            format!("{unsigned}.{signature}")
        })
        .await;
    refused(&answer, LtiErrorCode::BadSignature).await;

    let pem = DEVELOPMENT_LTI_RSA_PRIVATE_PEM;
    for kid in [Some("unknown"), None] {
        let sign = |claims: &Value| signed_with(pem, Algorithm::RS256, kid, claims);
        let answer = platform.launch_signed(&browser, sign).await;
        refused(&answer, LtiErrorCode::UnknownKey).await;
    }
    let answer = platform
        .launch_signed(&browser, |_| "not a token".to_string())
        .await;
    refused(&answer, LtiErrorCode::MalformedToken).await;
    assert_nothing_stored(&platform).await;
}

#[actix_web::test]
async fn a_pasted_key_checks_a_token_whatever_its_kid_is() {
    let app = TestApp::new().await;
    let browser = app.guest();
    let platform = Platform::create().await;
    edit_lti_platform_registration(&mut connection().await, platform.registration.id, |new| {
        // The key set at the URL is still served, but must not be used.
        new.public_key_pem = Some(PASTED_PUBLIC_KEY.to_string());
    })
    .await;

    for kid in [None, Some("unexpected")] {
        let changed = |claim: String, value: &'static str| {
            move |claims: &Value| {
                let mut claims = claims.clone();
                claims[claim] = json!(value);
                signed_with(PASTED_PRIVATE_KEY, Algorithm::RS256, kid, &claims)
            }
        };
        let sign = changed(format!("{LTI}/deployment_id"), "99");
        let answer = platform.launch_signed(&browser, sign).await;
        let row = refused(&answer, LtiErrorCode::UnknownDeployment).await;
        assert_eq!(row.error_detail.as_deref(), Some("Deployment id 99"));

        let sign = changed("aud".to_string(), "another-client");
        let answer = platform.launch_signed(&browser, sign).await;
        refused(&answer, LtiErrorCode::WrongAudience).await;

        for (pem, algorithm, code) in [
            (
                DEVELOPMENT_LTI_RSA_PRIVATE_PEM,
                Algorithm::RS256,
                LtiErrorCode::BadSignature,
            ),
            (
                PASTED_PRIVATE_KEY,
                Algorithm::RS512,
                LtiErrorCode::MalformedToken,
            ),
        ] {
            let sign = |claims: &Value| signed_with(pem, algorithm, kid, claims);
            let answer = platform.launch_signed(&browser, sign).await;
            refused(&answer, code).await;
        }
    }
    // The key set's own key, under its own `kid`.
    let answer = platform.launch(&browser, |_| {}).await;
    refused(&answer, LtiErrorCode::BadSignature).await;
    assert_nothing_stored(&platform).await;

    for kid in [None, Some("unexpected")] {
        let sign = |claims: &Value| signed_with(PASTED_PRIVATE_KEY, Algorithm::RS256, kid, claims);
        ticket_of(&platform.launch_signed(&browser, sign).await);
    }
}

#[actix_web::test]
async fn an_exam_that_is_unpublished_published_elsewhere_or_deleted_is_refused() {
    let app = TestApp::new().await;
    let browser = app.guest();
    let platform = Platform::create().await;
    let other = Platform::create().await;

    let answer = platform
        .launch(&browser, |claims| {
            let target = format!("exam:{}", other.exam_id);
            claims[format!("{LTI}/custom")] = json!({ "target": target });
        })
        .await;
    let row = refused(&answer, LtiErrorCode::TargetNotPublished).await;
    assert_eq!(row.target, Some(format!("exam:{}", other.exam_id)));
    assert_nothing_stored(&other).await;

    // The link has worked before, which does not help a new launch.
    ticket_of(&platform.launch(&browser, |_| {}).await);
    let mut conn = connection().await;
    let publication = lti_exam_publications::get_by_exam_and_registration(
        &mut conn,
        platform.exam_id,
        platform.registration.id,
    )
    .await
    .unwrap()
    .unwrap();
    lti_exam_publications::delete(&mut conn, publication.id)
        .await
        .unwrap();
    let answer = platform.launch(&browser, |_| {}).await;
    refused(&answer, LtiErrorCode::TargetNotPublished).await;

    models::exams::delete_for_testing(&mut conn, platform.exam_id)
        .await
        .unwrap();
    let answer = platform.launch(&browser, |_| {}).await;
    refused(&answer, LtiErrorCode::TargetNotFound).await;
}

#[actix_web::test]
async fn nothing_opens_while_redis_is_unreachable() {
    let app = TestApp::with_cache(Cache::new("redis://127.0.0.1:1").unwrap()).await;
    let platform = Platform::create().await;
    let state = SecretString::from("state");
    let login = Login {
        state: "state".to_string(),
        nonce: "nonce".to_string(),
    };
    let id_token = platform.sign(&platform.claims(&login));
    let cookie = Cookie::new(state_cookie_name(&state), "state");
    for request in [
        login_request(&platform.login_uri()),
        launch_request(&login, &id_token).cookie(cookie),
    ] {
        let answer = app.guest().send(request).await;
        assert_eq!(answer.status, StatusCode::INTERNAL_SERVER_ERROR);
        assert!(answer.body.contains("<code>internal_error</code>"));
    }
    assert_eq!(logged_refusals(&platform).await, 1);
    assert_nothing_stored(&platform).await;
}

#[actix_web::test]
async fn a_refusal_in_a_window_of_its_own_goes_to_the_localized_page() {
    let app = TestApp::new().await;
    let browser = app.guest();
    let platform = Platform::create().await;

    let unknown = login_uri("https://unknown.example.com", "client");
    let in_window = login_request(&unknown);
    // It may be in a frame, which the localized page refuses.
    let anywhere = TestRequest::get().uri(&unknown);
    for (request, status) in [
        (in_window, StatusCode::SEE_OTHER),
        (anywhere, StatusCode::BAD_REQUEST),
    ] {
        let answer = browser.send(request).await;
        assert_eq!(answer.status, status);
        refused(&answer, LtiErrorCode::UnknownRegistration).await;
    }
    for (destination, status) in [
        ("document", StatusCode::SEE_OTHER),
        ("iframe", StatusCode::BAD_REQUEST),
    ] {
        let login = platform.log_in(&browser).await;
        let request =
            launch_request(&login, "not a token").insert_header(("Sec-Fetch-Dest", destination));
        let answer = browser.send(request).await;
        assert_eq!(answer.status, status);
        refused(&answer, LtiErrorCode::MalformedToken).await;
    }

    // Only the plain page tells to use a new window.
    let login = platform.log_in(&browser).await;
    let id_token = platform.sign(&platform.claims(&login));
    let request = launch_request(&login, &id_token).insert_header(("Sec-Fetch-Dest", "document"));
    let answer = app.guest().send(request).await;
    assert!(answer.body.contains("new window"));
    refused(&answer, LtiErrorCode::StateMismatch).await;
}

/// The refusals logged for the platform.
async fn logged_refusals(platform: &Platform) -> i64 {
    let filters = LtiLaunchFilters {
        registration_id: Some(platform.registration.id),
        outcome: Some(LtiLaunchOutcome::Rejected),
        ..Default::default()
    };
    let page = lti_launches::get_page(&mut connection().await, &filters, 1, 0).await;
    page.unwrap().first().map_or(0, |row| row.total_count)
}

#[actix_web::test]
async fn refusals_without_a_valid_token_stop_being_logged_over_the_limit() {
    let app = TestApp::new().await;
    let browser = app.guest();
    let platform = Platform::create().await;
    let without_hint = format!(
        "{LOGIN_PATH}?iss={}&client_id={}",
        platform.issuer(),
        platform.client_id()
    );
    // Uses up what is left of the quota. Repeated below, because it refills all the time.
    let use_up_quota = || {
        let key = || browser.address.to_string();
        (0..)
            .take_while(|_| UNPROVEN_REFUSAL_LIMITS.check_key(key()).is_ok())
            .count()
    };

    let answer = browser.send(login_request(&without_hint)).await;
    refused(&answer, LtiErrorCode::InvalidClaims).await;
    // The refusal was counted, unless its share has been refilled since.
    let left = u64::try_from(use_up_quota()).unwrap();
    assert!((UNPROVEN_REFUSALS_PER_HOUR - 1..=UNPROVEN_REFUSALS_PER_HOUR).contains(&left));

    // The localized page and the plain one, from both endpoints.
    let answer = browser.send(login_request(&without_hint)).await;
    let expected = "/lti/continue?error=invalid_claims&problem=invalid_request";
    assert!(location(&answer).ends_with(expected));
    let login = platform.log_in(&browser).await;
    use_up_quota();
    let answer = browser.send(launch_request(&login, "not a token")).await;
    assert_eq!(answer.status, StatusCode::BAD_REQUEST);
    assert!(answer.body.contains("malformed_token"));
    assert!(!answer.body.contains("Reference"));
    assert_eq!(logged_refusals(&platform).await, 1);

    // Another address has a quota of its own.
    let answer = app.guest().send(login_request(&without_hint)).await;
    refused(&answer, LtiErrorCode::InvalidClaims).await;

    // Launches with a valid token work and are logged as before.
    use_up_quota();
    ticket_of(&platform.launch(&browser, |_| {}).await);
    let answer = platform
        .launch(&browser, |claims| {
            claims[format!("{LTI}/custom")] = json!({ "target": "nonsense" });
        })
        .await;
    refused(&answer, LtiErrorCode::InvalidTarget).await;
}
