use std::collections::HashMap;

use actix_web::http::{StatusCode, header};
use actix_web::test::TestRequest;
use headless_lms_lti::protocol::roles::LtiClaimedRole;
use headless_lms_lti::protocol::validation::{Expected, validate_payload};
use models::lti::lti_launches::{self, LtiLaunchFilters, LtiLaunchOutcome};
use models::lti::lti_tool_notices::{self, LtiToolNoticeContent};
use models::lti::lti_tool_registrations::NewLtiToolRegistration;
use models::lti::lti_tool_resource_links::{self, LtiToolPlacement, NewLtiToolResourceLink};
use models::lti::{lti_tool_resource_link_users, lti_tool_user_ids};
use models::roles::{RoleDomain, UserRole};
use models::test_helper::edit_lti_tool_registration;
use secrecy::ExposeSecret;
use serde_json::{Value, json};
use sqlx::Connection;

use super::*;
use crate::test_helper::lti::*;
use crate::test_helper::*;

mod notice;
mod opening;

const AUTH_PATH: &str = "/api/v0/lti/platform/auth";
const LOGIN_URL: &str = "https://tool.example.com/login";
const REDIRECT_URI: &str = "https://tool.example.com/launch";
const NAME: &str = "Secretfirst Secretlast";

fn lti(claim: &str) -> String {
    format!("https://purl.imsglobal.org/spec/lti/claim/{claim}")
}

/// An exercise with a tool, a page of the same course with the same tool in a block, and a global admin
/// who has also seen the notice. The tool may get everything about its users.
struct Scene {
    exercise: ToolExercise,
    admin: Uuid,
    page: Uuid,
    /// The link of the block.
    block: Uuid,
}

impl Scene {
    async fn insert() -> Self {
        let exercise = ToolExercise::insert_with(NewLtiToolRegistration {
            deep_linking_url: Some("https://tool.example.com/pick".to_string()),
            share_name: true,
            share_email: true,
            custom_parameters: [("who", "$User.id"), ("fixed", "1")]
                .map(|(name, value)| (name.to_string(), value.to_string()))
                .into(),
            ..a_tool()
        })
        .await;
        let mut conn = IsolatedConn::init().await;
        let mut tx = conn.begin().await;
        insert_data!(tx: tx; user: admin);
        models::roles::insert(tx.as_mut(), admin, UserRole::Admin, RoleDomain::Global)
            .await
            .unwrap();
        lti_tool_notices::record(tx.as_mut(), admin, exercise.tool.id, EVERYTHING)
            .await
            .unwrap();
        let block = lti_tool_resource_links::insert(
            tx.as_mut(),
            PKeyPolicy::Generate,
            &NewLtiToolResourceLink {
                lti_tool_registration_id: exercise.tool.id,
                course_id: exercise.course,
                placement: LtiToolPlacement::Block,
                exercise_id: None,
                title: "In a block".to_string(),
                description: None,
                target_link_uri: Some("https://tool.example.com/item".to_string()),
                custom_parameters: [("fixed", "2"), ("history", "$Context.id.history")]
                    .map(|(name, value)| (name.to_string(), value.to_string()))
                    .into(),
                opens_in_new_window: false,
            },
        )
        .await
        .unwrap()
        .id;
        let page = insert_page_with_lti_tool_block(tx.as_mut(), exercise.course, block).await;
        tx.commit().await;
        let conn = &mut connection().await;
        let chapter = models::exercises::get_by_id(conn, exercise.exercise)
            .await
            .unwrap()
            .chapter_id;
        models::pages::edit_for_testing(conn, page, |it| it.chapter_id = chapter)
            .await
            .unwrap();
        let (first_name, last_name) = NAME.split_once(' ').unwrap();
        models::user_details::update_user_name(conn, exercise.learner, first_name, last_name)
            .await
            .unwrap();
        Self {
            exercise,
            admin,
            page,
            block,
        }
    }

    fn launch_block(&self) -> TestRequest {
        launch_link(self.block, self.page)
    }

