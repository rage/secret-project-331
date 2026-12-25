use actix_web::http::StatusCode;
use actix_web::test::TestRequest;
use headless_lms_models::test_helper::{
    backend_pid, insert_lti_platform_registration, insert_lti_platform_resource_link,
    insert_lti_test_exam, run_until_blocked, take_lti_link_score_changes,
};
use models::lti::{LtiRegistrationState, lti_platform_registrations};
use models::roles::{self, RoleDomain, UserRole};
use serde_json::{Value, json};

use super::*;
use crate::test_helper::lti::TestApp;
use crate::test_helper::*;

struct Fixture {
    exam: Uuid,
    platform: Uuid,
    inactive_platform: Uuid,
    teacher: Uuid,
    assistant: Uuid,
    reviewer: Uuid,
    student: Uuid,
}

impl Fixture {
    async fn create() -> Self {
        let mut conn = IsolatedConn::init().await;
        let mut tx = conn.begin().await;
        insert_data!(tx: tx; user: teacher);
        insert_data!(tx: tx; user: reviewer);
        insert_data!(tx: tx; user: student);
        insert_data!(tx: tx; user: assistant, :org);
        let exam = insert_lti_test_exam(tx.as_mut(), org).await;
        for (user, role) in [
            (teacher, UserRole::Teacher),
            (assistant, UserRole::Assistant),
            (reviewer, UserRole::Reviewer),
        ] {
            roles::insert(tx.as_mut(), user, role, RoleDomain::Exam(exam))
                .await
                .unwrap();
        }
        let platform = insert_lti_platform_registration(tx.as_mut()).await.id;
        let inactive_platform = insert_lti_platform_registration(tx.as_mut()).await.id;
        let inactive = LtiRegistrationState::Inactive;
        lti_platform_registrations::set_state(tx.as_mut(), inactive_platform, inactive)
            .await
            .unwrap();
        tx.commit().await;
        Self {
            exam,
            platform,
            inactive_platform,
            teacher,
            assistant,
            reviewer,
            student,
        }
    }

    fn uri(&self) -> String {
        format!("/api/v0/main-frontend/lti/exam-publications/{}", self.exam)
    }

    fn list(&self) -> TestRequest {
        TestRequest::get().uri(&self.uri())
    }

    fn publish(&self, platform: Uuid, grade_sync: bool) -> TestRequest {
        TestRequest::put()
            .uri(&format!("{}/platforms/{platform}", self.uri()))
            .set_json(json!({ "grade_sync": grade_sync }))
    }

    fn unpublish(&self) -> TestRequest {
        TestRequest::delete().uri(&format!("{}/platforms/{}", self.uri(), self.platform))
    }
}

/// Platforms are shared by all organizations, so the list also has those of other tests.
fn entry_of(list: &Value, platform: Uuid) -> Option<&Value> {
    list["platforms"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["registration_id"] == json!(platform))
}

#[actix_web::test]
async fn teachers_and_assistants_publish_and_unpublish() {
    let fixture = Fixture::create().await;
    let app = TestApp::new().await;
    for user in [fixture.teacher, fixture.assistant] {
        let browser = app.browser(user).await;
        let expected = |grade_sync: Option<bool>| {
            json!({
                "registration_id": fixture.platform,
                "name": "Test platform",
                "state": "active",
                "grade_sync": grade_sync,
            })
        };
        let list: Value = browser.send(fixture.list()).await.json();
        assert_eq!(list["target"], format!("exam:{}", fixture.exam));
        assert_eq!(entry_of(&list, fixture.platform), Some(&expected(None)));
        assert_eq!(entry_of(&list, fixture.inactive_platform), None);

        for (request, grade_sync) in [
            (fixture.publish(fixture.platform, true), Some(true)),
            (fixture.publish(fixture.platform, false), Some(false)),
            (fixture.unpublish(), None),
            // Finds nothing to remove.
            (fixture.unpublish(), None),
        ] {
            assert_eq!(browser.send(request).await.status, StatusCode::OK);
            let list: Value = browser.send(fixture.list()).await.json();
            let entry = entry_of(&list, fixture.platform);
            assert_eq!(entry, Some(&expected(grade_sync)));
        }

        let logged = app
            .logged_changes(LtiTarget::Exam(fixture.exam), user, fixture.platform)
            .await;
        assert_eq!(
            logged,
            [
                "exam published, scores are sent",
                "exam published, scores are not sent",
                "exam unpublished",
            ]
        );
    }
}

#[actix_web::test]
async fn an_inactive_or_unknown_platform_cannot_be_published_to() {
    let fixture = Fixture::create().await;
    let teacher = TestApp::new().await.browser(fixture.teacher).await;
    for platform in [fixture.inactive_platform, Uuid::new_v4()] {
        let answer = teacher.send(fixture.publish(platform, true)).await;
        assert_eq!(answer.status, StatusCode::FORBIDDEN);
    }
}

#[actix_web::test]
async fn only_those_who_may_edit_the_exam_publish_it() {
    let fixture = Fixture::create().await;
    let app = TestApp::new().await;
    for user in [fixture.reviewer, fixture.student] {
        let browser = app.browser(user).await;
        for request in [
            fixture.list(),
            fixture.publish(fixture.platform, true),
            fixture.unpublish(),
        ] {
            let answer = browser.send(request).await;
            assert_eq!(answer.status, StatusCode::FORBIDDEN);
        }
    }
}

#[actix_web::test]
async fn turning_scores_on_notes_the_links_of_the_exam() {
    insert_data!(:tx, :user, :org);
    let conn: &mut PgConnection = tx.as_mut();
    let exam = insert_lti_test_exam(conn, org).await;
    let platform = insert_lti_platform_registration(conn).await.id;
    let link = insert_lti_platform_resource_link(conn, platform, LtiTarget::Exam(exam))
        .await
        .id;
    let changed = vec![ScoreChangeKind::Changed];
    for (grade_sync, expected) in [
        (false, vec![]),
        (true, changed.clone()),
        (true, vec![]),
        (false, vec![]),
        (true, changed),
    ] {
        publish(conn, user, exam, platform, grade_sync)
            .await
            .unwrap();
        assert_eq!(take_lti_link_score_changes(conn, link).await, expected);
    }
}

#[actix_web::test]
async fn simultaneous_changes_of_a_publication_wait_for_each_other() {
    let fixture = Fixture::create().await;
    let (user, exam, platform) = (fixture.teacher, fixture.exam, fixture.platform);
    let pool = TestApp::new().await.pool;
    let mut conn = pool.acquire().await.unwrap();
    publish(&mut conn, user, exam, platform, false)
        .await
        .unwrap();
    let link = insert_lti_platform_resource_link(&mut conn, platform, LtiTarget::Exam(exam))
        .await
        .id;

    let mut tx = pool.begin().await.unwrap();
    publish(&mut tx, user, exam, platform, true).await.unwrap();
    let mut other = pool.begin().await.unwrap();
    let (holder, waiter) = (backend_pid(&mut tx).await, backend_pid(&mut other).await);
    let mut change = Box::pin(publish(&mut other, user, exam, platform, true));
    run_until_blocked(&mut conn, &mut change, waiter, holder).await;
    let noted = take_lti_link_score_changes(&mut tx, link).await;
    assert_eq!(noted, [ScoreChangeKind::Changed]);
    tx.commit().await.unwrap();
    change.await.unwrap();
    // Scores were on by then, so nothing starts.
    assert_eq!(take_lti_link_score_changes(&mut other, link).await, []);
}
