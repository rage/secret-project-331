use std::ops::Deref;

use actix_web::http::Method;
use actix_web::test::TestRequest;
use actix_web::{App, test};
use chrono::Duration;
use futures_util::future::join_all;
use headless_lms_lti::platform::{token, urls};
use headless_lms_lti::protocol::ags::scores_url;
use models::exercises::{self, Exercise};
use models::lti::lti_tool_deployments::{self, LtiToolDeploymentScope};
use models::lti::lti_tool_registrations::{self, NewLtiToolRegistration};
use models::lti::lti_tool_resource_link_users::{self, LtiToolResourceLinkUser};
use models::lti::lti_tool_resource_links::{self, LtiToolPlacement, NewLtiToolResourceLink};
use models::lti::{LtiRegistrationState, lti_tool_score_log_entries, lti_tool_user_ids};
use models::teacher_grading_decisions::{self, TeacherDecisionType};
use models::test_helper::{
    exercise_points, insert_lti_tool_exercise_link, use_lti_tool_in_exercise,
};
use models::user_exercise_states;
use secrecy::ExposeSecret;
use serde_json::{Value, json};

use super::*;
use crate::programs::seed::seed_helpers::enroll;
use crate::test_helper::lti::*;
use crate::test_helper::*;

const ALL_SCOPES: [&str; 2] = [SCOPE_LINE_ITEM_READONLY, SCOPE_SCORE];

fn with_all_scopes() -> NewLtiToolRegistration {
    NewLtiToolRegistration {
        allowed_scopes: ALL_SCOPES.map(str::to_string).into(),
        ..a_tool()
    }
}

/// An exercise worth 10 points whose tool the learner has launched.
struct Scene {
    exercise: ToolExercise,
    /// The tool's id for the learner.
    sub: String,
    /// Has every scope.
    token: String,
}

impl Deref for Scene {
    type Target = ToolExercise;

    fn deref(&self) -> &ToolExercise {
        &self.exercise
    }
}

impl Scene {
    async fn insert() -> Self {
        let exercise = ToolExercise::insert_with(with_all_scopes()).await;
        exercises::edit_for_testing(&mut connection().await, exercise.exercise, |it| {
            it.score_maximum = 10;
            it.teacher_reviews_answer_after_locking = false;
        })
        .await
        .unwrap();
        let mut conn = IsolatedConn::init().await;
        let mut tx = conn.begin().await;
        let scene = Self {
            sub: launched(
                tx.as_mut(),
                exercise.link.id,
                exercise.tool.id,
                exercise.learner,
            )
            .await,
            token: issue(tx.as_mut(), exercise.tool.id, &ALL_SCOPES).await,
            exercise,
        };
        tx.commit().await;
        scene
    }

    fn url(&self) -> String {
        urls::ags_lineitem(&init_app_conf().unwrap(), self.link.id)
    }

    fn container_url(&self) -> String {
        urls::ags_lineitems(&init_app_conf().unwrap(), self.course)
    }

    fn post(&self, score: &Value) -> TestRequest {
        call(Method::POST, &scores_url(&self.url()), &self.token).set_payload(score.to_string())
    }

    /// The learner's points in the exercise.
    async fn points(&self) -> Option<f32> {
        exercise_points(
            &mut connection().await,
            self.learner,
            self.exercise.exercise,
        )
        .await
    }

    async fn launches(&self) -> LtiToolResourceLinkUser {
        lti_tool_resource_link_users::get(&mut connection().await, self.link.id, self.learner)
            .await
            .unwrap()
            .unwrap()
    }

    /// The time of the learner's last score.
    async fn stored(&self) -> Option<DateTime<Utc>> {
        self.launches().await.last_score_at
    }

    async fn logged(&self) -> Vec<(String, i32)> {
        let conn = &mut connection().await;
        let page =
            lti_tool_score_log_entries::get_page(conn, self.course, self.link.id, 100, 0).await;
        let mut logged: Vec<_> = page
            .unwrap()
            .unwrap()
            .into_iter()
            .map(|row| (row.outcome, row.times_received))
            .collect();
        logged.sort();
        logged
    }
}