    fn launch_test(&self) -> TestRequest {
        let tool = self.exercise.tool.id;
        TestRequest::get().uri(&format!("/api/v0/lti/platform/launch/test/{tool}"))
    }

    fn launch_picker(&self) -> TestRequest {
        launch_picker(self.exercise.tool.id, self.exercise.course)
    }

    /// Starts a test launch as the browser's user, and returns what the tool then sends.
    async fn start_test(&self, browser: &Browser) -> Fields {
        auth_parameters(&browser.send(self.launch_test()).await.form().1)
    }

    async fn sub(&self, user: Uuid) -> String {
        lti_tool_user_ids::sub_for(&mut connection().await, self.exercise.tool.id, user)
            .await
            .unwrap()
            .expose_secret()
            .to_string()
    }

    async fn launch_log_ids(&self) -> Vec<Uuid> {
        let filters = LtiLaunchFilters {
            registration_id: Some(self.exercise.tool.id),
            ..Default::default()
        };
        launch_log_ids(&filters).await
    }
}

fn launch_link(link: Uuid, page: Uuid) -> TestRequest {
    TestRequest::get().uri(&format!(
        "/api/v0/lti/platform/launch/link/{link}?page_id={page}"
    ))
}

fn launch_exercise(exercise: Uuid) -> TestRequest {
    TestRequest::get().uri(&format!("/api/v0/lti/platform/launch/exercise/{exercise}"))
}

fn launch_picker(tool: Uuid, course: Uuid) -> TestRequest {
    TestRequest::get().uri(&format!(
        "/api/v0/lti/platform/launch/deep-link/{tool}?course_id={course}&placement=block&accept_multiple=true"
    ))
}

async fn has_launched(link: Uuid, user: Uuid) -> bool {
    lti_tool_resource_link_users::has_launched(&mut connection().await, link, user)
        .await
        .unwrap()
}

async fn launch_log_ids(filters: &LtiLaunchFilters) -> Vec<Uuid> {
    lti_launches::get_page(&mut connection().await, filters, 1000, 0)
        .await
        .unwrap()
        .iter()
        .map(|row| row.id)
        .collect()
}

async fn refusals_logged_for(user: Uuid) -> usize {
    let filters = LtiLaunchFilters {
        user_id: Some(user),
        ..Default::default()
    };
    launch_log_ids(&filters).await.len()
}

/// A request whose parameters cannot be read.
fn unreadable() -> TestRequest {
    TestRequest::get().uri(&format!("{AUTH_PATH}?client_id=one&client_id=two"))
}

#[actix_web::test]
async fn only_global_admins_start_a_test_launch() {
    let app = TestApp::new().await;
    let scene = Scene::insert().await;
    let guest = app.guest().send(scene.launch_test()).await;
    assert_eq!(guest.status, StatusCode::UNAUTHORIZED);
    for role in [None, Some(UserRole::Teacher), Some(UserRole::Assistant)] {
        let mut conn = IsolatedConn::init().await;
        let mut tx = conn.begin().await;
        insert_data!(tx: tx; user: user);
        if let Some(role) = role {
            models::roles::insert(tx.as_mut(), user, role, RoleDomain::Global)
                .await
                .unwrap();
        }
        tx.commit().await;
        let refused = app.browser(user).await.send(scene.launch_test()).await;
        assert_eq!(refused.status, StatusCode::FORBIDDEN, "{role:?}");
    }
    assert!(scene.launch_log_ids().await.is_empty());
    let admin = app.browser(scene.admin).await;
    admin.send(scene.launch_test()).await.form();
}

