use actix_web::http::StatusCode;
use actix_web::test::TestRequest;
use headless_lms_lti::keys::LtiSigner;
use headless_lms_utils::strings::decode_html_entities;
use jsonwebtoken::{Algorithm, EncodingKey, Header};
use models::lti::LtiRegistrationState;
use models::lti::lti_tool_deployments::{self, LtiToolDeploymentScope};
use models::lti::lti_tool_notices::{self, LtiToolNoticeContent};
use models::lti::lti_tool_registrations::{self, NewLtiToolRegistration};
use models::lti::lti_tool_resource_links::{self, LtiToolPlacement, LtiToolResourceLink};
use models::roles::{RoleDomain, UserRole};
use models::test_helper::{edit_lti_tool_link_settings, edit_lti_tool_registration};
use serde_json::{Value, json};

use super::*;
use crate::controllers::lti::page_texts;
use crate::controllers::lti::platform::auth::REPOSTED_FIELD;
use crate::test_helper::lti::*;
use crate::test_helper::*;

const TOOL_KEY: &[u8] = include_bytes!("../../mock_lti_platform/test_private_key.pem");
const TOOL_PUBLIC_KEY: &str = include_str!("../../mock_lti_platform/test_public_key.pem");
const OTHER_KEY: &[u8] =
    include_bytes!("../../../../../lti/src/protocol/validation/test_other_key.pem");
const RETURN_PATH: &str = "/api/v0/lti/platform/deep-link/return";

const MESSAGE_TYPE: &str = "https://purl.imsglobal.org/spec/lti/claim/message_type";
const VERSION: &str = "https://purl.imsglobal.org/spec/lti/claim/version";
const DEPLOYMENT_ID: &str = "https://purl.imsglobal.org/spec/lti/claim/deployment_id";
const RESOURCE_LINK: &str = "https://purl.imsglobal.org/spec/lti/claim/resource_link";
const TARGET_LINK_URI: &str = "https://purl.imsglobal.org/spec/lti/claim/target_link_uri";
const SETTINGS: &str = "https://purl.imsglobal.org/spec/lti-dl/claim/deep_linking_settings";
const DATA: &str = "https://purl.imsglobal.org/spec/lti-dl/claim/data";
const ITEMS: &str = "https://purl.imsglobal.org/spec/lti-dl/claim/content_items";
const MESSAGE: &str = "https://purl.imsglobal.org/spec/lti-dl/claim/msg";