/// Records a launch. Returns the tool's id for the user.
async fn launched(conn: &mut PgConnection, link: Uuid, tool: Uuid, user: Uuid) -> String {
    lti_tool_resource_link_users::record(conn, link, user)
        .await
        .unwrap();
    let sub = lti_tool_user_ids::sub_for(conn, tool, user).await.unwrap();
    sub.expose_secret().to_string()
}

async fn issue(conn: &mut PgConnection, tool: Uuid, scopes: &[&str]) -> String {
    let app_conf = init_app_conf().unwrap();
    let hmac_key = &app_conf.oauth_server_configuration.oauth_token_hmac_key;
    let scopes: Vec<String> = scopes.iter().map(|scope| scope.to_string()).collect();
    let token = token::issue(conn, tool, &scopes, hmac_key).await.unwrap();
    token.expose_secret().to_string()
}

/// Another tool, available everywhere.
async fn insert_other_tool(conn: &mut PgConnection) -> Uuid {
    let id = Uuid::new_v4().to_string();
    let policy = PKeyPolicy::Generate;
    let tool = lti_tool_registrations::insert(
        conn,
        policy,
        &id,
        LtiRegistrationState::Active,
        &with_all_scopes(),
    )
    .await
    .unwrap()
    .id;
    let policy = PKeyPolicy::Generate;
    lti_tool_deployments::insert(conn, policy, tool, LtiToolDeploymentScope::Global)
        .await
        .unwrap();
    tool
}

/// A URL as `platform::urls` or a `Link` header gives it.
fn call(method: Method, url: &str, token: &str) -> TestRequest {
    TestRequest::default()
        .method(method)
        .uri(url)
        .insert_header((header::AUTHORIZATION, format!("Bearer {token}")))
}

async fn get(browser: &Browser, url: &str, token: &str) -> Answer {
    browser.send(call(Method::GET, url, token)).await
}

fn next_page(answer: &Answer) -> Option<String> {
    let link = answer.headers.get(header::LINK)?.to_str().unwrap();
    let target = link.strip_prefix('<')?.strip_suffix(">; rel=\"next\"");
    Some(target.unwrap().to_string())
}

fn media_type(answer: &Answer) -> &str {
    let value = answer.headers.get(header::CONTENT_TYPE).unwrap();
    value.to_str().unwrap()
}

fn score(sub: &str, given: f64, timestamp: DateTime<Utc>) -> Value {
    json!({
        "userId": sub,
        "scoreGiven": given,
        "scoreMaximum": 100,
        "activityProgress": "Completed",
        "gradingProgress": "FullyGraded",
        "timestamp": timestamp.to_rfc3339(),
        "comment": "From the tool",
    })
}

/// Ten minutes ago in whole microseconds, as the database keeps times.
fn start() -> DateTime<Utc> {
    let now = DateTime::from_timestamp_micros(Utc::now().timestamp_micros()).unwrap();
    now - Duration::minutes(10)
}

#[actix_web::test]
async fn the_newest_score_counts() {
    let app = TestApp::new().await;
    let scene = Scene::insert().await;
    let tool = app.guest();
    let send = async |message: &Value| {
        let answer = tool.send(scene.post(message)).await;
        assert_eq!((answer.status.as_u16(), answer.body.as_str()), (204, ""));
    };
    let start = start();
    let at = |minutes| start + Duration::minutes(minutes);
    for (given, minutes, expected) in [
        (50.0, 5, 5.0),
        // The same time again, and an older one.
        (80.0, 5, 5.0),
        (90.0, 4, 5.0),
        // A lower score replaces a higher one.
        (25.0, 6, 2.5),
    ] {
        send(&score(&scene.sub, given, at(minutes))).await;
        assert_eq!(scene.points().await, Some(expected));
    }

    // Unfinished grading changes nothing.
    let mut pending = score(&scene.sub, 100.0, at(7));
    pending["gradingProgress"] = json!("Pending");
    send(&pending).await;
    assert_eq!(scene.points().await, Some(2.5));
    assert_eq!(scene.stored().await, Some(at(6)));
    let dropped = |outcome: &str, times| (outcome.to_string(), times);
    let before = [dropped("not_final", 1), dropped("not_newer", 2)];
    assert_eq!(scene.logged().await, before);

    // A final score of the same time counts.
    send(&score(&scene.sub, 40.0, at(7))).await;
    assert_eq!(scene.points().await, Some(4.0));

    let mut cleared = score(&scene.sub, 0.0, at(8));
    cleared["scoreGiven"] = Value::Null;
    send(&cleared).await;
    assert_eq!(scene.points().await, None);
    let after = [dropped("cleared", 1), dropped("not_newer", 2)];
    assert_eq!(scene.logged().await, after);

    // Neither a comment with a NUL, nanoseconds nor points as text stop a score.
    let mut odd = score(&scene.sub, 0.0, start);
    odd["scoreGiven"] = json!("85.00000");
    odd["comment"] = json!("a\0b");
    odd["timestamp"] = json!(at(9).format("%Y-%m-%dT%H:%M:%S%.6f789Z").to_string());
    for _ in 0..2 {
        send(&odd).await;
    }
    assert_eq!(scene.stored().await, Some(at(9)));
    assert_eq!(scene.points().await, Some(8.5));
}

