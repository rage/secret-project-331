//! The notice before a user's first launch of a tool.

use models::courses::Course;
use models::lti::{LtiRegistrationState, lti_tool_registrations};

use super::*;

const CONTINUE_PATH: &str = "/api/v0/lti/platform/launch/continue";

impl Scene {
    /// Nobody has seen the notice about the tool.
    async fn insert_without_notice() -> Self {
        let scene = Self::insert().await;
        for user in [scene.admin, scene.exercise.learner] {
            scene.forget_notice(user).await;
        }
        scene
    }

    async fn shown_to(&self, user: Uuid) -> Option<LtiToolNoticeContent> {
        lti_tool_notices::get(&mut connection().await, user, self.exercise.tool.id)
            .await
            .unwrap()
    }

    async fn forget_notice(&self, user: Uuid) {
        lti_tool_notices::delete(&mut connection().await, user, self.exercise.tool.id)
            .await
            .unwrap();
    }

    /// Whether the tool has been given an id for the learner.
    async fn has_sub(&self) -> bool {
        let ToolExercise { tool, learner, .. } = &self.exercise;
        lti_tool_user_ids::get_sub(&mut connection().await, tool.id, *learner)
            .await
            .unwrap()
            .is_some()
    }

    async fn edit_tool(&self, edit: impl FnOnce(&mut NewLtiToolRegistration)) {
        edit_lti_tool_registration(&mut connection().await, self.exercise.tool.id, edit).await;
    }

    /// Changes which personal data the tool receives.
    async fn share(&self, name: bool, email: bool) {
        self.edit_tool(|it| {
            it.share_name = name;
            it.share_email = email;
        })
        .await;
    }

    /// The name and email in the token of a launch that shows no notice.
    async fn launched_identity(&self, app: &TestApp, browser: &Browser) -> (Value, Value) {
        let claims = app.open_tool(browser, self.launch_block()).await;
        (claims["name"].clone(), claims["email"].clone())
    }
}

impl Answer {
    /// The code of a notice about the tool.
    #[track_caller]
    fn notice_code(&self) -> String {
        let (action, mut fields) = self.form();
        assert_eq!(action, format!("{SITE}{CONTINUE_PATH}"), "{}", self.body);
        assert_eq!(fields.len(), 1);
        // The tool is reached only after the user has pressed the button.
        assert!(!self.body.contains("<script"));
        assert!(!self.body.contains("https://tool.example.com"));
        fields.remove("code").unwrap()
    }
}

/// What the browser sends when the user presses the button on our page.
fn press_continue(code: &str) -> TestRequest {
    from_site(code, "same-origin")
}

fn from_site(code: &str, sec_fetch_site: &str) -> TestRequest {
    without_metadata(code).insert_header(("Sec-Fetch-Site", sec_fetch_site.to_string()))
}

fn without_metadata(code: &str) -> TestRequest {
    TestRequest::post()
        .uri(CONTINUE_PATH)
        .set_form([("code", code)])
}

