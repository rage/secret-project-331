//! Needs `REDIS_URL` and fails without it.

use actix_web::http::StatusCode;
use actix_web::test::TestRequest;
use headless_lms_lti::CourseContent;
use headless_lms_lti::protocol::deep_linking::{DeepLinkingSettings, LTI_RESOURCE_LINK};
use headless_lms_models::test_helper::{insert_lti_platform_registration, insert_lti_test_exam};
use models::lti::{
    lti_course_publications, lti_exam_publications, lti_launches, lti_platform_deployments,
    lti_user_links,
};
use models::roles::{self, RoleDomain, UserRole};
use secrecy::ExposeSecret;
use serde_json::{Value, json};

use super::*;
use crate::test_helper::lti::{Browser, TestApp};
use crate::test_helper::*;

/// Sends the body and returns the status and the JSON answer, null for an error.
async fn post(browser: &Browser, path: &str, body: impl Serialize) -> (StatusCode, Value) {
    let request = TestRequest::post()
        .uri(&format!("/api/v0/main-frontend/lti/picker/{path}"))
        .set_json(body);
    let answer = browser.send(request).await;
    let body = match answer.status {
        StatusCode::OK => answer.json(),
        _ => Value::Null,
    };
    (answer.status, body)
}

struct Fixture {
    teacher: Uuid,
    platform: Uuid,
    deployment: Uuid,
    published: Uuid,
    unpublished: Uuid,
    /// The teacher may only review it.
    not_theirs: Uuid,
    /// The assistant's, in another organization than the other exams.
    elsewhere: Uuid,
    assistant: Uuid,
    student: Uuid,
}

impl Fixture {
    async fn create() -> Self {
        let mut conn = IsolatedConn::init().await;
        let mut tx = conn.begin().await;
        insert_data!(tx: tx; user: teacher);
        insert_data!(tx: tx; user: assistant);
        insert_data!(tx: tx; user: student);
        let mut organizations = Vec::new();
        for _ in 0..2 {
            organizations.push(
                models::organizations::insert(
                    tx.as_mut(),
                    PKeyPolicy::Generate,
                    "",
                    &Uuid::new_v4().to_string(),
                    None,
                    false,
                )
                .await
                .unwrap(),
            );
        }
        let platform = insert_lti_platform_registration(tx.as_mut()).await.id;
        let deployment = lti_platform_deployments::insert(
            tx.as_mut(),
            PKeyPolicy::Generate,
            platform,
            "1",
            None,
        )
        .await
        .unwrap()
        .id;
        let published = insert_lti_test_exam(tx.as_mut(), organizations[0]).await;
        let unpublished = insert_lti_test_exam(tx.as_mut(), organizations[0]).await;
        let not_theirs = insert_lti_test_exam(tx.as_mut(), organizations[0]).await;
        let elsewhere = insert_lti_test_exam(tx.as_mut(), organizations[1]).await;
        for (user, role, exam) in [
            (teacher, UserRole::Teacher, published),
            (teacher, UserRole::Teacher, unpublished),
            (teacher, UserRole::Reviewer, not_theirs),
            (assistant, UserRole::Assistant, elsewhere),
        ] {
            roles::insert(tx.as_mut(), user, role, RoleDomain::Exam(exam))
                .await
                .unwrap();
        }
        for exam in [published, not_theirs] {
            lti_exam_publications::upsert(tx.as_mut(), exam, platform, false)
                .await
                .unwrap();
        }
        for (sub, user) in [("42", teacher), ("43", assistant), ("44", student)] {
            lti_user_links::insert(tx.as_mut(), platform, &sub.into(), user)
                .await
                .unwrap();
        }
        tx.commit().await;
        Self {
            teacher,
            platform,
            deployment,
            published,
            unpublished,
            not_theirs,
            elsewhere,
            assistant,
            student,
        }
    }

    async fn code(&self, store: &LtiStateStore, accept_multiple: Option<bool>) -> String {
        self.code_of(store, self.teacher, "42", accept_multiple)
            .await
    }