#[actix_web::test]
async fn a_teachers_points_win_and_the_raw_score_is_kept() {
    let app = TestApp::new().await;
    let scene = Scene::insert().await;
    let tool = app.guest();
    let start = start();
    let first = tool.send(scene.post(&score(&scene.sub, 50.0, start))).await;
    assert_eq!(first.status, StatusCode::NO_CONTENT);

    let mut conn = IsolatedConn::init().await;
    let mut tx = conn.begin().await;
    let exercise = exercises::get_by_id(tx.as_mut(), scene.exercise.exercise)
        .await
        .unwrap();
    let state =
        user_exercise_states::get_users_current_by_exercise(tx.as_mut(), scene.learner, &exercise)
            .await
            .unwrap()
            .id;
    teacher_grading_decisions::add_teacher_grading_decision(
        tx.as_mut(),
        state,
        TeacherDecisionType::CustomPoints,
        8.0,
        None,
        Some("Only for the learner".to_string()),
        false,
    )
    .await
    .unwrap();
    user_exercise_states::recalculate_by_id_and_exercise_id(tx.as_mut(), state, exercise.id)
        .await
        .unwrap();
    tx.commit().await;

    for minutes in [1, 2] {
        let timestamp = start + Duration::minutes(minutes);
        let message = score(&scene.sub, 100.0, timestamp);
        let answer = tool.send(scene.post(&message)).await;
        // The tool is not told.
        assert_eq!((answer.status.as_u16(), answer.body.as_str()), (204, ""));
        assert_eq!(scene.stored().await, Some(timestamp));
    }
    assert_eq!(scene.points().await, Some(8.0));
    let logged = [("overridden_by_teacher".to_string(), 2)];
    assert_eq!(scene.logged().await, logged);
}

#[actix_web::test]
async fn a_refused_score_can_be_sent_again_and_is_logged_once() {
    let app = TestApp::new().await;
    let scene = Scene::insert().await;
    let tool = app.guest();
    let send = async |sub: &str, given, timestamp| {
        tool.send(scene.post(&score(sub, given, timestamp))).await
    };
    let first = start();
    let at = |minutes| first + Duration::minutes(minutes);
    assert_eq!(send(&scene.sub, 50.0, first).await.status, 204);
    let unknown = send("nobody", 50.0, at(1)).await;
    assert_eq!(unknown.status, 404);

    // One change for each answer. The crate's tests have the rest.
    enum Change {
        ForgetLaunches,
        DeleteExercise,
        EndExercise,
    }
    let launches = scene.launches().await.id;
    let exercise = scene.exercise.exercise;
    for (change, status, outcome) in [
        (Change::ForgetLaunches, 404, "not_launched"),
        (Change::DeleteExercise, 404, "not_found"),
        (Change::EndExercise, 403, "deadline_passed"),
    ] {
        let set = async |is_changed: bool| {
            let conn = &mut connection().await;
            let deleted_at = is_changed.then(Utc::now);
            match change {
                Change::ForgetLaunches => {
                    let edit = |it: &mut LtiToolResourceLinkUser| it.deleted_at = deleted_at;
                    lti_tool_resource_link_users::edit_for_testing(conn, launches, edit).await
                }
                Change::DeleteExercise => {
                    let edit = |it: &mut Exercise| it.deleted_at = deleted_at;
                    exercises::edit_for_testing(conn, exercise, edit).await
                }
                Change::EndExercise => {
                    let deadline = is_changed.then(|| Utc::now() - Duration::days(1));
                    exercises::set_deadline(conn, exercise, deadline).await
                }
            }
            .unwrap();
        };
        set(true).await;
        for minutes in [1, 2] {
            let answer = send(&scene.sub, 100.0, at(minutes)).await;
            assert_eq!(answer.status, status, "{outcome}: {}", answer.body);
            if status == 404 {
                assert_eq!(answer.body, unknown.body, "{outcome}");
            }
        }
        set(false).await;
        assert_eq!(scene.stored().await, Some(first), "{outcome}");
        let entries = scene.logged().await;
        assert!(entries.contains(&(outcome.to_string(), 2)), "{entries:?}");
    }

    // The exercise was deleted and restored above: its old messages still do not count.
    assert_eq!(send(&scene.sub, 10.0, first).await.status, 204);
    assert_eq!(scene.points().await, Some(5.0));
    assert_eq!(send(&scene.sub, 100.0, at(1)).await.status, 204);
    assert_eq!(scene.points().await, Some(10.0));
}