#[actix_web::test]
async fn a_test_launch_ends_in_a_signed_token_that_our_key_set_verifies() {
    let app = TestApp::new().await;
    let scene = Scene::insert().await;
    let tool = &scene.exercise.tool;
    let deployment_id = tool.id.to_string();
    let admin = app.browser(scene.admin).await;
    let sub = scene.sub(scene.admin).await;

    let (action, login) = admin.send(scene.launch_test()).await.form();
    assert_eq!(action, LOGIN_URL);
    for (name, value) in [
        ("iss", SITE),
        ("login_hint", &sub),
        ("target_link_uri", REDIRECT_URI),
        ("client_id", &tool.client_id),
        ("lti_deployment_id", &deployment_id),
    ] {
        assert_eq!(login[name], value, "{name}");
    }
    assert_eq!(login.len(), 6);
    assert!(
        login
            .values()
            .all(|value| *value != scene.admin.to_string())
    );

    // The tool's redirect is cross-site, so it arrives without the cookie.
    let parameters = auth_parameters(&login);
    let query = url::form_urlencoded::Serializer::new(String::new())
        .extend_pairs(&parameters)
        .append_pair("action", "https://evil.example")
        .finish();
    let first = TestRequest::get().uri(&format!("{AUTH_PATH}?{query}"));
    let first = app.guest().send(first).await;
    // A new empty session here would sign the user out.
    assert!(first.cookies.is_empty());
    let (action, reposted) = first.form();
    assert_eq!(action, format!("{SITE}{AUTH_PATH}"));
    let mut expected = parameters.clone();
    expected.insert(REPOSTED_FIELD.to_string(), "1".to_string());
    assert_eq!(reposted, expected);

    let (action, answer) = admin.send(auth_request(&reposted)).await.form();
    assert_eq!(action, REDIRECT_URI);
    assert_eq!(answer["state"], "the state & more");
    assert_eq!(answer.len(), 2);

    let payload = app
        .signer
        .verify(&answer["id_token"].as_str().into())
        .unwrap();
    let expected = Expected {
        issuer: SITE,
        client_id: &tool.client_id,
        nonce: &"the-nonce".into(),
        deployment_ids: std::slice::from_ref(&deployment_id),
    };
    let launch = validate_payload(&payload, &expected).unwrap();
    assert_eq!(launch.roles, vec![LtiClaimedRole::Instructor]);

    let mut claims = payload.into_value();
    let claims = claims.as_object_mut().unwrap();
    let issued_at = claims.remove("iat").unwrap().as_i64().unwrap();
    let expires_at = claims.remove("exp").unwrap().as_i64().unwrap();
    assert!((Utc::now().timestamp() - issued_at).abs() < 60);
    assert_eq!(expires_at - issued_at, 305);
    // Name and email are absent although the tool's settings allow them: a test shows no notice.
    let expected: HashMap<String, Value> = [
        ("iss".to_string(), json!(SITE)),
        ("aud".to_string(), json!(tool.client_id)),
        ("sub".to_string(), json!(sub)),
        ("nonce".to_string(), json!("the-nonce")),
        (lti("message_type"), json!("LtiResourceLinkRequest")),
        (lti("version"), json!("1.3.0")),
        (lti("deployment_id"), json!(deployment_id)),
        (lti("target_link_uri"), json!(REDIRECT_URI)),
        (
            lti("roles"),
            json!(["http://purl.imsglobal.org/vocab/lis/v2/membership#Instructor"]),
        ),
        (
            lti("resource_link"),
            json!({ "id": "test-launch", "title": "Test launch" }),
        ),
        (lti("custom"), json!({ "who": sub, "fixed": "1" })),
        (
            lti("launch_presentation"),
            json!({
                "document_target": "window",
                "return_url": format!("{SITE}/manage/lti/tools"),
            }),
        ),
        (
            lti("tool_platform"),
            json!({
                "guid": "project-331.local",
                "name": "MOOC.fi",
                "product_family_code": "moocfi",
                "version": env!("CARGO_PKG_VERSION"),
            }),
        ),
    ]
    .into();
    assert_eq!(json!(claims), json!(expected));

    let ids = scene.launch_log_ids().await;
    assert_eq!(ids.len(), 1);
    let row = lti_launches::get_by_id(&mut connection().await, ids[0])
        .await
        .unwrap();
    assert_eq!(row.outcome, LtiLaunchOutcome::Succeeded);
    assert_eq!(row.user_id, Some(scene.admin));
    assert_eq!(row.message_type.as_deref(), Some("LtiResourceLinkRequest"));
    let logged = row.claims.unwrap();
    assert_eq!(logged["sub"], json!(sub));
    // Values may be secrets, so only the names are kept.
    assert_eq!(
        logged[lti("custom")],
        json!({ "who": "[redacted]", "fixed": "[redacted]" })
    );
    for link in [scene.block, scene.exercise.link.id] {
        assert!(!has_launched(link, scene.admin).await);
    }
}

