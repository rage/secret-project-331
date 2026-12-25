//! `submit`, the relay page and the login that shows it. Needs `REDIS_URL` and fails without it.

use actix_web::body::to_bytes;
use actix_web::http::StatusCode;
use actix_web::test::TestRequest;
use headless_lms_lti::LtiErrorCode;
use headless_lms_lti::protocol::deep_linking::{DeepLinkingSettings, LTI_RESOURCE_LINK};
use headless_lms_lti::tool::deep_linking::{Picking, Submission};
use headless_lms_models::test_helper::{
    edit_lti_platform_registration, insert_lti_platform_registration,
};
use models::lti::lti_launches::LtiLaunch;
use models::lti::{lti_platform_deployments, lti_user_links};

use super::*;
use crate::controllers::lti::page_texts;
use crate::test_helper::lti::{Answer, SITE, TestApp};
use crate::test_helper::*;

const PLATFORM: &str = "https://moodle.example";
/// Tells the login of the new window that a page in the platform's frame waits for it.
const FROM_FRAME: &str = r#"<input type="hidden" name="from_frame" value="1">"#;

async fn send(app: &TestApp, request: TestRequest) -> Answer {
    let answer = app.guest().send(request).await;
    // The relay needs its opener, and the platform its frame.
    assert!(!answer.headers.contains_key("cross-origin-opener-policy"));
    assert!(!answer.headers.contains_key("x-frame-options"));
    let csp = answer.headers.get("content-security-policy");
    assert!(csp.is_none_or(|csp| !csp.to_str().unwrap().contains("frame-ancestors")));
    assert!(answer.cookies.is_empty());
    answer
}

/// A committed platform whose user 42 is linked.
async fn picking() -> Picking {
    let mut conn = IsolatedConn::init().await;
    let mut tx = conn.begin().await;
    insert_data!(tx: tx; user: user_id);
    let old = insert_lti_platform_registration(tx.as_mut()).await;
    let registration = edit_lti_platform_registration(tx.as_mut(), old.id, |new| {
        new.issuer = Some(PLATFORM.to_string());
    })
    .await;
    let deployment = lti_platform_deployments::insert(
        tx.as_mut(),
        PKeyPolicy::Generate,
        registration.id,
        "1",
        None,
    )
    .await
    .unwrap();
    lti_user_links::insert(tx.as_mut(), registration.id, &"42".into(), user_id)
        .await
        .unwrap();
    tx.commit().await;
    Picking {
        launch_id: Uuid::new_v4(),
        user_id,
        sub: "42".try_into().unwrap(),
        registration_id: registration.id,
        deployment_id: deployment.id,
        settings: DeepLinkingSettings {
            deep_link_return_url: format!("{PLATFORM}/return?a=1&b=2"),
            accept_types: vec![LTI_RESOURCE_LINK.to_string()],
            accept_presentation_document_targets: vec![],
            accept_multiple: None,
            accept_lineitem: None,
            data: None,
        },
        from_frame: true,
    }
}

fn submit_request(code: &str) -> TestRequest {
    TestRequest::post()
        .uri(SUBMIT_PATH)
        .set_form([("code", code)])
}

async fn refused(answer: &Answer, code: LtiErrorCode) -> LtiLaunch {
    assert_eq!(answer.status, StatusCode::BAD_REQUEST);
    assert!(!answer.body.contains("JWT"));
    answer.refusal(code).await
}

#[actix_web::test]
async fn a_choice_is_posted_to_the_platform_once() {
    let app = TestApp::new().await;
    let picking = picking().await;
    let submission = Submission {
        picking,
        items: vec![],
    };
    let code = app.store.put(&submission).await.unwrap();
    let answer = send(&app, submit_request(code.expose_secret())).await;
    let (action, form) = answer.form();
    assert_eq!(action, format!("{PLATFORM}/return?a=1&b=2"));
    assert!(form["JWT"].starts_with("ey"));

    let replayed = send(&app, submit_request(code.expose_secret())).await;
    refused(&replayed, LtiErrorCode::LaunchExpired).await;
}

#[actix_web::test]
async fn an_unusable_submit_is_refused_and_logged() {
    let app = TestApp::new().await;
    let unknown = send(&app, submit_request("unknown")).await;
    refused(&unknown, LtiErrorCode::LaunchExpired).await;
    let picking_code = app.store.put(&picking().await).await.unwrap();
    let not_a_choice = send(&app, submit_request(picking_code.expose_secret())).await;
    let row = refused(&not_a_choice, LtiErrorCode::LaunchExpired).await;
    assert_eq!(row.message_type, None);
    let no_form = send(&app, TestRequest::post().uri(SUBMIT_PATH)).await;
    refused(&no_form, LtiErrorCode::LaunchExpired).await;

    let mut picking = picking().await;
    picking.settings.deep_link_return_url = "https://evil.example/return".to_string();
    let registration_id = picking.registration_id;
    let submission = Submission {
        picking,
        items: vec![],
    };
    let code = app.store.put(&submission).await.unwrap();
    let elsewhere = send(&app, submit_request(code.expose_secret())).await;
    assert!(!elsewhere.body.contains("evil.example"));
    let row = refused(&elsewhere, LtiErrorCode::InvalidClaims).await;
    assert_eq!(row.lti_platform_registration_id, Some(registration_id));
    assert_eq!(row.message_type.as_deref(), Some("LtiDeepLinkingResponse"));
}