#[actix_web::test]
async fn malformed_messages_are_refused_for_good() {
    let app = TestApp::new().await;
    let scene = Scene::insert().await;
    let tool = app.guest();
    let good = score(&scene.sub, 50.0, start());
    let with = |field: &str, value: Value| {
        let mut message = good.clone();
        message[field] = value;
        message
    };
    let ahead = |minutes| json!((Utc::now() + Duration::minutes(minutes)).to_rfc3339());
    let ancient = json!("0001-01-01T00:00:00Z");
    let long = json!("a".repeat(MAX_SCORE_BYTES));
    let mut unknown_and_ahead = with("timestamp", ahead(6));
    unknown_and_ahead["userId"] = json!("nobody");
    for (name, message, status) in [
        ("not an object", json!([]), 400),
        ("no timestamp", with("timestamp", Value::Null), 400),
        ("too far ahead", with("timestamp", ahead(6)), 400),
        ("ancient", with("timestamp", ancient), 400),
        ("progress", with("gradingProgress", json!("Done")), 400),
        ("no maximum", with("scoreMaximum", Value::Null), 400),
        ("too large", with("comment", long), 413),
        ("NUL in the id", with("userId", json!("a\0")), 404),
        ("long id", with("userId", json!("a".repeat(256))), 400),
    ] {
        let answer = tool.send(scene.post(&message)).await;
        assert_eq!(answer.status, status, "{name}: {}", answer.body);
    }
    assert_eq!(scene.stored().await, None);
    let expected = [
        ("invalid_score", 1),
        ("invalid_timestamp", 2),
        ("unknown_learner", 1),
        ("unreadable", 5),
    ];
    assert_eq!(
        scene.logged().await,
        expected.map(|(name, times)| (name.to_string(), times))
    );
    // The same answer for a learner who does not exist.
    let answer = tool.send(scene.post(&unknown_and_ahead)).await;
    assert_eq!(answer.status, 400);

    let slightly_ahead = with("timestamp", ahead(4));
    let answer = tool.send(scene.post(&slightly_ahead)).await;
    assert_eq!(answer.status, 204);
}

