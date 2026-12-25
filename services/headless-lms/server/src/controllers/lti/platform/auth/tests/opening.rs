//! Who opens the tool of a block and of an exercise, and what the tool then gets.

use headless_lms_lti::protocol::ags::SCOPE_SCORE;
use models::course_instance_enrollments::{self, NewCourseInstanceEnrollment};
use models::test_helper::{edit_lti_tool_link_settings, make_language_version};
use models::user_chapter_locking_statuses::{self, ChapterLockingStatus};

use super::*;

const AGS: &str = "https://purl.imsglobal.org/spec/lti-ags/claim/endpoint";

/// What the exercise page shows of the tool.
fn view(scene: &Scene) -> TestRequest {
    TestRequest::get().uri(&format!(
        "/api/v0/main-frontend/lti/tool-links/exercises/{}",
        scene.exercise.exercise
    ))
}

/// Why the exercise page has no launch URL for the user, or null if it has one.
async fn obstacle(browser: &Browser, scene: &Scene) -> Value {
    let view: Value = browser.send(view(scene)).await.json();
    let reason = view["unavailable_reason"].clone();
    assert_eq!(view["launch_url"].is_string(), reason.is_null());
    reason
}

/// Teacher-set, so that nothing opens the chapter automatically.
async fn set_chapter_status(scene: &Scene, status: ChapterLockingStatus) {
    let ToolExercise {
        learner,
        course,
        exercise,
        ..
    } = scene.exercise;
    let conn = &mut connection().await;
    models::courses::edit_for_testing(conn, course, |it| it.chapter_locking_enabled = true)
        .await
        .unwrap();
    let mut conn = IsolatedConn::init().await;
    let mut tx = conn.begin().await;
    let exercise = models::exercises::get_by_id(tx.as_mut(), exercise)
        .await
        .unwrap();
    let chapter = exercise.chapter_id.unwrap();
    user_chapter_locking_statuses::set_status_by_teacher(
        tx.as_mut(),
        learner,
        chapter,
        course,
        status,
    )
    .await
    .unwrap();
    tx.commit().await;
}

#[actix_web::test]
async fn a_learner_opens_a_tool_on_a_page_and_in_an_exercise() {
    let app = TestApp::new().await;
    let scene = Scene::insert().await;
    let ToolExercise { learner, .. } = scene.exercise;
    let mut conn = IsolatedConn::init().await;
    let mut tx = conn.begin().await;
    insert_data!(tx: tx; user: _user, org: _org, course: original);
    tx.commit().await;
    let conn = &mut connection().await;
    let course = scene.exercise.course;
    models::courses::edit_for_testing(conn, course, |it| it.copied_from = Some(original))
        .await
        .unwrap();
    edit_lti_tool_registration(conn, scene.exercise.tool.id, |it| {
        it.allowed_scopes = vec![SCOPE_SCORE.to_string()];
    })
    .await;
    let browser = app.browser(learner).await;

    // Guests see the exercise's tool, too.
    let shown: Value = app.guest().send(view(&scene)).await.json();
    assert_eq!(shown["title"], "Simulation");
    let launch_url = shown["launch_url"].as_str().unwrap();
    let launch_exercise = TestRequest::get().uri(launch_url.strip_prefix(SITE).unwrap());

    let block = (scene.block, "In a block", "https://tool.example.com/item");
    let exercise = (scene.exercise.link.id, "Simulation", REDIRECT_URI);
    for (launch, (link, title, target)) in
        [(scene.launch_block(), block), (launch_exercise, exercise)]
    {
        let (_, login) = browser.send(launch).await.form();
        assert_eq!(login["target_link_uri"], target);
        assert_eq!(login["lti_storage_target"], "_parent");
        assert!(!has_launched(link, learner).await);
        let answer = browser.authorize(&login).await;
        let claims = app.claims_in(&answer.form().1);
        assert_eq!(
            claims[lti("resource_link")],
            json!({ "id": link, "title": title })
        );
        assert_eq!(claims[lti("context")]["id"], json!(scene.exercise.course));
        assert_eq!(
            claims[lti("roles")],
            json!(["http://purl.imsglobal.org/vocab/lis/v2/membership#Learner"])
        );
        // A tool in a frame has nowhere to send the learner back to.
        let presentation = &claims[lti("launch_presentation")];
        assert_eq!(presentation["document_target"], "iframe");
        assert!(presentation.get("return_url").is_none());
        let sub = scene.sub(learner).await;
        if link == scene.block {
            let custom = json!({ "who": sub, "fixed": "1", "history": original });
            assert_eq!(claims[lti("custom")], custom);
        } else {
            assert_eq!(claims[lti("custom")], json!({ "who": sub, "fixed": "1" }));
            let line_item = claims[AGS]["lineitem"].as_str().unwrap();
            assert!(line_item.ends_with(&format!("/ags/lineitems/{link}")));
        }
        assert!(has_launched(link, learner).await);
        assert!(!has_launched(link, scene.admin).await);
    }

    for launch in [scene.launch_block(), scene.exercise.launch()] {
        let signed_out = app.guest().send(launch).await;
        assert!(signed_out.body.contains("not_signed_in"));
        assert!(!signed_out.body.contains("<form"));
    }
}