    async fn code_of(
        &self,
        store: &LtiStateStore,
        user_id: Uuid,
        sub: &str,
        accept_multiple: Option<bool>,
    ) -> String {
        let picking = Picking {
            launch_id: Uuid::new_v4(),
            user_id,
            sub: sub.try_into().unwrap(),
            registration_id: self.platform,
            deployment_id: self.deployment,
            settings: DeepLinkingSettings {
                deep_link_return_url: "https://moodle.example/return".to_string(),
                accept_types: vec![LTI_RESOURCE_LINK.to_string()],
                accept_presentation_document_targets: vec![],
                accept_multiple,
                accept_lineitem: None,
                data: None,
            },
            from_frame: true,
        };
        let code = store.put(&picking).await.unwrap();
        code.expose_secret().to_string()
    }

    async fn grade_sync(&self, exam: Uuid) -> Option<bool> {
        let mut conn = IsolatedConn::init().await;
        let mut tx = conn.begin().await;
        lti_exam_publications::get_by_exam_and_registration(tx.as_mut(), exam, self.platform)
            .await
            .unwrap()
            .map(|publication| publication.grade_sync)
    }
}

fn item(exam: Uuid, may_publish: bool) -> Value {
    json!({ "target": format!("exam:{exam}"), "may_publish": may_publish })
}

#[actix_web::test]
async fn the_teacher_sees_the_exams_they_may_edit() {
    let app = TestApp::new().await;
    let fixture = Fixture::create().await;
    let session = app.browser(fixture.teacher).await;
    let code = fixture.code(&app.store, Some(true)).await;

    // Signing in must still be possible with the same code.
    let (status, _) = post(&app.guest(), "open", json!({ "code": code })).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let (status, body) = post(&session, "open", json!({ "code": code })).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["status"], "opened");
    assert_eq!(body["accepts_multiple"], true);
    assert_eq!(body["from_frame"], true);
    let groups = body["groups"].as_array().unwrap();
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0]["kind"], "exam");
    let items: Vec<_> = groups[0]["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| (item["target"].clone(), item["is_published"].clone()))
        .collect();
    assert_eq!(
        items,
        [
            (json!(format!("exam:{}", fixture.published)), json!(true)),
            (json!(format!("exam:{}", fixture.unpublished)), json!(false)),
        ]
    );

    // A reload works until the choice is submitted.
    let (_, reloaded) = post(&session, "open", json!({ "code": code })).await;
    assert_eq!(reloaded["status"], "opened");
    let picked = json!({ "code": code, "items": [] });
    let (_, submitted) = post(&session, "submit", picked).await;
    assert_eq!(submitted["status"], "submitted");
    let (_, replayed) = post(&session, "open", json!({ "code": code })).await;
    assert_eq!(replayed["error_code"], "launch_expired");
    let reference = replayed["reference_id"].as_str().unwrap().parse().unwrap();
    let mut conn = IsolatedConn::init().await;
    let mut tx = conn.begin().await;
    let row = lti_launches::get_by_id(tx.as_mut(), reference)
        .await
        .unwrap();
    assert_eq!(row.error_code.as_deref(), Some("launch_expired"));
    assert_eq!(row.user_id, Some(fixture.teacher));
}

#[actix_web::test]
async fn only_the_role_on_the_exam_decides() {
    let app = TestApp::new().await;
    let fixture = Fixture::create().await;

    let assistant = app.browser(fixture.assistant).await;
    let open = fixture
        .code_of(&app.store, fixture.assistant, "43", None)
        .await;
    let (_, body) = post(&assistant, "open", json!({ "code": open })).await;
    let items = body["groups"][0]["items"].as_array().unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["target"], format!("exam:{}", fixture.elsewhere));
    let picked = json!({ "code": open, "items": [item(fixture.elsewhere, true)] });
    let (_, body) = post(&assistant, "submit", picked).await;
    assert_eq!(body["status"], "submitted");
    assert_eq!(fixture.grade_sync(fixture.elsewhere).await, Some(true));

    // The platform may call anyone an instructor.
    let student = app.browser(fixture.student).await;
    let open = fixture
        .code_of(&app.store, fixture.student, "44", None)
        .await;
    let (_, body) = post(&student, "open", json!({ "code": open })).await;
    assert_eq!(body["groups"][0]["items"], json!([]));
    let picked = json!({ "code": open, "items": [item(fixture.published, false)] });
    let (status, _) = post(&student, "submit", picked).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[actix_web::test]