#[actix_web::test]
async fn every_service_needs_its_scope_and_an_own_line_item() {
    let app = TestApp::new().await;
    let scene = Scene::insert().await;
    let mut conn = IsolatedConn::init().await;
    let mut tx = conn.begin().await;
    insert_data!(tx: tx; user: not_launched);
    let not_launched = lti_tool_user_ids::sub_for(tx.as_mut(), scene.tool.id, not_launched)
        .await
        .unwrap();
    let other_tool = insert_other_tool(tx.as_mut()).await;
    let foreign = issue(tx.as_mut(), other_tool, &ALL_SCOPES).await;
    let only_scores = issue(tx.as_mut(), scene.tool.id, &[SCOPE_SCORE]).await;
    let only_reads = issue(tx.as_mut(), scene.tool.id, &[SCOPE_LINE_ITEM_READONLY]).await;
    // The tool's link of a block has no line item.
    let block = lti_tool_resource_links::insert(
        tx.as_mut(),
        PKeyPolicy::Generate,
        &NewLtiToolResourceLink {
            lti_tool_registration_id: scene.tool.id,
            course_id: scene.course,
            placement: LtiToolPlacement::Block,
            exercise_id: None,
            title: "Tool".to_string(),
            description: None,
            target_link_uri: None,
            custom_parameters: Default::default(),
            opens_in_new_window: false,
        },
    )
    .await
    .unwrap()
    .id;
    launched(tx.as_mut(), block, scene.tool.id, scene.learner).await;
    insert_page_with_lti_tool_block(tx.as_mut(), scene.course, block).await;
    tx.commit().await;

    let app_conf = init_app_conf().unwrap();
    let tool = app.guest();
    let item = |id| urls::ags_lineitem(&app_conf, id);
    let scores = |id| scores_url(&item(id));
    let body = score(&scene.sub, 50.0, start()).to_string();
    let mut not_found = Vec::new();
    for (method, own, not_own, wrong_scope, status) in [
        (
            Method::GET,
            scene.container_url(),
            vec![urls::ags_lineitems(&app_conf, Uuid::new_v4())],
            &only_scores,
            200,
        ),
        (
            Method::GET,
            scene.url(),
            vec![item(Uuid::new_v4()), item(block)],
            &only_scores,
            200,
        ),
        (
            Method::POST,
            scores(scene.link.id),
            vec![scores(Uuid::new_v4()), scores(block)],
            &only_reads,
            204,
        ),
    ] {
        let send = async |url: &str, token: &str| {
            let request = call(method.clone(), url, token).set_payload(body.clone());
            tool.send(request).await
        };
        assert_eq!(send(&own, &scene.token).await.status, status, "{own}");
        assert_eq!(send(&own, "x").await.status, 401, "{own}");
        assert_eq!(send(&own, wrong_scope).await.status, 403, "{own}");
        let malformed = own
            .replace(&scene.course.to_string(), "x")
            .replace(&scene.link.id.to_string(), "x");
        let mut refused = vec![send(&own, &foreign).await];
        for url in not_own.iter().chain([&malformed]) {
            refused.push(send(url, &scene.token).await);
        }
        for answer in refused {
            assert_eq!(answer.status, 404, "{own}");
            not_found.push(answer.body);
        }
    }

    // A withdrawn tool sees nothing, though its token still works.
    commit_change(LtiToolChange::WithdrawTool(scene.tool.id)).await;
    for url in [scene.container_url(), scene.url()] {
        let answer = get(&tool, &url, &scene.token).await;
        assert_eq!(answer.status, 404, "{url}");
        not_found.push(answer.body);
    }
    let refused = tool
        .send(scene.post(&score(&scene.sub, 60.0, Utc::now())))
        .await;
    assert_eq!(refused.status, 403);
    // Must not tell the tool which of its ids belong to somebody.
    for sub in [not_launched.expose_secret(), "nobody"] {
        let answer = tool.send(scene.post(&score(sub, 50.0, start()))).await;
        assert_eq!(answer.status, 404);
        not_found.push(answer.body);
    }
    assert!(not_found.windows(2).all(|pair| pair[0] == pair[1]));
}