#[actix_web::test]
async fn a_bad_request_is_refused_and_leaves_the_launch_usable() {
    let app = TestApp::new().await;
    let scene = Scene::insert().await;
    let admin = app.browser(scene.admin).await;
    let good = scene.start_test(&admin).await;
    for (name, value, code) in [
        (
            "client_id",
            Some("nobody"),
            LtiErrorCode::UnknownRegistration,
        ),
        ("client_id", None, LtiErrorCode::UnknownRegistration),
        ("client_id", Some("a\0b"), LtiErrorCode::UnknownRegistration),
        (
            "redirect_uri",
            Some("https://evil.example/launch"),
            LtiErrorCode::RedirectUriMismatch,
        ),
        // Only the query differs: the comparison is exact.
        (
            "redirect_uri",
            Some("https://tool.example.com/launch?tenant=1"),
            LtiErrorCode::RedirectUriMismatch,
        ),
        ("redirect_uri", None, LtiErrorCode::RedirectUriMismatch),
        ("response_type", Some("code"), LtiErrorCode::InvalidClaims),
        ("response_mode", Some("query"), LtiErrorCode::InvalidClaims),
        ("scope", Some("openid email"), LtiErrorCode::InvalidClaims),
        ("scope", None, LtiErrorCode::InvalidClaims),
        ("prompt", Some("login"), LtiErrorCode::InvalidClaims),
        ("nonce", None, LtiErrorCode::NonceMismatch),
        ("nonce", Some(""), LtiErrorCode::NonceMismatch),
        (
            "lti_message_hint",
            Some("made-up"),
            LtiErrorCode::UnknownLaunch,
        ),
        ("lti_message_hint", None, LtiErrorCode::UnknownLaunch),
    ] {
        let mut parameters = good.clone();
        match value {
            Some(value) => parameters.insert(name.to_string(), value.to_string()),
            None => parameters.remove(name),
        };
        let answer = admin.send(auth_request(&parameters)).await;
        assert!(!answer.body.contains("evil.example"));
        let row = answer.refusal(code).await;
        assert_eq!(row.user_id, Some(scene.admin), "{name}");
        let known_tool = (name != "client_id").then_some(scene.exercise.tool.id);
        assert_eq!(row.lti_tool_registration_id, known_tool, "{name}");
    }

    // Some tools leave `prompt` out.
    let mut without_prompt = good;
    without_prompt.remove("prompt");
    let (action, _) = admin.send(auth_request(&without_prompt)).await.form();
    assert_eq!(action, REDIRECT_URI);
}

#[actix_web::test]
async fn a_launch_works_once_also_for_two_requests_at_once() {
    let app = TestApp::new().await;
    let scene = Scene::insert().await;
    let admin = app.browser(scene.admin).await;
    let parameters = scene.start_test(&admin).await;
    let request = || admin.send(auth_request(&parameters));
    let (first, second) = tokio::join!(request(), request());
    let (opened, refused) = if first.status.is_success() {
        (first, second)
    } else {
        (second, first)
    };
    assert!(opened.form().1.contains_key("id_token"));
    for refused in [refused, request().await] {
        refused.refusal(LtiErrorCode::UnknownLaunch).await;
    }
}

#[actix_web::test]
async fn a_wrong_login_hint_uses_the_launch_up() {
    let app = TestApp::new().await;
    let scene = Scene::insert().await;
    let admin = app.browser(scene.admin).await;
    let others = scene.sub(scene.exercise.learner).await;
    for hint in [Some(others), Some("a\0b".to_string()), None] {
        let good = scene.start_test(&admin).await;
        let mut parameters = good.clone();
        match hint {
            Some(hint) => parameters.insert("login_hint".to_string(), hint),
            None => parameters.remove("login_hint"),
        };
        let refused = admin.send(auth_request(&parameters)).await;
        let row = refused.refusal(LtiErrorCode::LoginHintMismatch).await;
        assert_eq!(row.user_id, Some(scene.admin));
        let used = admin.send(auth_request(&good)).await;
        used.refusal(LtiErrorCode::UnknownLaunch).await;
    }
}