#[actix_web::test]
async fn no_way_of_opening_a_tool_skips_the_notice() {
    let app = TestApp::new().await;
    let other = Scene::insert_without_notice().await;
    let of_a_picker = LtiToolNoticeContent {
        shows_link: false,
        ..EVERYTHING
    };
    for (launch, by_admin, content) in [
        (
            Scene::launch_block as fn(&Scene) -> TestRequest,
            false,
            EVERYTHING,
        ),
        (|scene| scene.exercise.launch(), false, EVERYTHING),
        (Scene::launch_picker, true, of_a_picker),
    ] {
        let scene = Scene::insert_without_notice().await;
        let user = if by_admin {
            scene.admin
        } else {
            scene.exercise.learner
        };
        let browser = app.browser(user).await;
        // Leaving the page records nothing, so the notice comes back.
        for _ in 0..2 {
            let notice = browser.send(launch(&scene)).await;
            assert!(notice.body.contains("Before you open Test tool"));
            notice.notice_code();
            assert_eq!(scene.shown_to(user).await, None);
            assert!(!scene.has_sub().await);
            assert!(scene.launch_log_ids().await.is_empty());
        }

        let code = browser.send(launch(&scene)).await.notice_code();
        let (action, login) = browser.send(press_continue(&code)).await.form();
        assert_eq!(action, LOGIN_URL);
        assert_eq!(scene.shown_to(user).await, Some(content));
        let answer = browser.authorize(&login).await;
        let claims = app.claims_in(&answer.form().1);
        assert!(claims["email"].as_str().unwrap().ends_with("@example.com"));
        if !by_admin {
            assert_eq!(claims["name"], NAME);
        }

        // The second launch goes straight to the tool.
        let (action, _) = browser.send(launch(&scene)).await.form();
        assert_eq!(action, LOGIN_URL);

        // Another tool has a notice of its own.
        let other_launch = browser.send(other.launch_block()).await;
        other_launch.notice_code();
    }
}

#[actix_web::test]
async fn a_forged_or_repeated_continue_is_refused() {
    let app = TestApp::new().await;
    let scene = Scene::insert_without_notice().await;
    let learner = app.browser(scene.exercise.learner).await;
    let code = learner.send(scene.launch_block()).await.notice_code();

    // Requests that another site or a tool can cause. They do not use up the code.
    let own_origin = ("Origin", SITE);
    for request in [
        from_site(&code, "cross-site"),
        from_site(&code, "same-site"),
        from_site(&code, "none"),
        from_site(&code, "cross-site").insert_header(own_origin),
        without_metadata(&code),
        without_metadata(&code).insert_header(("Origin", "null")),
        without_metadata(&code).insert_header(("Origin", "http://tool.project-331.local")),
        without_metadata(&code).insert_header(("Origin", "https://project-331.local")),
    ] {
        let refused = learner.send(request).await;
        let row = refused.refusal(LtiErrorCode::InvalidClaims).await;
        assert_eq!(row.user_id, Some(scene.exercise.learner));
    }
    let without_code = TestRequest::post()
        .uri(CONTINUE_PATH)
        .insert_header(("Sec-Fetch-Site", "same-origin"));
    for request in [press_continue("made-up"), press_continue(""), without_code] {
        let refused = learner.send(request).await;
        refused.refusal(LtiErrorCode::UnknownLaunch).await;
    }
    let signed_out = app.guest().send(press_continue(&code)).await;
    assert!(signed_out.body.contains("not_signed_in"));
    assert_eq!(scene.shown_to(scene.exercise.learner).await, None);
    assert!(!scene.has_sub().await);

    // A browser without the metadata sends the origin. The code works once.
    let request = without_metadata(&code).insert_header(own_origin);
    learner.send(request).await.form();
    assert!(scene.shown_to(scene.exercise.learner).await.is_some());
    let repeated = learner.send(press_continue(&code)).await;
    repeated.refusal(LtiErrorCode::UnknownLaunch).await;
}

#[actix_web::test]
async fn another_users_notice_cannot_be_continued() {
    let app = TestApp::new().await;
    let scene = Scene::insert_without_notice().await;
    let learner = app.browser(scene.exercise.learner).await;
    let code = learner.send(scene.launch_block()).await.notice_code();
    let admin = app.browser(scene.admin).await;
    let refused = admin.send(press_continue(&code)).await;
    let row = refused.refusal(LtiErrorCode::LoginHintMismatch).await;
    assert_eq!(row.user_id, Some(scene.admin));
    for user in [scene.exercise.learner, scene.admin] {
        assert_eq!(scene.shown_to(user).await, None);
    }
}