#[actix_web::test]
async fn line_items_are_listed_filtered_and_read_only() {
    let app = TestApp::new().await;
    let scene = Scene::insert().await;
    let tool = app.guest();
    let container = scene.container_url();
    let link = scene.link.id;
    let conn = &mut connection().await;
    exercises::edit_for_testing(conn, scene.exercise.exercise, |it| {
        it.name = "Lab".to_string();
    })
    .await
    .unwrap();

    let item = get(&tool, &scene.url(), &scene.token).await;
    assert_eq!(media_type(&item), LINE_ITEM_MEDIA_TYPE);
    let item: Value = item.json();
    assert_eq!(
        item,
        json!({
            "id": scene.url(),
            "label": "Lab",
            "scoreMaximum": 10.0,
            "resourceLinkId": link,
        })
    );
    for (query, expected) in [
        (String::new(), 1),
        (format!("?resource_link_id={link}&limit=1"), 1),
        (format!("?resource_link_id={}", scene.course), 0),
        ("?resource_id=t".to_string(), 0),
        (format!("?tag=t&resource_link_id={link}"), 0),
    ] {
        let list = get(&tool, &format!("{container}{query}"), &scene.token).await;
        assert_eq!(media_type(&list), LINE_ITEM_CONTAINER_MEDIA_TYPE);
        assert_eq!(next_page(&list), None);
        let expected = vec![item.clone(); expected];
        assert_eq!(list.json::<Value>(), json!(expected), "{query}");
    }
    for query in ["limit=x", "after=x"] {
        let refused = get(&tool, &format!("{container}?{query}"), &scene.token).await;
        assert_eq!(refused.status, 400, "{query}");
    }

    for (method, url) in [
        (Method::POST, &container),
        (Method::PUT, &scene.url()),
        (Method::DELETE, &scene.url()),
    ] {
        let send = async |token: &str| {
            let request = call(method.clone(), url, token).set_payload(item.to_string());
            tool.send(request).await
        };
        let refused = send(&scene.token).await;
        assert_eq!(refused.status, 405, "{method}");
        assert_eq!(refused.headers.get(header::ALLOW).unwrap(), "GET");
        assert_eq!(send("x").await.status, 401);
    }

    // The column follows the exercise. One without a name takes the link's title.
    exercises::edit_for_testing(conn, scene.exercise.exercise, |it| {
        it.name = " ".to_string();
        it.score_maximum = 0;
    })
    .await
    .unwrap();
    let item: Value = get(&tool, &scene.url(), &scene.token).await.json();
    assert_eq!(item["id"], json!(scene.url()));
    assert_eq!(item["label"], json!(scene.link.title));
    assert_eq!(item["scoreMaximum"], 1.0);
}

#[actix_web::test]
async fn a_line_item_is_listed_only_if_its_own_link_gives_access() {
    let app = TestApp::new().await;
    let scene = Scene::insert().await;
    let mut conn = IsolatedConn::init().await;
    let mut tx = conn.begin().await;
    let first = exercises::get_by_id(tx.as_mut(), scene.exercise.exercise)
        .await
        .unwrap();
    let exercise = exercises::insert(
        tx.as_mut(),
        PKeyPolicy::Generate,
        scene.course,
        "",
        first.page_id,
        first.chapter_id.unwrap(),
        1,
    )
    .await
    .unwrap();
    use_lti_tool_in_exercise(tx.as_mut(), exercise).await;
    let link =
        insert_lti_tool_exercise_link(tx.as_mut(), scene.tool.id, scene.course, Some(exercise))
            .await
            .id;
    tx.commit().await;

    let tool = app.guest();
    let url = format!("{}?limit=1", scene.container_url());
    let first_page = get(&tool, &url, &scene.token).await;
    let next = next_page(&first_page).expect("a page for the other line item");
    let second_page = get(&tool, &next, &scene.token).await;
    assert_eq!(next_page(&second_page), None);
    let mut listed = [first_page, second_page].map(|page| {
        let items: Value = page.json();
        items[0]["resourceLinkId"].as_str().unwrap().to_string()
    });
    listed.sort();
    let mut both = [scene.link.id, link].map(|link| link.to_string());
    both.sort();
    assert_eq!(listed, both);

    commit_change(LtiToolChange::DeleteExercise(exercise)).await;
    let list = get(&tool, &url, &scene.token).await;
    assert_eq!(next_page(&list), None);
    let own: Value = get(&tool, &scene.url(), &scene.token).await.json();
    assert_eq!(list.json::<Value>(), json!([own]));
}