#[actix_web::test]
async fn another_users_launch_is_refused_and_stays_usable() {
    let app = TestApp::new().await;
    let scene = Scene::insert().await;
    let other = scene.exercise.learner;
    let admin = app.browser(scene.admin).await;
    let good = scene.start_test(&admin).await;
    // Also when the login hint is the session user's own.
    let mut own_hint = good.clone();
    own_hint.insert("login_hint".to_string(), scene.sub(other).await);
    let other_browser = app.browser(other).await;
    for parameters in [&good, &own_hint] {
        let refused = other_browser.send(auth_request(parameters)).await;
        let row = refused.refusal(LtiErrorCode::LoginHintMismatch).await;
        assert_eq!(row.user_id, Some(other));
    }

    // The one who started it signs in again and reloads the page.
    let again = app.browser(scene.admin).await;
    again.send(auth_request(&good)).await.form();
}

#[actix_web::test]
async fn another_tools_launch_is_refused() {
    let app = TestApp::new().await;
    let (scene, other) = (Scene::insert().await, Scene::insert().await);
    let admin = app.browser(scene.admin).await;
    let sub = other.sub(scene.admin).await;
    let launches = [
        scene.start_test(&admin).await,
        scene.start_test(&admin).await,
    ];
    for mut parameters in launches {
        parameters.insert(
            "client_id".to_string(),
            other.exercise.tool.client_id.clone(),
        );
        parameters.insert("login_hint".to_string(), sub.clone());
        let refused = admin.send(auth_request(&parameters)).await;
        let row = refused.refusal(LtiErrorCode::UnknownLaunch).await;
        assert_eq!(row.lti_tool_registration_id, Some(other.exercise.tool.id));
        // The log names the sender also when the launch's own tool is no longer active.
        commit_change(LtiToolChange::DeactivateTool(scene.exercise.tool.id)).await;
    }
}

#[actix_web::test]
async fn plain_http_tools_open_only_from_a_plain_http_site() {
    const HTTP_REDIRECT: &str = "http://tool.example.com/launch";
    let https_conf = ApplicationConfiguration {
        base_url: "https://project-331.local".to_string(),
        ..init_app_conf().unwrap()
    };
    let http_site = TestApp::new().await;
    let https_site = TestApp::with(https_conf, connected_test_cache().await).await;
    let scene = Scene::insert().await;
    let on_http = http_site.browser(scene.admin).await;
    let on_https = https_site.browser(scene.admin).await;
    let set_login_url = async |login_url: &str| {
        let conn = &mut connection().await;
        edit_lti_tool_registration(conn, scene.exercise.tool.id, |it| {
            it.login_url = login_url.to_string();
            it.redirect_uris = vec![HTTP_REDIRECT.to_string()];
        })
        .await;
    };
    let auth = |mut parameters: Fields| {
        parameters.insert("redirect_uri".to_string(), HTTP_REDIRECT.to_string());
        auth_request(&parameters)
    };

    set_login_url("http://tool.example.com/login").await;
    let parameters = scene.start_test(&on_http).await;
    let (action, _) = on_http.send(auth(parameters)).await.form();
    assert_eq!(action, HTTP_REDIRECT);
    let refused = on_https.send(scene.launch_test()).await;
    let row = refused.refusal(LtiErrorCode::RegistrationInactive).await;
    assert_eq!(row.lti_tool_registration_id, Some(scene.exercise.tool.id));

    set_login_url(LOGIN_URL).await;
    let parameters = scene.start_test(&on_https).await;
    let refused = on_https.send(auth(parameters)).await;
    refused.refusal(LtiErrorCode::RegistrationInactive).await;
}