#[actix_web::test]
async fn only_a_tool_in_a_window_of_its_own_gets_a_return_address() {
    let app = TestApp::new().await;
    let scene = Scene::insert().await;
    for link in [scene.block, scene.exercise.link.id] {
        edit_lti_tool_link_settings(&mut connection().await, link, |it| {
            it.opens_in_new_window = true;
        })
        .await;
    }
    let learner = app.browser(scene.exercise.learner).await;
    let (_, login) = learner.send(scene.launch_block()).await.form();
    assert!(!login.contains_key("lti_storage_target"));
    for launch in [scene.launch_block(), scene.exercise.launch()] {
        let claims = app.open_tool(&learner, launch).await;
        let presentation = &claims[lti("launch_presentation")];
        assert_eq!(presentation["document_target"], "window");
        let return_url = presentation["return_url"].as_str().unwrap();
        assert!(return_url.starts_with(&format!("{SITE}/org/")));
    }
}

#[actix_web::test]
async fn only_what_is_in_the_course_opens() {
    let app = TestApp::new().await;
    let (scene, other) = (Scene::insert().await, Scene::insert().await);
    let learner = app.browser(scene.exercise.learner).await;
    let refused = async |launch: TestRequest| {
        let answer = learner.send(launch).await;
        answer.refusal(LtiErrorCode::TargetNotFound).await;
    };
    // The block is not on these pages, and the last link does not exist.
    refused(launch_link(scene.block, other.page)).await;
    refused(launch_link(scene.block, Uuid::new_v4())).await;
    refused(launch_link(Uuid::new_v4(), scene.page)).await;
    // The other course's page holds the block too, but the link is not that course's.
    let conn = &mut connection().await;
    let content = models::pages::get_page(conn, scene.page)
        .await
        .unwrap()
        .content;
    models::pages::update_page_content(conn, other.page, &content)
        .await
        .unwrap();
    refused(launch_link(scene.block, other.page)).await;

    // The exercise's link and its page are moved to the other course.
    let (own_course, other_course) = (scene.exercise.course, other.exercise.course);
    let exercise = models::exercises::get_by_id(conn, scene.exercise.exercise)
        .await
        .unwrap();
    for is_link_moved in [true, false] {
        let move_to = async |course: Uuid| {
            let conn = &mut connection().await;
            if is_link_moved {
                let link = scene.exercise.link.id;
                lti_tool_resource_links::edit_for_testing(conn, link, |it| it.course_id = course)
                    .await
            } else {
                models::pages::edit_for_testing(conn, exercise.page_id, |it| {
                    it.url_path = format!("/{}", it.id);
                    it.course_id = Some(course);
                })
                .await
            }
            .unwrap();
        };
        let (_, login) = learner.send(scene.exercise.launch()).await.form();
        move_to(other_course).await;
        refused(auth_request(&auth_parameters(&login))).await;
        refused(scene.exercise.launch()).await;
        move_to(own_course).await;
    }
    for link in [scene.block, scene.exercise.link.id] {
        assert!(!has_launched(link, scene.exercise.learner).await);
    }
}