#[actix_web::test]
async fn the_first_tools_scores_do_not_hold_back_those_of_the_next() {
    let app = TestApp::new().await;
    let scene = Scene::insert().await;
    let tool = app.guest();
    let time = start();
    let first = tool.send(scene.post(&score(&scene.sub, 50.0, time))).await;
    assert_eq!(first.status, 204);

    let mut conn = IsolatedConn::init().await;
    let mut tx = conn.begin().await;
    let next_tool = insert_other_tool(tx.as_mut()).await;
    let link = insert_lti_tool_exercise_link(tx.as_mut(), next_tool, scene.course, None)
        .await
        .id;
    let exercise = exercises::get_by_id(tx.as_mut(), scene.exercise.exercise)
        .await
        .unwrap();
    lti_tool_resource_links::attach_exercise(tx.as_mut(), link, Some(scene.link.id), &exercise)
        .await
        .unwrap();
    let sub = launched(tx.as_mut(), link, next_tool, scene.learner).await;
    let token = issue(tx.as_mut(), next_tool, &ALL_SCOPES).await;
    tx.commit().await;

    // Older than the first tool's score.
    let own = score(&sub, 80.0, time - Duration::minutes(1));
    let url = scores_url(&urls::ags_lineitem(&init_app_conf().unwrap(), link));
    let request = call(Method::POST, &url, &token).set_payload(own.to_string());
    assert_eq!(tool.send(request).await.status, 204);
    assert_eq!(scene.points().await, Some(8.0));
}

#[actix_web::test]
async fn the_newest_of_simultaneous_scores_stays() {
    let app = TestApp::new().await;
    let scene = Scene::insert().await;
    let tool = app.guest();
    let start = start();
    let answers = join_all([4, 7, 2, 9, 3, 8, 6, 5].map(|n| {
        let timestamp = start + Duration::minutes(n.into());
        let message = score(&scene.sub, f64::from(n) * 10.0, timestamp);
        tool.send(scene.post(&message))
    }))
    .await;
    assert!(answers.iter().all(|answer| answer.status == 204));
    let newest = start + Duration::minutes(9);
    assert_eq!(scene.stored().await, Some(newest));
    assert_eq!(scene.points().await, Some(9.0));
}

#[actix_web::test]
async fn limits_are_per_tool_and_per_learner() {
    let scene = Scene::insert().await;
    let mut conn = IsolatedConn::init().await;
    let mut tx = conn.begin().await;
    insert_data!(tx: tx; user: other);
    insert_data!(tx: tx; user: third);
    let mut subs = Vec::new();
    let instance =
        models::course_instances::get_course_instances_for_course(tx.as_mut(), scene.course)
            .await
            .unwrap()
            .remove(0);
    for user in [other, third] {
        enroll(tx.as_mut(), user, scene.course, instance.id)
            .await
            .unwrap();
        subs.push(launched(tx.as_mut(), scene.link.id, scene.tool.id, user).await);
    }
    let other_tool = insert_other_tool(tx.as_mut()).await;
    let foreign = issue(tx.as_mut(), other_tool, &ALL_SCOPES).await;
    tx.commit().await;

    let per_hour = |quota| {
        EndpointLimiters::from_config(&RateLimitConfig {
            per_hour: Some(quota),
            ..Default::default()
        })
    };
    let limits = web::Data::new(AgsLimits {
        scores: per_hour(3),
        reads: per_hour(1),
        learner_scores: per_hour(1),
    });
    let pool = PgPool::connect(&isolated_database_url().await)
        .await
        .unwrap();
    let app = test::init_service(
        App::new()
            .app_data(web::Data::new(pool))
            .app_data(web::Data::new(init_app_conf().unwrap()))
            .service(web::scope("/api/v0/lti/platform").configure(|cfg| add_routes(cfg, limits))),
    )
    .await;
    let send = async |request: TestRequest, expected: u16| {
        let response = test::call_service(&app, request.to_request()).await;
        assert_eq!(response.status(), expected);
        let retry_after = response.headers().contains_key(header::RETRY_AFTER);
        assert_eq!(retry_after, expected == 429);
    };
    for (token, sub, expected) in [
        // Another tool does not use up the learner's quota.
        (&foreign, &scene.sub, 404),
        (&scene.token, &scene.sub, 204),
        (&scene.token, &scene.sub, 429),
        (&scene.token, &subs[0], 204),
        (&scene.token, &subs[1], 429),
    ] {
        let request = call(Method::POST, &scores_url(&scene.url()), token);
        let body = score(sub, 50.0, start()).to_string();
        send(request.set_payload(body), expected).await;
    }
    // Not a refusal of the score, so not in the log.
    assert_eq!(scene.logged().await, []);
    // The reads have a quota of their own.
    for expected in [200, 429] {
        let request = call(Method::GET, &scene.url(), &scene.token);
        send(request, expected).await;
    }
}