#[actix_web::test]
async fn without_a_session_the_request_is_posted_again_only_once() {
    let app = TestApp::new().await;
    let scene = Scene::insert().await;
    let admin = app.browser(scene.admin).await;
    let parameters = scene.start_test(&admin).await;
    let guest = app.guest();
    let (_, reposted) = guest.send(auth_request(&parameters)).await.form();
    let refused = guest.send(auth_request(&reposted)).await;
    let row = refused.refusal(LtiErrorCode::NotSignedIn).await;
    assert_eq!(row.user_id, None);
    assert_eq!(row.lti_tool_registration_id, Some(scene.exercise.tool.id));
    // The launch itself was not used up.
    admin.send(auth_request(&reposted)).await.form();
}

#[actix_web::test]
async fn signed_out_refusals_stop_being_logged_over_the_limit() {
    let app = TestApp::new().await;
    let scene = Scene::insert().await;
    let admin = app.browser(scene.admin).await;
    let parameters = scene.start_test(&admin).await;
    let mut reposted = parameters.clone();
    reposted.insert(REPOSTED_FIELD.to_string(), "1".to_string());
    let guest = app.guest();

    let refused = guest.send(unreadable()).await;
    refused.refusal(LtiErrorCode::InvalidClaims).await;
    let logged = usize::try_from(SIGNED_OUT_REFUSALS_PER_HOUR - 1).unwrap();
    for _ in 0..logged {
        let answer = guest.send(auth_request(&reposted)).await;
        assert_eq!(answer.status, StatusCode::BAD_REQUEST);
    }
    assert_eq!(scene.launch_log_ids().await.len(), logged);
    for request in [auth_request(&reposted), unreadable()] {
        let answer = guest.send(request).await;
        assert_eq!(answer.status, StatusCode::TOO_MANY_REQUESTS);
        assert!(answer.body.contains("not_signed_in"));
        assert!(!answer.body.contains("Reference"));
    }
    assert_eq!(scene.launch_log_ids().await.len(), logged);

    // Neither the first arrival without a session nor a signed-in one from the address is limited.
    guest.send(auth_request(&parameters)).await.form();
    let sign_in = TestRequest::post().uri(&format!("/test-login/{}", scene.admin));
    assert_eq!(guest.send(sign_in).await.status, StatusCode::OK);
    let (action, _) = guest.send(auth_request(&reposted)).await.form();
    assert_eq!(action, REDIRECT_URI);
}

/// Sends requests that are refused until the user's quota is used up. Returns how many were.
async fn use_up_quota(browser: &Browser, request: impl Fn(i64) -> TestRequest) -> i64 {
    let mut refused = 0;
    let over_limit = loop {
        let answer = browser.send(request(refused)).await;
        if answer.status == StatusCode::TOO_MANY_REQUESTS {
            break answer;
        }
        assert_eq!(answer.status, StatusCode::BAD_REQUEST);
        refused += 1;
    };
    assert!(over_limit.headers.contains_key(header::RETRY_AFTER));
    assert!(over_limit.body.starts_with("<!DOCTYPE html>"));
    assert!(over_limit.body.contains("<code>too_many_requests</code>"));
    assert!(!over_limit.body.contains("Reference"));
    refused
}

/// The quotas refill while the test runs, so the counts are not exact.
#[actix_web::test]
async fn one_user_can_only_cause_so_many_refusals_a_minute() {
    let app = TestApp::new().await;
    let scene = Scene::insert().await;
    let learner = app.browser(scene.exercise.learner).await;
    let unknown = || auth_request(&Fields::from([("client_id".to_string(), "x".to_string())]));
    let (id, other_id) = (Uuid::new_v4(), Uuid::new_v4());

    let launches = use_up_quota(&learner, |sent| match sent % 3 {
        0 => launch_link(id, other_id),
        1 => launch_exercise(id),
        _ => launch_picker(id, other_id),
    })
    .await;
    assert!((30..60).contains(&launches), "{launches}");
    let answers = use_up_quota(&learner, |sent| match sent % 2 {
        0 => unknown(),
        _ => unreadable(),
    })
    .await;
    assert!((60..120).contains(&answers), "{answers}");
    let logged = refusals_logged_for(scene.exercise.learner).await;
    assert_eq!(logged, usize::try_from(launches + answers).unwrap());

    let admin = app.browser(scene.admin).await;
    let refused = admin.send(launch_link(id, other_id)).await;
    refused.refusal(LtiErrorCode::TargetNotFound).await;
    let refused = admin.send(unknown()).await;
    refused.refusal(LtiErrorCode::UnknownRegistration).await;
}