/// Each change comes between the two steps, and also stops a new launch.
#[actix_web::test]
async fn a_change_between_the_steps_stops_the_launch() {
    use LtiToolChange::*;
    type ChangeOf = fn(&ToolExercise) -> LtiToolChange;
    let app = TestApp::new().await;
    let not_found = LtiErrorCode::TargetNotFound;
    // With what the exercise page then says, if there is something to show.
    let changes: [(ChangeOf, _, _); 11] = [
        (|it| MakeCourseDraft(it.course), not_found, None),
        (|it| DeleteCourse(it.course), not_found, None),
        (|it| HidePagesOfCourse(it.course), not_found, None),
        (|it| DeletePagesOfCourse(it.course), not_found, None),
        (|it| CloseChaptersOfCourse(it.course), not_found, None),
        (|it| DeleteLinksOfCourse(it.course), not_found, None),
        (|it| DeleteExercise(it.exercise), not_found, None),
        (|it| StopUsingToolInExercise(it.exercise), not_found, None),
        (
            |it| LeaveCourse {
                user: it.learner,
                course: it.course,
            },
            not_found,
            Some("not_in_course"),
        ),
        (
            |it| WithdrawTool(it.tool.id),
            LtiErrorCode::ToolNotAvailable,
            Some("tool_not_available"),
        ),
        (
            |it| DeactivateTool(it.tool.id),
            LtiErrorCode::RegistrationInactive,
            Some("tool_not_available"),
        ),
    ];
    for (change_of, code, reason) in changes {
        let scene = Scene::insert().await;
        let change = change_of(&scene.exercise);
        let learner = scene.exercise.learner;
        let browser = app.browser(learner).await;
        let block = browser.send(scene.launch_block()).await.form().1;
        let in_exercise = browser.send(scene.exercise.launch()).await.form().1;
        let mut requests = vec![
            auth_request(&auth_parameters(&in_exercise)),
            scene.exercise.launch(),
        ];
        let is_about_exercise = matches!(
            change,
            DeleteExercise(_) | StopUsingToolInExercise(_) | LeaveCourse { .. }
        );
        if !is_about_exercise {
            requests.push(auth_request(&auth_parameters(&block)));
            requests.push(scene.launch_block());
        }
        commit_change(change).await;
        for request in requests {
            let row = browser.send(request).await.refusal(code).await;
            assert_eq!(row.user_id, Some(learner), "{change:?}");
        }
        for link in [scene.block, scene.exercise.link.id] {
            assert!(!has_launched(link, learner).await, "{change:?}");
        }

        let answer = browser.send(view(&scene)).await;
        let Some(reason) = reason else {
            assert_eq!(answer.status, StatusCode::NOT_FOUND, "{change:?}");
            continue;
        };
        let shown: Value = answer.json();
        assert!(shown["launch_url"].is_null(), "{change:?}");
        assert_eq!(shown["unavailable_reason"], reason, "{change:?}");
    }
}

#[actix_web::test]
async fn a_tool_in_a_lock_chapter_block_opens_only_after_the_chapter_is_locked() {
    let app = TestApp::new().await;
    let scene = Scene::insert().await;
    let learner = app.browser(scene.exercise.learner).await;
    let conn = &mut connection().await;
    let page = models::pages::get_page(conn, scene.page).await.unwrap();
    let content = json!([{
        "clientId": page.id,
        "name": "moocfi/lock-chapter",
        "isValid": true,
        "attributes": {},
        "innerBlocks": page.content,
    }]);
    models::pages::update_page_content(conn, page.id, &content)
        .await
        .unwrap();
    set_chapter_status(&scene, ChapterLockingStatus::Unlocked).await;
    let refused = learner.send(scene.launch_block()).await;
    refused.refusal(LtiErrorCode::TargetNotFound).await;
    set_chapter_status(&scene, ChapterLockingStatus::CompletedAndLocked).await;
    app.open_tool(&learner, scene.launch_block()).await;
}