async fn a_code_of_another_account_opens_nothing() {
    let app = TestApp::new().await;
    let fixture = Fixture::create().await;
    let other = Fixture::create().await;
    let session = app.browser(other.teacher).await;
    let code = fixture.code(&app.store, None).await;
    let (_, body) = post(&session, "open", json!({ "code": code })).await;
    assert_eq!(body["error_code"], "launch_expired");
    let code = fixture.code(&app.store, None).await;
    let picked = json!({ "code": code, "items": [item(fixture.published, false)] });
    let (_, body) = post(&session, "submit", picked).await;
    assert_eq!(body["error_code"], "launch_expired");
}

#[actix_web::test]
async fn an_unlinked_account_picks_nothing() {
    let app = TestApp::new().await;
    let mut fixture = Fixture::create().await;
    let session = app.browser(fixture.teacher).await;
    // Another platform, where the teacher has no link.
    fixture.platform = Fixture::create().await.platform;
    let code = fixture.code(&app.store, None).await;
    let (_, body) = post(&session, "open", json!({ "code": code })).await;
    assert_eq!(body["error_code"], "account_conflict");
    let code = fixture.code(&app.store, None).await;
    let picked = json!({ "code": code, "items": [] });
    let (_, body) = post(&session, "submit", picked).await;
    assert_eq!(body["error_code"], "account_conflict");
}

#[actix_web::test]
async fn a_choice_is_stored_and_publishes_only_what_is_not_published() {
    let app = TestApp::new().await;
    let fixture = Fixture::create().await;
    let session = app.browser(fixture.teacher).await;
    let code = fixture.code(&app.store, Some(true)).await;
    let items = [
        item(fixture.published, true),
        item(fixture.unpublished, true),
    ];
    let picked = json!({ "code": code, "items": items });
    let (status, body) = post(&session, "submit", picked).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["status"], "submitted");

    let submission =
        deep_linking::take_submission(&app.store, &body["code"].as_str().unwrap().into())
            .await
            .unwrap();
    assert_eq!(submission.picking.user_id, fixture.teacher);
    let items: Vec<_> = submission
        .items
        .iter()
        .map(|item| (item.target, item.score_maximum))
        .collect();
    assert_eq!(
        items,
        [
            (LtiTarget::Exam(fixture.published), None),
            // The test exam has no exercises.
            (LtiTarget::Exam(fixture.unpublished), Some(100.0)),
        ]
    );
    // The teacher had turned scores off for it.
    assert_eq!(fixture.grade_sync(fixture.published).await, Some(false));
    assert_eq!(fixture.grade_sync(fixture.unpublished).await, Some(true));
}