/// What the relay page posts to the editor.
fn content_of(answer: &Answer) -> Value {
    assert_eq!(answer.status, StatusCode::OK, "{}", answer.body);
    let content = regex::Regex::new(r#"<body data-content="([^"]*)">"#).unwrap();
    let content = content.captures(&answer.body).unwrap();
    serde_json::from_str(&decode_html_entities(&content[1])).unwrap()
}

fn return_request(token: &str) -> TestRequest {
    TestRequest::post()
        .uri(RETURN_PATH)
        .set_form([(TOKEN_FIELD, token), (REPOSTED_FIELD, "1")])
}

struct Tool {
    id: Uuid,
    client_id: String,
}

/// A course with two teachers, and two tools that are available in it.
struct Fixture {
    teacher: Uuid,
    other_teacher: Uuid,
    learner: Uuid,
    course: Uuid,
    tool: Tool,
    other_tool: Tool,
}

impl Fixture {
    /// The teachers have already seen the notices about the tools.
    async fn insert() -> Self {
        let fixture = Self::insert_without_notice().await;
        let mut conn = IsolatedConn::init().await;
        let mut tx = conn.begin().await;
        for user in [fixture.teacher, fixture.other_teacher] {
            for tool in [&fixture.tool, &fixture.other_tool] {
                let content = LtiToolNoticeContent::default();
                lti_tool_notices::record(tx.as_mut(), user, tool.id, content)
                    .await
                    .unwrap();
            }
        }
        tx.commit().await;
        fixture
    }

    async fn insert_without_notice() -> Self {
        let mut conn = IsolatedConn::init().await;
        let mut tx = conn.begin().await;
        insert_data!(tx: tx; user: teacher, org: org, course: course);
        insert_data!(tx: tx; user: other_teacher);
        insert_data!(tx: tx; user: learner);
        for user in [teacher, other_teacher] {
            models::roles::insert(
                tx.as_mut(),
                user,
                UserRole::Teacher,
                RoleDomain::Course(course),
            )
            .await
            .unwrap();
        }
        let mut tools = vec![];
        for _ in 0..2 {
            let tool = lti_tool_registrations::insert(
                tx.as_mut(),
                PKeyPolicy::Generate,
                &Uuid::new_v4().to_string(),
                LtiRegistrationState::Active,
                &NewLtiToolRegistration {
                    deep_linking_url: Some("https://tool.example.com/pick".to_string()),
                    jwks_url: None,
                    public_key_pem: Some(TOOL_PUBLIC_KEY.to_string()),
                    ..a_tool()
                },
            )
            .await
            .unwrap();
            lti_tool_deployments::insert(
                tx.as_mut(),
                PKeyPolicy::Generate,
                tool.id,
                LtiToolDeploymentScope::Course(course),
            )
            .await
            .unwrap();
            tools.push(Tool {
                id: tool.id,
                client_id: tool.client_id,
            });
        }
        tx.commit().await;
        let other_tool = tools.pop().unwrap();
        Self {
            teacher,
            other_teacher,
            learner,
            course,
            tool: tools.pop().unwrap(),
            other_tool,
        }
    }

    /// Opens the picker to point the link at something else.
    async fn open_picker_for(&self, browser: &Browser, link: Uuid) -> Answer {
        let request = TestRequest::get().uri(&format!(
            "/api/v0/lti/platform/launch/deep-link/{}?course_id={}&placement=block&accept_multiple=true&link_id={link}",
            self.tool.id, self.course
        ));
        browser.send(request).await
    }

    fn launch_request(&self, placement: &str, accept_multiple: bool) -> TestRequest {
        TestRequest::get().uri(&format!(
            "/api/v0/lti/platform/launch/deep-link/{}?course_id={}&placement={placement}&accept_multiple={accept_multiple}",
            self.tool.id, self.course
        ))
    }

    /// Opens the picker as a browser does, and returns the claims the tool gets.
    async fn open_picker(
        &self,
        app: &TestApp,
        browser: &Browser,
        placement: &str,
        accept_multiple: bool,
    ) -> Value {
        let request = self.launch_request(placement, accept_multiple);
        let (_, login) = browser.send(request).await.form();
        assert_eq!(login["target_link_uri"], "https://tool.example.com/pick");
        let (_, answer) = browser.authorize(&login).await.form();
        app.claims_in(&answer)
    }

    /// The claims of a good response with one item.
    fn response(&self, request: &Value) -> Value {
        let now = Utc::now().timestamp();
        json!({
            "iss": self.tool.client_id,
            "aud": SITE,
            "iat": now,
            "exp": now + 60,
            "nonce": Uuid::new_v4(),
            MESSAGE_TYPE: "LtiDeepLinkingResponse",
            VERSION: "1.3.0",
            DEPLOYMENT_ID: self.tool.id,
            DATA: request[SETTINGS]["data"],
            ITEMS: [{ "type": "ltiResourceLink", "title": "Simulation" }],
        })
    }

    async fn links(&self) -> Vec<LtiToolResourceLink> {
        lti_tool_resource_links::get_by_course(&mut connection().await, self.course)
            .await
            .unwrap()
    }
}

fn sign(claims: &Value, key: &[u8]) -> String {
    let key = EncodingKey::from_rsa_pem(key).unwrap();
    jsonwebtoken::encode(&Header::new(Algorithm::RS256), claims, &key).unwrap()
}

#[actix_web::test]
async fn the_picker_shows_the_notice_first_and_gets_nothing_without_it() {
    let app = TestApp::new().await;
    let fixture = Fixture::insert_without_notice().await;
    edit_lti_tool_registration(&mut connection().await, fixture.tool.id, |it| {
        it.share_email = true;
    })
    .await;
    let browser = app.browser(fixture.teacher).await;
    let continue_past_notice = async || {
        let notice = browser.send(fixture.launch_request("block", true)).await;
        let (action, fields) = notice.form();
        assert!(action.ends_with("/launch/continue"), "{action}");
        assert!(notice.body.contains("<li>your email address</li>"));
        let request = TestRequest::post()
            .uri(action.trim_start_matches(SITE))
            .insert_header(("Sec-Fetch-Site", "same-origin"))
            .set_form([("code", &fields["code"])]);
        browser.send(request).await.form().1
    };

    let login = continue_past_notice().await;
    lti_tool_notices::delete(&mut connection().await, fixture.teacher, fixture.tool.id)
        .await
        .unwrap();
    let refused = browser.authorize(&login).await;
    refused.refusal(LtiErrorCode::UnknownLaunch).await;

    let login = continue_past_notice().await;
    let (_, answer) = browser.authorize(&login).await.form();
    let claims = app.claims_in(&answer);
    assert_eq!(claims[MESSAGE_TYPE], "LtiDeepLinkingRequest");
    assert!(claims["email"].is_string());
    assert!(claims.get("name").is_none());
}

#[actix_web::test]
async fn picked_content_becomes_links_in_the_course() {
    let app = TestApp::new().await;
    let fixture = Fixture::insert().await;
    let browser = app.browser(fixture.teacher).await;
    let request = fixture.open_picker(&app, &browser, "block", true).await;

    assert_eq!(request[MESSAGE_TYPE], "LtiDeepLinkingRequest");
    assert_eq!(request[TARGET_LINK_URI], "https://tool.example.com/pick");
    assert!(request.get(RESOURCE_LINK).is_none());
    let mut settings = request[SETTINGS].clone();
    let data = settings.as_object_mut().unwrap().remove("data").unwrap();
    assert_eq!(
        settings,
        json!({
            "deep_link_return_url": format!("{SITE}{RETURN_PATH}"),
            "accept_types": ["ltiResourceLink"],
            "accept_presentation_document_targets": ["iframe", "window"],
            "accept_multiple": true,
            "accept_lineitem": false,
        })
    );
    assert!(!data.as_str().unwrap().is_empty());
    // The tool must not learn our id of the user.
    assert!(!request.to_string().contains(&fixture.teacher.to_string()));

    let mut response = fixture.response(&request);
    response[MESSAGE] = json!("</script><script>alert('x')</script>\"&amp;");
    response[ITEMS] = json!([
        {
            "type": "ltiResourceLink",
            "url": "https://tool.example.com/a",
            "title": "First",
            "text": "Text",
            "custom": { "level": "1" },
            "window": {},
            "lineItem": { "scoreMaximum": 5 },
        },
        { "type": "ltiResourceLink" },
    ]);
    let token = sign(&response, TOOL_KEY);

    // The tool's page posts cross-site, so the first request has no cookie.
    let first = TestRequest::post()
        .uri(RETURN_PATH)
        .set_form([(TOKEN_FIELD, &token)]);
    let (action, fields) = app.guest().send(first).await.form();
    assert_eq!(action, format!("{SITE}{RETURN_PATH}"));
    assert_eq!(fields[TOKEN_FIELD], token);
    assert_eq!(fields.len(), 2);
    assert_eq!(fixture.links().await, vec![]);

    let answer = browser.send(return_request(&fields[TOKEN_FIELD])).await;
    let content = content_of(&answer);
    assert_eq!(
        content["message"],
        "</script><script>alert('x')</script>\"&amp;"
    );
    assert_eq!(answer.body.matches("<script>").count(), 1);
    assert!(answer.body.contains("location.origin"));

    let links = fixture.links().await;
    assert_eq!(links.len(), 2);
    let ids: Vec<Uuid> = serde_json::from_value(content["link_ids"].clone()).unwrap();
    let link = |id: Uuid| links.iter().find(|link| link.id == id).unwrap();
    let (first, second) = (link(ids[0]), link(ids[1]));
    assert_eq!(
        (first.title.as_str(), second.title.as_str()),
        ("First", "Test tool")
    );
    assert_eq!(first.description.as_deref(), Some("Text"));
    assert_eq!(
        first.target_link_uri.as_deref(),
        Some("https://tool.example.com/a")
    );
    assert_eq!(first.custom_parameters, json!({ "level": "1" }));
    assert!(first.opens_in_new_window && !second.opens_in_new_window);
    for link in links {
        assert_eq!(link.placement, LtiToolPlacement::Block);
        assert_eq!(link.lti_tool_registration_id, fixture.tool.id);
    }
}

#[actix_web::test]
async fn a_refused_answer_leaves_the_request_usable_and_a_repeated_one_changes_nothing() {
    let app = TestApp::new().await;
    let fixture = Fixture::insert().await;
    let browser = app.browser(fixture.teacher).await;
    let request = fixture.open_picker(&app, &browser, "exercise", true).await;
    let mut good = fixture.response(&request);
    good[ITEMS][0]["lineItem"] = json!({ "scoreMaximum": 5 });
    let now = Utc::now().timestamp();
    let too_many = vec![json!({ "type": "ltiResourceLink" }); 51];

    for (claim, value, code) in [
        ("iss", json!("nobody"), LtiErrorCode::UnknownRegistration),
        ("iss", json!("a\0b"), LtiErrorCode::UnknownRegistration),
        // The other tool has the same key, so only `data` tells them apart.
        (
            "iss",
            json!(fixture.other_tool.client_id),
            LtiErrorCode::InvalidDeepLinkingData,
        ),
        (
            "aud",
            json!("https://other.example"),
            LtiErrorCode::WrongAudience,
        ),
        ("exp", json!(now - 61), LtiErrorCode::TokenExpired),
        ("iat", json!(now - 3700), LtiErrorCode::ClockSkew),
        ("nonce", json!(""), LtiErrorCode::NonceMismatch),
        (VERSION, json!("1.1"), LtiErrorCode::UnsupportedVersion),
        (
            MESSAGE_TYPE,
            json!("LtiDeepLinkingRequest"),
            LtiErrorCode::UnsupportedMessageType,
        ),
        (
            DEPLOYMENT_ID,
            json!(fixture.other_tool.id),
            LtiErrorCode::UnknownDeployment,
        ),
        (DATA, Value::Null, LtiErrorCode::InvalidDeepLinkingData),
        (DATA, json!("made-up"), LtiErrorCode::InvalidDeepLinkingData),
        (ITEMS, json!(too_many), LtiErrorCode::TooManyItems),
        (
            ITEMS,
            json!([{ "type": "ltiResourceLink" }, { "type": "html", "html": "x" }]),
            LtiErrorCode::InvalidClaims,
        ),
        (
            ITEMS,
            json!([{ "type": "ltiResourceLink", "url": "https://elsewhere.example/" }]),
            LtiErrorCode::InvalidClaims,
        ),
        (
            ITEMS,
            json!([{ "type": "ltiResourceLink", "custom": { "level": "1\nuser=2" } }]),
            LtiErrorCode::InvalidClaims,
        ),
    ] {
        let mut bad = good.clone();
        bad[claim] = value;
        let row = browser
            .send(return_request(&sign(&bad, TOOL_KEY)))
            .await
            .refusal(code)
            .await;
        assert_eq!(row.user_id, Some(fixture.teacher), "{claim}");
        assert_eq!(row.message_type.as_deref(), Some("LtiDeepLinkingResponse"));
    }
    browser
        .send(return_request(&sign(&good, OTHER_KEY)))
        .await
        .refusal(LtiErrorCode::BadSignature)
        .await;
    assert_eq!(fixture.links().await, vec![]);

    let token = sign(&good, TOOL_KEY);
    let content = content_of(&browser.send(return_request(&token)).await);
    assert_eq!(content["link_ids"].as_array().unwrap().len(), 1);
    let link = fixture.links().await.remove(0);
    assert_eq!(link.placement, LtiToolPlacement::Exercise);

    // The same message again, and a new one with the used `data`.
    let again = sign(&fixture.response(&request), TOOL_KEY);
    for repeated in [&token, &again] {
        browser
            .send(return_request(repeated))
            .await
            .refusal(LtiErrorCode::InvalidDeepLinkingData)
            .await;
        assert_eq!(fixture.links().await, std::slice::from_ref(&link));
    }

    // A nonce works once also with a new request.
    let mut reused = fixture.response(&fixture.open_picker(&app, &browser, "block", true).await);
    reused["nonce"] = good["nonce"].clone();
    browser
        .send(return_request(&sign(&reused, TOOL_KEY)))
        .await
        .refusal(LtiErrorCode::NonceReplayed)
        .await;
    assert_eq!(fixture.links().await.len(), 1);
}

#[actix_web::test]
async fn a_tool_with_a_key_set_can_return_content() {
    let app = TestApp::new().await;
    let fixture = Fixture::insert().await;
    let conf = init_app_conf().unwrap();
    let tool_signer = LtiSigner::from_config(&conf.lti_configuration).unwrap();
    let mut keys = mockito::Server::new_async().await;
    keys.mock("GET", "/jwks.json")
        .with_body(serde_json::to_string(&tool_signer.public_keys()).unwrap())
        .create_async()
        .await;
    edit_lti_tool_registration(&mut connection().await, fixture.tool.id, |it| {
        it.public_key_pem = None;
        it.jwks_url = Some(format!("{}/jwks.json", keys.url()));
    })
    .await;
    let browser = app.browser(fixture.teacher).await;
    let request = fixture.open_picker(&app, &browser, "block", true).await;
    let response = fixture.response(&request);

    // The pasted key no longer counts.
    let old_key = return_request(&sign(&response, TOOL_KEY));
    let answer = browser.send(old_key).await;
    assert!(answer.status.is_client_error());
    assert_eq!(fixture.links().await, vec![]);

    let token = tool_signer.sign(&response).unwrap();
    content_of(&browser.send(return_request(token.expose_secret())).await);
    assert_eq!(fixture.links().await.len(), 1);
}

#[actix_web::test]
async fn only_one_of_two_simultaneous_responses_counts() {
    let app = TestApp::new().await;
    let fixture = Fixture::insert().await;
    let browser = app.browser(fixture.teacher).await;
    let request = fixture.open_picker(&app, &browser, "block", true).await;
    let tokens = [0, 1].map(|_| sign(&fixture.response(&request), TOOL_KEY));
    let (one, other) = futures::join!(
        browser.send(return_request(&tokens[0])),
        browser.send(return_request(&tokens[1])),
    );
    let mut statuses = [one.status, other.status];
    statuses.sort();
    assert_eq!(statuses, [StatusCode::OK, StatusCode::BAD_REQUEST]);
    assert_eq!(fixture.links().await.len(), 1);
}

#[actix_web::test]
async fn a_request_for_one_link_accepts_one_and_an_empty_answer_is_fine() {
    let app = TestApp::new().await;
    let fixture = Fixture::insert().await;
    let browser = app.browser(fixture.teacher).await;
    let request = fixture.open_picker(&app, &browser, "exercise", false).await;
    assert_eq!(request[SETTINGS]["accept_multiple"], false);
    let mut response = fixture.response(&request);
    response[ITEMS] = json!([{ "type": "ltiResourceLink" }, { "type": "ltiResourceLink" }]);
    browser
        .send(return_request(&sign(&response, TOOL_KEY)))
        .await
        .refusal(LtiErrorCode::TooManyItems)
        .await;
    response[ITEMS] = json!([]);
    let token = sign(&response, TOOL_KEY);
    let content = content_of(&browser.send(return_request(&token)).await);
    assert_eq!(content, json!({ "link_ids": [], "message": null }));
}

#[actix_web::test]
async fn an_existing_link_can_get_other_content_and_keeps_its_id() {
    let app = TestApp::new().await;
    let fixture = Fixture::insert().await;
    let browser = app.browser(fixture.teacher).await;
    let request = fixture.open_picker(&app, &browser, "block", true).await;
    let token = sign(&fixture.response(&request), TOOL_KEY);
    let content = browser.send(return_request(&token)).await;
    let link: Uuid = serde_json::from_value(content_of(&content)["link_ids"][0].clone()).unwrap();

    edit_lti_tool_link_settings(&mut connection().await, link, |it| {
        it.opens_in_new_window = true;
        it.description = Some("About it".to_string());
    })
    .await;

    let (_, login) = fixture.open_picker_for(&browser, link).await.form();
    let (_, answer) = browser.authorize(&login).await.form();
    let request = app.claims_in(&answer);
    assert_eq!(request[SETTINGS]["accept_multiple"], false);
    let mut response = fixture.response(&request);
    let item = json!({ "type": "ltiResourceLink", "custom": { "level": "2" } });
    response[ITEMS] = json!([item, item]);
    let token = sign(&response, TOOL_KEY);
    browser
        .send(return_request(&token))
        .await
        .refusal(LtiErrorCode::TooManyItems)
        .await;
    response[ITEMS] = json!([item]);
    let token = sign(&response, TOOL_KEY);
    let content = browser.send(return_request(&token)).await;
    assert_eq!(content_of(&content)["link_ids"], json!([link]));
    let links = fixture.links().await;
    assert_eq!(links.len(), 1);
    assert_eq!(links[0].id, link);
    // What the item leaves out stays as it was.
    assert_eq!(links[0].title, "Simulation");
    assert_eq!(links[0].description.as_deref(), Some("About it"));
    assert!(links[0].opens_in_new_window);
    assert_eq!(links[0].custom_parameters, json!({ "level": "2" }));

    lti_tool_resource_links::edit_for_testing(&mut connection().await, link, |it| {
        it.lti_tool_registration_id = fixture.other_tool.id;
    })
    .await
    .unwrap();
    fixture
        .open_picker_for(&browser, link)
        .await
        .refusal(LtiErrorCode::TargetNotFound)
        .await;
}

#[actix_web::test]
async fn only_the_teacher_who_asked_can_return_content() {
    let app = TestApp::new().await;
    let fixture = Fixture::insert().await;
    let browser = app.browser(fixture.teacher).await;
    let request = fixture.open_picker(&app, &browser, "block", true).await;
    let token = sign(&fixture.response(&request), TOOL_KEY);

    let other_teacher = app.browser(fixture.other_teacher).await;
    let row = other_teacher
        .send(return_request(&token))
        .await
        .refusal(LtiErrorCode::LoginHintMismatch)
        .await;
    assert_eq!(row.user_id, Some(fixture.other_teacher));
    app.guest()
        .send(return_request(&token))
        .await
        .refusal(LtiErrorCode::NotSignedIn)
        .await;
    assert_eq!(fixture.links().await, vec![]);
    content_of(&browser.send(return_request(&token)).await);
}

#[actix_web::test]
async fn a_change_while_the_teacher_picks_stops_the_response() {
    #[derive(Debug)]
    enum Change {
        RemoveTeachers,
        DeleteCourse,
        WithdrawTool,
        DeactivateTool,
    }
    for (change, code) in [
        (Change::RemoveTeachers, LtiErrorCode::TargetNotFound),
        (Change::DeleteCourse, LtiErrorCode::TargetNotFound),
        (Change::WithdrawTool, LtiErrorCode::ToolNotAvailable),
        (Change::DeactivateTool, LtiErrorCode::RegistrationInactive),
    ] {
        let app = TestApp::new().await;
        let fixture = Fixture::insert().await;
        let browser = app.browser(fixture.teacher).await;
        let request = fixture.open_picker(&app, &browser, "block", true).await;
        match change {
            Change::RemoveTeachers => {
                let conn = &mut connection().await;
                for user in [fixture.teacher, fixture.other_teacher] {
                    let domain = RoleDomain::Course(fixture.course);
                    models::roles::remove(conn, user, UserRole::Teacher, domain)
                        .await
                        .unwrap();
                }
            }
            Change::DeleteCourse => {
                commit_change(LtiToolChange::DeleteCourse(fixture.course)).await;
            }
            Change::WithdrawTool => {
                commit_change(LtiToolChange::WithdrawTool(fixture.tool.id)).await;
            }
            Change::DeactivateTool => {
                commit_change(LtiToolChange::DeactivateTool(fixture.tool.id)).await;
            }
        }
        let token = sign(&fixture.response(&request), TOOL_KEY);
        browser
            .send(return_request(&token))
            .await
            .refusal(code)
            .await;
        let links = fixture.links().await;
        assert!(links.is_empty(), "{change:?}");
    }
}

#[actix_web::test]
async fn the_picker_opens_only_for_editors_and_tools_that_have_one() {
    let app = TestApp::new().await;
    let fixture = Fixture::insert().await;
    let browser = app.browser(fixture.teacher).await;
    let learner = app.browser(fixture.learner).await;
    let request = || fixture.launch_request("block", true);
    learner
        .send(request())
        .await
        .refusal(LtiErrorCode::TargetNotFound)
        .await;
    let signed_out = app.guest().send(request()).await;
    assert!(signed_out.body.contains("<code>not_signed_in</code>"));
    edit_lti_tool_registration(&mut connection().await, fixture.tool.id, |it| {
        it.deep_linking_url = None;
    })
    .await;
    browser
        .send(request())
        .await
        .refusal(LtiErrorCode::ToolNotAvailable)
        .await;
}

#[actix_web::test]
async fn signed_out_refusals_run_out() {
    let app = TestApp::new().await;
    let guest = app.guest();
    let mut statuses = vec![];
    for _ in 0..=SIGNED_OUT_REFUSALS_PER_HOUR {
        statuses.push(guest.send(return_request("a.b.c")).await.status);
    }
    assert_eq!(statuses.pop(), Some(StatusCode::TOO_MANY_REQUESTS));
    assert!(
        statuses
            .iter()
            .all(|status| *status == StatusCode::BAD_REQUEST)
    );
}

#[actix_web::test]
async fn one_user_can_only_return_so_many_responses_a_minute() {
    let app = TestApp::new().await;
    let fixture = Fixture::insert().await;
    let browser = app.browser(fixture.learner).await;
    // The quota refills while the test runs, so the count is not exact.
    let mut refused = 0;
    let over_limit = loop {
        let answer = browser.send(return_request("a.b.c")).await;
        if answer.status == StatusCode::TOO_MANY_REQUESTS {
            break answer;
        }
        answer.refusal(LtiErrorCode::MalformedToken).await;
        refused += 1;
    };
    assert!((60..120).contains(&refused), "{refused}");
    assert!(over_limit.body.contains("<code>too_many_requests</code>"));
    // No reference, because nothing is logged.
    assert!(!over_limit.body.contains("Reference"));
}

#[actix_web::test]
async fn a_cancelled_choice_is_not_called_a_selection() {
    let texts = &page_texts::ENGLISH;
    for (link_ids, title) in [
        (vec![], texts.nothing_selected),
        (vec![Uuid::new_v4()], texts.selection_received),
    ] {
        let content = ReturnedContent {
            link_ids,
            message: None,
        };
        let page = relay_page(texts, &content).unwrap().into_body();
        let page = actix_web::body::to_bytes(page).await.unwrap();
        let page = String::from_utf8(page.to_vec()).unwrap();
        assert!(page.contains(&format!("<title>{title}</title>")));
    }
}
