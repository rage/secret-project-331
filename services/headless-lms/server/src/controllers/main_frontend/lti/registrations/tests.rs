use actix_web::http::{Method, StatusCode};
use actix_web::test::TestRequest;
use headless_lms_lti::platform::token::GRANTABLE_SCOPES;
use headless_lms_lti::protocol::ags::SCOPE_LINE_ITEM;
use models::lti::lti_launches::{self, LtiLaunchFilters};
use models::roles::{RoleDomain, UserRole};
use models::test_helper::edit_lti_platform_registration;
use serde_json::{Value, json};

use super::*;
use crate::test_helper::lti::{Browser, TestApp};
use crate::test_helper::*;

async fn send(
    browser: &Browser,
    method: Method,
    path: &str,
    body: impl Into<Option<Value>>,
) -> (StatusCode, Value) {
    let uri = format!("/api/v0/main-frontend/lti/registrations{path}");
    let mut request = TestRequest::with_uri(&uri).method(method);
    if let Some(body) = body.into() {
        request = request.set_json(body);
    }
    let answer = browser.send(request).await;
    let body = serde_json::from_str(&answer.body).unwrap_or(Value::Null);
    (answer.status, body)
}

async fn new_user(conn: &mut PgConnection, role: Option<(UserRole, RoleDomain)>) -> Uuid {
    let user = models::users::insert(
        conn,
        PKeyPolicy::Generate,
        &format!("{}@example.com", Uuid::new_v4()),
        None,
        None,
    )
    .await
    .expect("user");
    if let Some((role, domain)) = role {
        models::roles::insert(conn, user, role, domain)
            .await
            .expect("role");
    }
    user
}

fn platform_body(client_id: &str) -> Value {
    json!({
        "name": "Moodle",
        "issuer": "https://moodle.example.com",
        "client_id": client_id,
        "auth_login_url": "https://moodle.example.com/auth",
        "auth_token_url": "https://moodle.example.com/token",
        "jwks_url": "https://moodle.example.com/jwks",
        "extra_origins": [],
    })
}

fn tool_body() -> Value {
    json!({
        "name": "Tool",
        "login_url": "https://tool.example.com/login",
        "target_link_uri": "https://tool.example.com/launch",
        "redirect_uris": ["https://tool.example.com/launch"],
        "jwks_url": "https://tool.example.com/jwks",
        "allowed_scopes": [],
        "share_name": false,
        "share_email": false,
        "allow_media_capture": false,
        "custom_parameters": { "tenant": "1" },
        "operator_name": " Tool Ltd ",
        "privacy_policy_url": "https://tool.example.com/privacy",
    })
}

fn edit(registration: Value, shown: &Value) -> Value {
    json!({ "registration": registration, "updated_at": shown["updated_at"] })
}

fn activation(shown: &Value) -> Value {
    json!({ "state": "active", "updated_at": shown["updated_at"] })
}

fn deactivation() -> Value {
    json!({ "state": "inactive" })
}

/// With a state, which no body may set.
fn draft_body() -> Value {
    json!({ "name": "Moodle", "state": "active" })
}

/// Every endpoint, with ids that need not exist: the role check comes first.
fn every_endpoint() -> Vec<(Method, String, Option<Value>)> {
    let id = Uuid::new_v4();
    let row = Uuid::new_v4();
    let shown = json!({ "updated_at": Utc::now() });
    let platform = platform_body("x");
    let tool = tool_body();
    let mut endpoints = vec![
        (Method::GET, "/settings".to_string(), None),
        (Method::GET, "/platforms".to_string(), None),
        (
            Method::POST,
            "/platforms".to_string(),
            Some(platform.clone()),
        ),
        (Method::GET, "/platforms/setup-values".to_string(), None),
        (
            Method::POST,
            "/platforms/drafts".to_string(),
            Some(draft_body()),
        ),
        (
            Method::PUT,
            format!("/platforms/{id}/draft"),
            Some(json!({ "draft": draft_body(), "updated_at": Utc::now() })),
        ),
        (
            Method::POST,
            format!("/platforms/{id}/registration-link"),
            None,
        ),
        (Method::GET, "/tools/grantable-scopes".to_string(), None),
        (Method::GET, "/tools".to_string(), None),
        (Method::POST, "/tools".to_string(), Some(tool.clone())),
        (Method::GET, format!("/tools/{id}/setup-values"), None),
        (Method::POST, format!("/tools/{id}/check"), None),
    ];
    let (platform_id, tool_id) = (format!("/platforms/{id}"), format!("/tools/{id}"));
    for (base, body, deployment) in [
        (platform_id, platform, json!({ "deployment_id": "1" })),
        (tool_id, tool, json!({})),
    ] {
        endpoints.extend([
            (Method::GET, base.clone(), None),
            (Method::PUT, base.clone(), Some(edit(body, &shown))),
            (Method::DELETE, base.clone(), None),
            (
                Method::PUT,
                format!("{base}/state"),
                Some(activation(&shown)),
            ),
            (Method::PUT, format!("{base}/state"), Some(deactivation())),
            (
                Method::POST,
                format!("{base}/deployments"),
                Some(deployment),
            ),
            (Method::DELETE, format!("{base}/deployments/{row}"), None),
        ]);
    }
    endpoints
}