#[actix_web::test]
async fn a_test_launch_needs_an_active_tool_but_no_deployment() {
    let app = TestApp::new().await;
    let scene = Scene::insert().await;
    let admin = app.browser(scene.admin).await;
    let unknown = format!("/api/v0/lti/platform/launch/test/{}", Uuid::new_v4());
    let refused = admin.send(TestRequest::get().uri(&unknown)).await;
    refused.refusal(LtiErrorCode::UnknownRegistration).await;

    // An admin tries out a tool before courses get it.
    commit_change(LtiToolChange::WithdrawTool(scene.exercise.tool.id)).await;
    let parameters = scene.start_test(&admin).await;
    commit_change(LtiToolChange::DeactivateTool(scene.exercise.tool.id)).await;
    for request in [auth_request(&parameters), scene.launch_test()] {
        let refused = admin.send(request).await;
        let row = refused.refusal(LtiErrorCode::RegistrationInactive).await;
        assert_eq!(row.lti_tool_registration_id, Some(scene.exercise.tool.id));
    }
}

#[actix_web::test]
async fn an_unreachable_redis_is_an_internal_error() {
    let no_redis = Cache::new("redis://127.0.0.1:1").unwrap();
    let app = TestApp::with_cache(no_redis).await;
    let scene = Scene::insert().await;
    let answer = app
        .browser(scene.admin)
        .await
        .send(scene.launch_test())
        .await;
    assert_eq!(answer.status, StatusCode::INTERNAL_SERVER_ERROR);
    assert!(answer.body.contains("internal_error"));
    assert!(answer.body.contains("Reference"));
}

#[actix_web::test]
async fn no_token_leaves_when_the_launch_cannot_be_recorded() {
    let app = TestApp::with_lock_timeout().await;
    let scene = Scene::insert().await;
    let learner = app.browser(scene.exercise.learner).await;
    let (_, login) = learner.send(scene.launch_block()).await.form();
    let mut conn = connection().await;
    let mut unfinished = conn.begin().await.unwrap();
    lti_tool_resource_link_users::record(&mut unfinished, scene.block, scene.exercise.learner)
        .await
        .unwrap();
    let answer = learner.authorize(&login).await;
    unfinished.rollback().await.unwrap();
    assert_eq!(answer.status, StatusCode::INTERNAL_SERVER_ERROR);
    assert!(!answer.body.contains("id_token"));
    assert!(!has_launched(scene.block, scene.exercise.learner).await);
}

#[actix_web::test]
async fn without_their_switch_external_tools_have_no_routes() {
    let mut app_conf = init_app_conf().unwrap();
    app_conf.lti_configuration.tools_enabled = false;
    let app = TestApp::with(app_conf, connected_test_cache().await).await;
    let scene = Scene::insert().await;
    let ToolExercise { course, .. } = scene.exercise;
    let tool = scene.exercise.tool.id;
    let get = |path: &str| TestRequest::get().uri(&format!("/api/v0/lti/platform/{path}"));
    let post = |path: &str| TestRequest::post().uri(&format!("/api/v0/lti/platform/{path}"));
    let admin = app.browser(scene.admin).await;
    for request in [
        scene.launch_block(),
        scene.exercise.launch(),
        scene.launch_picker(),
        scene.launch_test(),
        post("launch/continue"),
        get(&format!("tools/{tool}/notice?course_id={course}")),
        get("auth"),
        post("deep-link/return"),
        post("token"),
        get(&format!("ags/courses/{course}/lineitems")),
    ] {
        assert_eq!(admin.send(request).await.status, StatusCode::NOT_FOUND);
    }
}