/// Chapters, pages and exercises of two language versions, in an order of the teacher's.
#[actix_web::test]
async fn each_item_of_a_submit_gets_the_title_and_maximum_of_its_own_version() {
    let app = TestApp::new().await;
    let mut fixture = Fixture::create().await;
    let (items, expected) = {
        let mut conn = IsolatedConn::init().await;
        let mut tx = conn.begin().await;
        insert_data!(tx: tx; :user, :org, :course, instance: _instance, :course_module, :chapter, page: front_page, exercise: _exercise);
        let conn: &mut PgConnection = tx.as_mut();
        let mut content =
            courses::tests::Fixture::new(conn, user, org, [course, chapter, front_page]).await;
        let (english, finnish) = (content.english, content.finnish);
        let mut on_front_page = Uuid::nil();
        for (version, maximums) in [(english, [3, 4]), (finnish, [30, 40])] {
            content.allow(conn, UserRole::Teacher, version).await;
            let exercises = courses::tests::exercises_of(conn, &content, version).await;
            for (exercise, maximum) in exercises.into_iter().zip(maximums) {
                courses::tests::set_maximum(conn, exercise, maximum).await;
            }
            on_front_page = models::exercises::get_by_id(conn, exercises[0])
                .await
                .unwrap()
                .exercise_language_group_id
                .unwrap();
        }
        for (version, chapter, exercise) in [
            (english, "Chapter", "Exercise"),
            (finnish, "Luku", "Tehtävä"),
        ] {
            let chapters = models::chapters::get_course_chapters(conn, version)
                .await
                .unwrap();
            for id in chapters.into_iter().map(|it| it.id) {
                models::chapters::edit_for_testing(conn, id, |it| it.name = chapter.to_string())
                    .await
                    .unwrap();
            }
            courses::tests::rename_exercises(conn, version, exercise).await;
        }
        let finnish_chapter = lti_course_publications::get_pickable_chapters(conn, finnish)
            .await
            .unwrap()[0]
            .id;
        fixture.teacher = user;
        fixture.platform = content.context.registration.id;
        lti_user_links::insert(conn, fixture.platform, &"42".into(), user)
            .await
            .unwrap();
        tx.commit().await;

        let on_front_page = LtiTarget::Content(CourseContent::Exercise {
            exercise_language_group: on_front_page,
        });
        let on_page = LtiTarget::Content(CourseContent::Exercise {
            exercise_language_group: content.exercise_group,
        });
        let expected = [
            (on_page, finnish, "Tehtävä", 40.0),
            (
                LtiTarget::Content(CourseContent::Chapter(content.chapter)),
                english,
                "Chapter",
                7.0,
            ),
            (
                LtiTarget::Content(CourseContent::Chapter(finnish_chapter)),
                finnish,
                "Luku",
                70.0,
            ),
            // The page is in the English version only.
            (
                LtiTarget::Content(CourseContent::Page(content.page)),
                finnish,
                "Ordinary page",
                4.0,
            ),
            (on_front_page, english, "Exercise", 3.0),
        ];
        let items = expected.map(|(target, course_id, _, _)| {
            json!({ "target": target.to_string(), "may_publish": false, "course_id": course_id })
        });
        let expected = expected.map(|(target, _, title, maximum)| PickedItem {
            target,
            title: title.to_string(),
            score_maximum: Some(maximum),
        });
        (items, expected)
    };
    let session = app.browser(fixture.teacher).await;
    let code = fixture.code(&app.store, Some(true)).await;
    let picked = json!({ "code": code, "items": items });
    let (status, body) = post(&session, "submit", picked).await;
    assert_eq!(status, StatusCode::OK);
    let submission =
        deep_linking::take_submission(&app.store, &body["code"].as_str().unwrap().into())
            .await
            .unwrap();
    assert_eq!(submission.items, expected);
}

#[actix_web::test]
async fn only_an_accepted_choice_spends_the_code() {
    let app = TestApp::new().await;
    let fixture = Fixture::create().await;
    let session = app.browser(fixture.teacher).await;
    let code = fixture.code(&app.store, Some(true)).await;
    let mut items = vec![item(fixture.unpublished, true)];
    items.resize_with(MAX_ITEMS + 1, || item(Uuid::new_v4(), true));
    let picked = json!({ "code": code, "items": items });
    let (status, _) = post(&session, "submit", picked).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(fixture.grade_sync(fixture.unpublished).await, None);

    // One fewer is allowed, so that the unknown exams are what is refused.
    items.pop();
    let picked = json!({ "code": code, "items": items });
    let (status, _) = post(&session, "submit", picked).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let picked = json!({ "code": code, "items": [item(fixture.published, false)] });
    let (_, body) = post(&session, "submit", &picked).await;
    assert_eq!(body["status"], "submitted");
    let (_, replayed) = post(&session, "submit", &picked).await;
    assert_eq!(replayed["error_code"], "launch_expired");
}

#[actix_web::test]
async fn an_item_listed_twice_is_refused_without_spending_the_code() {
    let app = TestApp::new().await;
    let fixture = Fixture::create().await;
    let session = app.browser(fixture.teacher).await;
    let code = fixture.code(&app.store, Some(true)).await;
    let twice = [
        item(fixture.unpublished, true),
        item(fixture.unpublished, true),
    ];
    let picked = json!({ "code": code, "items": twice });
    let (status, _) = post(&session, "submit", picked).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(fixture.grade_sync(fixture.unpublished).await, None);

    let picked = json!({ "code": code, "items": [item(fixture.unpublished, true)] });
    let (_, body) = post(&session, "submit", picked).await;
    assert_eq!(body["status"], "submitted");
}