#[actix_web::test]
async fn continuing_checks_the_access_again() {
    let app = TestApp::new().await;
    let scene = Scene::insert_without_notice().await;
    let learner = app.browser(scene.exercise.learner).await;
    let code = learner.send(scene.launch_block()).await.notice_code();
    commit_change(LtiToolChange::MakeCourseDraft(scene.exercise.course)).await;
    let refused = learner.send(press_continue(&code)).await;
    refused.refusal(LtiErrorCode::TargetNotFound).await;
    assert!(!scene.has_sub().await);
}

#[actix_web::test]
async fn the_auth_endpoint_gives_no_token_without_a_notice() {
    let app = TestApp::new().await;
    let scene = Scene::insert().await;
    let learner = app.browser(scene.exercise.learner).await;
    for is_forgotten in [false, true] {
        let (_, login) = learner.send(scene.launch_block()).await.form();
        let user = scene.exercise.learner;
        scene.forget_notice(user).await;
        if !is_forgotten {
            let without_email = LtiToolNoticeContent {
                shows_email: false,
                ..EVERYTHING
            };
            let conn = &mut connection().await;
            lti_tool_notices::record(conn, user, scene.exercise.tool.id, without_email)
                .await
                .unwrap();
        }
        let refused = learner.authorize(&login).await;
        refused.refusal(LtiErrorCode::UnknownLaunch).await;
        // The next launch shows the notice again.
        let code = learner.send(scene.launch_block()).await.notice_code();
        learner.send(press_continue(&code)).await.form();
    }
    assert!(!has_launched(scene.block, scene.exercise.learner).await);
}

#[actix_web::test]
async fn the_notice_comes_back_when_the_tool_receives_more() {
    let app = TestApp::new().await;
    let scene = Scene::insert_without_notice().await;
    scene.share(false, false).await;
    let learner = app.browser(scene.exercise.learner).await;
    let read_and_continue = async || {
        let notice = learner.send(scene.launch_block()).await;
        learner
            .send(press_continue(&notice.notice_code()))
            .await
            .form();
        notice.body
    };

    let notice = read_and_continue().await;
    assert!(notice.contains("It does not receive your name or email address."));
    let identity = scene.launched_identity(&app, &learner).await;
    assert_eq!(identity, (Value::Null, Value::Null));

    // The row predates each setting, so the notice comes first.
    scene.share(true, false).await;
    let notice = read_and_continue().await;
    assert!(notice.contains("<li>your name</li>"));
    assert!(!notice.contains("<li>your email address</li>"));
    let identity = scene.launched_identity(&app, &learner).await;
    assert_eq!(identity, (json!(NAME), Value::Null));

    // Receiving less needs no new notice, and the row does not outweigh the setting.
    scene.share(false, false).await;
    let identity = scene.launched_identity(&app, &learner).await;
    assert_eq!(identity, (Value::Null, Value::Null));

    // The setting changes while the notice is open.
    scene.share(true, true).await;
    scene.forget_notice(scene.exercise.learner).await;
    scene.share(true, false).await;
    let code = learner.send(scene.launch_block()).await.notice_code();
    scene.share(true, true).await;
    let second = learner.send(press_continue(&code)).await;
    assert!(second.body.contains("<li>your email address</li>"));
    second.notice_code();
    let shown = scene.shown_to(scene.exercise.learner).await;
    assert!(!shown.unwrap().shows_email);
}

#[actix_web::test]
async fn a_pickers_notice_does_not_stand_in_for_that_of_a_link() {
    const LINK_LINE: &str = "the title of the link you open";
    let app = TestApp::new().await;
    let scene = Scene::insert_without_notice().await;
    let admin = app.browser(scene.admin).await;
    let notice = admin.send(scene.launch_picker()).await;
    assert!(!notice.body.contains(LINK_LINE));
    let code = notice.notice_code();
    assert_eq!(admin.send(press_continue(&code)).await.form().0, LOGIN_URL);
    let notice = admin.send(scene.launch_block()).await;
    assert!(notice.body.contains(LINK_LINE));

    // The notice of a link says all that a picker's does.
    let code = notice.notice_code();
    assert_eq!(admin.send(press_continue(&code)).await.form().0, LOGIN_URL);
    assert_eq!(admin.send(scene.launch_picker()).await.form().0, LOGIN_URL);
}