fn login_uri(target_link_uri: Option<&str>) -> String {
    let mut query = url::form_urlencoded::Serializer::new(String::new());
    query
        .append_pair("iss", PLATFORM)
        .append_pair("client_id", "client")
        .append_pair("login_hint", "hint\"><script>");
    if let Some(uri) = target_link_uri {
        query.append_pair("target_link_uri", uri);
    }
    format!("{LOGIN_PATH}?{}", query.finish())
}

#[actix_web::test]
async fn only_a_framed_login_for_the_picker_shows_the_relay() {
    let app = TestApp::new().await;
    let framed = |target_link_uri: Option<&str>| {
        TestRequest::get()
            .uri(&login_uri(target_link_uri))
            .insert_header(("Sec-Fetch-Dest", "iframe"))
    };
    let picker = format!("{SITE}/api/v0/lti/tool/deep-link");
    let Answer { status, body, .. } = send(&app, framed(Some(&picker))).await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        body.contains(r#"<form id="open-picker" method="post" action="/api/v0/lti/tool/login">"#)
    );
    assert!(body.contains(&format!(
        r#"<input type="hidden" name="target_link_uri" value="{picker}">"#
    )));
    assert!(body.contains(FROM_FRAME));
    assert!(body.contains(r#"value="hint&quot;&gt;&lt;script&gt;""#));
    assert!(!body.contains(r#"id="next""#));

    for other in [
        None,
        Some(SITE.to_string()),
        Some("/api/v0/lti/tool/deep-link".to_string()),
        Some(format!("{picker}/")),
        Some(format!("{picker}/submit")),
        Some(format!("{picker}?a=1")),
        Some("https://evil.example/api/v0/lti/tool/deep-link".to_string()),
        Some(format!("https://evil.example/?{picker}")),
    ] {
        let Answer { status, body, .. } = send(&app, framed(other.as_deref())).await;
        assert_eq!(status, StatusCode::OK);
        assert!(body.contains("Open in a new window"), "{other:?}");
        assert!(body.contains("noopener"), "{other:?}");
        // No page waits for the answer of a window without an opener.
        assert!(!body.contains("from_frame"), "{other:?}");
        assert!(!body.contains("lti-picker"), "{other:?}");
    }
}

#[actix_web::test]
async fn the_relay_page_has_the_link_for_an_unframed_window() {
    let parameters = LoginRequest {
        iss: Some(PLATFORM.to_string()),
        ..Default::default()
    };
    let redirect = Url::parse("https://moodle.example/auth?a=1&b=2").unwrap();
    let response = relay_page(&page_texts::ENGLISH, &parameters, Some(&redirect));
    let body = to_bytes(response.into_body()).await.ok().unwrap();
    let body = String::from_utf8(body.to_vec()).unwrap();
    assert!(
        body.contains(r#"<a id="next" href="https://moodle.example/auth?a=1&amp;b=2" hidden></a>"#)
    );
    assert!(!body.contains(r#"name="client_id""#));
    // Would end the script early.
    assert_eq!(RELAY_SCRIPT.matches("</").count(), 0);
}

#[actix_web::test]
async fn the_relay_page_only_runs_its_own_script() {
    let response = relay_page(&page_texts::ENGLISH, &LoginRequest::default(), None);
    let csp = response.headers().get(CONTENT_SECURITY_POLICY).unwrap();
    let csp = csp.to_str().unwrap().to_string();
    let body = to_bytes(response.into_body()).await.ok().unwrap();
    let body = String::from_utf8(body.to_vec()).unwrap();
    assert_eq!(body.matches("<script").count(), 1);
    // Browsers hash exactly what is between the tags.
    let script = body.split_once("<script>").unwrap().1;
    let script = script.split_once("</script>").unwrap().0;
    let hash = BASE64_STANDARD.encode(Sha256::digest(script));
    let directives: Vec<_> = csp.split("; ").collect();
    let script_src = format!("script-src 'sha256-{hash}'");
    assert!(directives.contains(&script_src.as_str()), "{csp}");
    assert!(directives.contains(&"default-src 'none'"), "{csp}");
    assert!(directives.contains(&"base-uri 'none'"), "{csp}");
    assert!(!csp.contains("form-action"));
}