#[actix_web::test]
async fn staff_open_the_tool_without_taking_the_course_and_on_a_hidden_page() {
    let app = TestApp::new().await;
    let scene = Scene::insert().await;
    commit_change(LtiToolChange::HidePagesOfCourse(scene.exercise.course)).await;
    let admin = app.browser(scene.admin).await;
    app.open_tool(&admin, scene.exercise.launch()).await;
}

#[actix_web::test]
async fn a_learner_of_another_language_version_does_not_open_the_tool() {
    let app = TestApp::new().await;
    let scene = Scene::insert().await;
    let learner = app.browser(scene.exercise.learner).await;
    let (_, login) = learner.send(scene.exercise.launch()).await.form();

    let mut conn = IsolatedConn::init().await;
    let mut tx = conn.begin().await;
    insert_data!(tx: tx; user: _user, org: _org, course: translation, instance: instance);
    let enrollment = NewCourseInstanceEnrollment {
        user_id: scene.exercise.learner,
        course_id: translation,
        course_instance_id: instance.id,
    };
    make_language_version(tx.as_mut(), scene.exercise.course, translation, "fi").await;
    course_instance_enrollments::insert_enrollment_and_set_as_current(tx.as_mut(), enrollment)
        .await
        .unwrap();
    tx.commit().await;

    for request in [
        auth_request(&auth_parameters(&login)),
        scene.exercise.launch(),
    ] {
        let refused = learner.send(request).await;
        refused.refusal(LtiErrorCode::TargetNotFound).await;
    }
    assert_eq!(obstacle(&learner, &scene).await, "not_in_course");
}

#[actix_web::test]
async fn a_passed_deadline_and_a_finished_chapter_do_not_stop_the_launch() {
    let app = TestApp::new().await;
    let scene = Scene::insert().await;
    commit_change(LtiToolChange::EndExercise(scene.exercise.exercise)).await;
    set_chapter_status(&scene, ChapterLockingStatus::CompletedAndLocked).await;
    let learner = app.browser(scene.exercise.learner).await;
    assert_eq!(obstacle(&learner, &scene).await, Value::Null);
    app.open_tool(&learner, scene.exercise.launch()).await;
}

#[actix_web::test]
async fn a_chapter_not_unlocked_yet_opens_only_for_editors_and_after_an_earlier_launch() {
    let app = TestApp::new().await;
    let scene = Scene::insert().await;
    let launch = || scene.exercise.launch();
    let learner = app.browser(scene.exercise.learner).await;
    let editor = app.browser(scene.admin).await;

    set_chapter_status(&scene, ChapterLockingStatus::Unlocked).await;
    let (_, login) = learner.send(launch()).await.form();
    set_chapter_status(&scene, ChapterLockingStatus::NotUnlockedYet).await;
    for request in [auth_request(&auth_parameters(&login)), launch()] {
        let refused = learner.send(request).await;
        refused.refusal(LtiErrorCode::TargetNotFound).await;
    }
    assert_eq!(obstacle(&learner, &scene).await, "chapter_not_unlocked");
    assert_eq!(obstacle(&editor, &scene).await, Value::Null);
    editor.send(launch()).await.form();

    set_chapter_status(&scene, ChapterLockingStatus::Unlocked).await;
    app.open_tool(&learner, launch()).await;
    set_chapter_status(&scene, ChapterLockingStatus::NotUnlockedYet).await;
    assert_eq!(obstacle(&learner, &scene).await, Value::Null);
    app.open_tool(&learner, launch()).await;
}