#[actix_web::test]
async fn only_global_admins_get_in() {
    let mut conn = IsolatedConn::init().await;
    let mut tx = conn.begin().await;
    insert_data!(tx: tx; user: plain, org: organization, course: course);
    let teacher = new_user(
        tx.as_mut(),
        Some((UserRole::Teacher, RoleDomain::Course(course))),
    )
    .await;
    let organization_admin = new_user(
        tx.as_mut(),
        Some((UserRole::Admin, RoleDomain::Organization(organization))),
    )
    .await;
    tx.commit().await;

    let app = TestApp::new().await;
    for (method, path, body) in every_endpoint() {
        let (status, _) = send(&app.guest(), method.clone(), &path, body).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{method} {path}");
    }
    for user in [plain, teacher, organization_admin] {
        let browser = app.browser(user).await;
        for (method, path, body) in every_endpoint() {
            let (status, _) = send(&browser, method.clone(), &path, body).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{method} {path}");
        }
    }
}

/// The browser of a new global admin, and their id.
async fn an_admin(app: &TestApp) -> (Browser, Uuid) {
    let mut conn = IsolatedConn::init().await;
    let mut tx = conn.begin().await;
    let admin = new_user(tx.as_mut(), Some((UserRole::Admin, RoleDomain::Global))).await;
    tx.commit().await;
    (app.browser(admin).await, admin)
}

/// Adds a platform and returns its path and what was answered.
async fn add_platform(admin: &Browser) -> (String, Value) {
    let body = platform_body(&Uuid::new_v4().to_string());
    let (status, platform) = send(admin, Method::POST, "/platforms", body).await;
    assert_eq!(status, StatusCode::OK, "{platform}");
    let path = format!("/platforms/{}", platform["id"].as_str().expect("id"));
    (path, platform)
}

#[actix_web::test]
async fn activating_needs_the_version_shown_but_deactivating_does_not() {
    let app = TestApp::new().await;
    let (admin, _) = an_admin(&app).await;
    let (path, platform) = add_platform(&admin).await;
    assert_eq!(platform["state"], "active");
    let state = format!("{path}/state");

    let (status, off) = send(&admin, Method::PUT, &state, deactivation()).await;
    assert_eq!(
        (status, &off["state"]),
        (StatusCode::OK, &json!("inactive"))
    );

    // A page opened before the deactivation can neither save nor activate.
    let stale = edit(platform_body("stale"), &platform);
    let (status, _) = send(&admin, Method::PUT, &path, stale).await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, _) = send(&admin, Method::PUT, &state, activation(&platform)).await;
    assert_eq!(status, StatusCode::CONFLICT);
    let without_version = json!({ "state": "active" });
    let (status, _) = send(&admin, Method::PUT, &state, without_version).await;
    assert!(status.is_client_error());
    let (_, unchanged) = send(&admin, Method::GET, &path, None).await;
    assert_eq!(unchanged["registration"], off);

    let (_, on) = send(&admin, Method::PUT, &state, activation(&off)).await;
    assert_eq!(on["state"], "active");
}