#[actix_web::test]
async fn a_course_opens_until_the_choice_is_submitted() {
    let app = TestApp::new().await;
    let fixture = Fixture::create().await;
    let (theirs, not_theirs) = {
        let mut conn = IsolatedConn::init().await;
        let mut tx = conn.begin().await;
        insert_data!(tx: tx; :user, :org, course: theirs);
        insert_data!(tx: tx; :user, :org, course: not_theirs);
        for course in [theirs, not_theirs] {
            let group = models::courses::get_course(tx.as_mut(), course)
                .await
                .unwrap()
                .course_language_group_id;
            lti_course_publications::publish(tx.as_mut(), group, fixture.platform, true)
                .await
                .unwrap();
        }
        roles::insert(
            tx.as_mut(),
            fixture.teacher,
            UserRole::Teacher,
            RoleDomain::Course(theirs),
        )
        .await
        .unwrap();
        tx.commit().await;
        (theirs, not_theirs)
    };
    let session = app.browser(fixture.teacher).await;
    let first = fixture.code(&app.store, Some(true)).await;

    let request = json!({ "code": first, "course_id": theirs });
    let (status, _) = post(&app.guest(), "course", &request).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, opened) = post(&session, "course", &request).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(opened["status"], "opened");
    assert!(opened["content"]["chapters"].is_array());
    let (_, again) = post(&session, "course", &request).await;
    assert_eq!(again["status"], "opened");

    let picked = json!({ "code": first, "items": [item(fixture.published, false)] });
    let (_, body) = post(&session, "submit", picked).await;
    assert_eq!(body["status"], "submitted");
    let (_, spent) = post(&session, "course", &request).await;
    assert_eq!(spent["error_code"], "launch_expired");

    let code = fixture.code(&app.store, Some(true)).await;
    let request = json!({ "code": code, "course_id": not_theirs });
    let (status, _) = post(&session, "course", &request).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[actix_web::test]
async fn what_the_teacher_may_not_add_is_refused_and_publishes_nothing() {
    let app = TestApp::new().await;
    let fixture = Fixture::create().await;
    let session = app.browser(fixture.teacher).await;
    let first = item(fixture.unpublished, true);
    let unknown_page = json!({ "target": format!("page:{}", Uuid::new_v4()), "may_publish": true });
    for (items, expected) in [
        (
            json!([first, item(fixture.not_theirs, true)]),
            StatusCode::FORBIDDEN,
        ),
        (
            json!([first, item(fixture.elsewhere, true)]),
            StatusCode::FORBIDDEN,
        ),
        (json!([first, unknown_page]), StatusCode::NOT_FOUND),
        (
            json!([first, item(Uuid::new_v4(), true)]),
            StatusCode::NOT_FOUND,
        ),
        (json!([first, first]), StatusCode::UNPROCESSABLE_ENTITY),
        (
            json!([item(fixture.unpublished, false)]),
            StatusCode::CONFLICT,
        ),
    ] {
        let code = fixture.code(&app.store, Some(true)).await;
        let picked = json!({ "code": code, "items": items });
        let (status, _) = post(&session, "submit", picked).await;
        assert_eq!(status, expected, "{items}");
    }

    for accept_multiple in [None, Some(false)] {
        let code = fixture.code(&app.store, accept_multiple).await;
        let picked = json!({ "code": code, "items": [first, item(fixture.published, false)] });
        let (status, _) = post(&session, "submit", picked).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    }
    let code = fixture.code(&app.store, None).await;
    let unreadable = json!({ "target": "exam:1", "may_publish": true });
    let picked = json!({ "code": code, "items": [unreadable] });
    let (_, body) = post(&session, "submit", picked).await;
    assert_eq!(body["error_code"], "invalid_target");
    assert_eq!(fixture.grade_sync(fixture.unpublished).await, None);
}