#[actix_web::test]
async fn an_admins_test_launch_needs_no_notice_and_sends_no_personal_data() {
    let app = TestApp::new().await;
    let scene = Scene::insert_without_notice().await;
    let admin = app.browser(scene.admin).await;
    let claims = app.open_tool(&admin, scene.launch_test()).await;
    assert!(claims.get("name").is_none() && claims.get("email").is_none());
}

#[actix_web::test]
async fn the_notice_is_in_the_courses_language_and_cannot_be_framed_elsewhere() {
    let app = TestApp::new().await;
    let scene = Scene::insert_without_notice().await;
    scene
        .edit_tool(|it| {
            it.operator_name = Some("Ab & <b>".to_string());
            it.privacy_policy_url = Some("https://policy.example/?a=1&b=2".to_string());
        })
        .await;
    let conn = &mut connection().await;
    let in_finnish = |it: &mut Course| it.language_code = "fi".to_string();
    models::courses::edit_for_testing(conn, scene.exercise.course, in_finnish)
        .await
        .unwrap();
    let learner = app.browser(scene.exercise.learner).await;
    let Answer { headers, body, .. } = learner.send(scene.launch_block()).await;
    assert_eq!(
        headers.get("content-security-policy").unwrap(),
        "frame-ancestors 'self'"
    );
    assert_eq!(headers.get("cache-control").unwrap(), "no-store");
    assert!(body.contains(r#"<html lang="fi">"#));
    assert!(body.contains("Ennen kuin avaat työkalun Test tool"));
    assert!(body.contains("jota ylläpitää Ab &amp; &lt;b&gt;."));
    assert!(body.contains(r#"href="https://policy.example/?a=1&amp;b=2""#));
}

#[actix_web::test]
async fn everyone_who_sees_the_course_can_read_what_its_tools_receive() {
    let app = TestApp::new().await;
    let scene = Scene::insert_without_notice().await;
    let ToolExercise { course, .. } = scene.exercise;
    let tool = scene.exercise.tool.id;
    scene
        .edit_tool(|it| {
            it.share_email = false;
            it.operator_name = Some("Tool Ltd".to_string());
            it.privacy_policy_url = Some("javascript:alert(1)".to_string());
        })
        .await;
    let guest = app.guest();
    let read = async |tool: Uuid, course: Uuid| {
        let uri = format!("/api/v0/lti/platform/tools/{tool}/notice?course_id={course}");
        guest.send(TestRequest::get().uri(&uri)).await
    };
    let notice = read(tool, course).await;
    assert_eq!(notice.status, StatusCode::OK);
    for text in [
        "is an external tool run by Tool Ltd.",
        "<li>your name</li>",
        "We have no link to the tool's privacy policy.",
    ] {
        assert!(notice.body.contains(text), "{text}");
    }
    for text in ["<form", "<li>your email address</li>", "javascript:"] {
        assert!(!notice.body.contains(text), "{text}");
    }

    // Reading it is not the notice before the first launch.
    let learner = app.browser(scene.exercise.learner).await;
    learner.send(scene.launch_block()).await.notice_code();

    let refused = async |tool: Uuid, course: Uuid| {
        let answer = read(tool, course).await;
        assert!(answer.body.contains("<code>target_not_found</code>"));
        assert!(!answer.body.contains("Tool Ltd"));
    };
    refused(tool, Uuid::new_v4()).await;
    refused(Uuid::new_v4(), course).await;
    commit_change(LtiToolChange::DeactivateTool(tool)).await;
    refused(tool, course).await;
    let active = LtiRegistrationState::Active;
    lti_tool_registrations::set_state(&mut connection().await, tool, active)
        .await
        .unwrap();
    commit_change(LtiToolChange::MakeCourseDraft(course)).await;
    refused(tool, course).await;
}