#[actix_web::test]
async fn an_edit_changes_every_field_but_the_state() {
    let app = TestApp::new().await;
    let (admin, _) = an_admin(&app).await;
    let (path, _) = add_platform(&admin).await;
    let state = format!("{path}/state");
    let (_, off) = send(&admin, Method::PUT, &state, deactivation()).await;

    let mut body = platform_body(off["client_id"].as_str().expect("client id"));
    body["name"] = json!(" Renamed ");
    body["token_audience"] = json!(" ");
    body["state"] = json!("active");
    let (status, updated) = send(&admin, Method::PUT, &path, edit(body, &off)).await;
    assert_eq!(status, StatusCode::OK, "{updated}");
    assert_eq!(updated["name"], "Renamed");
    assert_eq!(updated["token_audience"], Value::Null);
    assert_eq!(updated["state"], "inactive");
}

#[actix_web::test]
async fn an_admin_adds_and_removes_what_belongs_to_a_platform() {
    let app = TestApp::new().await;
    let (admin, admin_id) = an_admin(&app).await;
    let (path, platform) = add_platform(&admin).await;
    let client_id = platform["client_id"].as_str().expect("client id");
    let (status, _) = send(&admin, Method::POST, "/platforms", platform_body(client_id)).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "same client id");

    let deployments = format!("{path}/deployments");
    let body = json!({ "deployment_id": "7", "name": "Main" });
    let (status, deployment) = send(&admin, Method::POST, &deployments, body.clone()).await;
    assert_eq!(status, StatusCode::OK, "{deployment}");
    let (status, _) = send(&admin, Method::POST, &deployments, body).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "same deployment");
    let (_, shown) = send(&admin, Method::GET, &path, None).await;
    assert_eq!(shown["registration"], platform);
    assert_eq!(shown["deployments"], json!([deployment]));

    let row_id = deployment["id"].as_str().expect("id");
    let foreign = format!("/platforms/{}/deployments/{row_id}", Uuid::new_v4());
    let (status, _) = send(&admin, Method::DELETE, &foreign, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let row = format!("{deployments}/{row_id}");
    let (status, _) = send(&admin, Method::DELETE, &row, None).await;
    assert_eq!(status, StatusCode::OK);
    let (_, shown) = send(&admin, Method::GET, &path, None).await;
    assert_eq!(shown["deployments"], json!([]));

    let (status, _) = send(&admin, Method::DELETE, &path, None).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = send(&admin, Method::GET, &path, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let filters = LtiLaunchFilters {
        registration_id: platform["id"].as_str().and_then(|id| id.parse().ok()),
        ..LtiLaunchFilters::default()
    };
    let mut conn = app.pool.acquire().await.expect("connection");
    let log = lti_launches::get_page(&mut conn, &filters, 100, 0)
        .await
        .expect("launch log");
    let changes: Vec<_> = log
        .iter()
        .map(|row| (row.error_detail.as_deref().expect("detail"), row.user_id))
        .collect();
    for change in [
        "platform registration created",
        "deployment 7 added",
        "deployment 7 removed",
        "platform registration deleted",
    ] {
        assert!(changes.contains(&(change, Some(admin_id))), "{change}");
    }
}

#[actix_web::test]
async fn the_setup_values_of_platforms_are_our_addresses() {
    let app = TestApp::new().await;
    let (admin, _) = an_admin(&app).await;
    let (_, values) = send(&admin, Method::GET, "/platforms/setup-values", None).await;
    for (field, path) in [
        ("login_url", "/api/v0/lti/tool/login"),
        ("launch_url", "/api/v0/lti/tool/launch"),
        ("deep_linking_url", "/api/v0/lti/tool/deep-link"),
        ("jwks_url", "/api/v0/lti/tool/jwks.json"),
    ] {
        let url = values[field].as_str().expect(field);
        assert!(url.ends_with(path), "{url}");
    }
}

#[actix_web::test]
async fn a_global_admin_manages_a_tool() {
    let mut conn = IsolatedConn::init().await;
    let mut tx = conn.begin().await;
    insert_data!(tx: tx; user: _plain, org: organization, course: course);
    tx.commit().await;
    let app = TestApp::new().await;
    let (admin, _) = an_admin(&app).await;
    let (_, scopes) = send(&admin, Method::GET, "/tools/grantable-scopes", None).await;
    assert_eq!(scopes, json!(GRANTABLE_SCOPES));

    let body = tool_body();
    let (status, tool) = send(&admin, Method::POST, "/tools", body).await;
    assert_eq!(status, StatusCode::OK, "{tool}");
    assert_eq!(tool["custom_parameters"], json!({ "tenant": "1" }));
    assert_eq!(tool["operator_name"], "Tool Ltd");
    assert_eq!(
        tool["privacy_policy_url"],
        "https://tool.example.com/privacy"
    );
    let base = format!("/tools/{}", tool["id"].as_str().expect("id"));
    let deployments = format!("{base}/deployments");
    for body in [
        json!({}),
        json!({ "organization_id": organization }),
        json!({ "course_id": course }),
    ] {
        let (status, _) = send(&admin, Method::POST, &deployments, body.clone()).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        let (status, _) = send(&admin, Method::POST, &deployments, body).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    }
    let both = json!({ "organization_id": organization, "course_id": course });
    let (status, _) = send(&admin, Method::POST, &deployments, both).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (_, details) = send(&admin, Method::GET, &base, None).await;
    assert_eq!(details["registration"], tool);
    assert_eq!(details["deployments"].as_array().expect("list").len(), 3);
    let values_path = format!("{base}/setup-values");
    let (_, values) = send(&admin, Method::GET, &values_path, None).await;
    assert_eq!(values["client_id"], tool["client_id"]);
    let test_launch_url = values["test_launch_url"].as_str().expect("url");
    let test_path = format!(
        "/api/v0/lti/platform/launch/test/{}",
        tool["id"].as_str().expect("id")
    );
    assert!(test_launch_url.ends_with(&test_path));
    let token_audience = values["token_audience"].as_str().expect("audience");
    assert!(token_audience.ends_with("/api/v0/lti/platform/token"));
    assert_eq!(values["token_audience"], values["token_url"]);
    assert_eq!(values["deployment_id"], tool["id"]);

    let state = format!("{base}/state");
    let (_, off) = send(&admin, Method::PUT, &state, deactivation()).await;
    assert_eq!(off["state"], "inactive");
    let mut renamed = tool_body();
    renamed["name"] = json!("Renamed tool");
    renamed["custom_parameters"] = json!({});
    renamed["privacy_policy_url"] = Value::Null;
    renamed["operator_name"] = json!(" ");
    let stale_edit = edit(renamed.clone(), &tool);
    let (status, _) = send(&admin, Method::PUT, &base, stale_edit).await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, _) = send(&admin, Method::PUT, &state, activation(&tool)).await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (_, unchanged) = send(&admin, Method::GET, &base, None).await;
    assert_eq!(unchanged["registration"], off);
    renamed["state"] = json!("active");
    let renamed = edit(renamed, &off);
    let (_, updated) = send(&admin, Method::PUT, &base, renamed).await;
    assert_eq!(updated["state"], "inactive", "editing keeps the state");
    assert_eq!(updated["client_id"], tool["client_id"]);
    assert_eq!(updated["custom_parameters"], json!({}));
    assert!(updated["privacy_policy_url"].is_null());
    assert!(updated["operator_name"].is_null());
    let (_, on) = send(&admin, Method::PUT, &state, activation(&updated)).await;
    assert_eq!(on["state"], "active");
    let (status, _) = send(&admin, Method::DELETE, &base, None).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = send(&admin, Method::GET, &base, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[actix_web::test]
async fn an_admin_cannot_give_a_tool_more_scopes() {
    let app = TestApp::new().await;
    let (admin, _) = an_admin(&app).await;
    let with_scopes = |scopes: &[&str]| {
        let mut body = tool_body();
        body["allowed_scopes"] = json!(scopes);
        body
    };
    let (_, tool) = send(&admin, Method::POST, "/tools", with_scopes(&[])).await;
    let path = format!("/tools/{}", tool["id"].as_str().expect("id"));
    for scope in ["https://example.com/other", SCOPE_LINE_ITEM] {
        let body = with_scopes(&[scope]);
        let update = edit(body.clone(), &tool);
        let (status, _) = send(&admin, Method::POST, "/tools", body).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{scope}");
        let (status, _) = send(&admin, Method::PUT, &path, update).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{scope}");
    }
    let (_, unchanged) = send(&admin, Method::GET, &path, None).await;
    assert_eq!(unchanged["registration"], tool);
}

#[actix_web::test]
async fn invalid_registrations_are_refused() {
    let app = TestApp::new().await;
    let (admin, _) = an_admin(&app).await;

    for (field, value) in [
        ("jwks_url", Value::Null),
        ("public_key_pem", json!("not a key")),
        ("redirect_uris", json!([])),
        ("redirect_uris", json!(["  "])),
        ("target_link_uri", json!("nonsense")),
        ("privacy_policy_url", json!("javascript:alert(1)")),
        ("custom_parameters", json!({ "a": "1\nb=2" })),
        ("operator_name", json!("Tool\u{202e}Ltd")),
        ("name", json!(" ")),
    ] {
        let mut body = tool_body();
        body[field] = value;
        let (status, _) = send(&admin, Method::POST, "/tools", body.clone()).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    }
    let mut bad_pem = tool_body();
    bad_pem["jwks_url"] = Value::Null;
    bad_pem["public_key_pem"] = json!("-----BEGIN PUBLIC KEY-----\nabc");
    let (status, _) = send(&admin, Method::POST, "/tools", bad_pem).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    let mut body = platform_body(&Uuid::new_v4().to_string());
    body["issuer"] = json!("moodle.example.com");
    let (status, _) = send(&admin, Method::POST, "/platforms", body).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[actix_web::test]
async fn a_draft_gets_links_until_a_platform_fills_it_in() {
    let app = TestApp::new().await;
    let (admin, _) = an_admin(&app).await;

    let body = Some(draft_body());
    let (status, draft) = send(&admin, Method::POST, "/platforms/drafts", body).await;
    assert_eq!(status, StatusCode::OK, "{draft}");
    assert_eq!(draft["state"], "pending");
    assert_eq!(draft["issuer"], Value::Null);
    let id: Uuid = draft["id"].as_str().expect("id").parse().expect("uuid");
    let base = format!("/platforms/{id}");

    let link_path = format!("{base}/registration-link");
    let (status, _) = send(
        &admin,
        Method::PUT,
        &format!("{base}/state"),
        activation(&draft),
    )
    .await;
    assert!(status.is_client_error(), "nothing to activate");
    let (status, link) = send(&admin, Method::POST, &link_path, None).await;
    assert_eq!(status, StatusCode::OK);
    let url = link["url"].as_str().expect("url");
    assert!(url.contains("/api/v0/lti/tool/register?token="));
    let (_, details) = send(&admin, Method::GET, &base, None).await;
    let shown = details["registration"].clone();
    let (_, list) = send(&admin, Method::GET, "/platforms", None).await;
    for response in [&details, &list] {
        assert!(!response.to_string().contains("token="));
    }

    // The platform answers.
    let mut conn = app.pool.acquire().await.expect("connection");
    edit_lti_platform_registration(&mut conn, id, |new| {
        new.issuer = Some(format!("https://{id}.example.com"));
        new.client_id = Some("client".to_string());
        new.auth_login_url = Some("https://moodle.example.com/auth".to_string());
        new.auth_token_url = Some("https://moodle.example.com/token".to_string());
        new.jwks_url = Some("https://moodle.example.com/jwks".to_string());
    })
    .await;

    let (status, _) = send(&admin, Method::POST, &link_path, None).await;
    assert_eq!(status, StatusCode::CONFLICT);
    // Neither the version the draft had nor the current one can blank the addresses.
    let (_, details) = send(&admin, Method::GET, &base, None).await;
    let current = details["registration"].clone();
    let draft_path = format!("{base}/draft");
    for version in [&shown, &current] {
        let body = json!({
            "draft": draft_body(),
            "updated_at": version["updated_at"],
        });
        let (status, _) = send(&admin, Method::PUT, &draft_path, body).await;
        assert_eq!(status, StatusCode::CONFLICT);
    }
    let (_, unchanged) = send(&admin, Method::GET, &base, None).await;
    assert_eq!(unchanged["registration"], current);
    let state = format!("{base}/state");
    let (status, _) = send(&admin, Method::PUT, &state, activation(&shown)).await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (_, on) = send(&admin, Method::PUT, &state, activation(&current)).await;
    assert_eq!(on["state"], "active");
}
