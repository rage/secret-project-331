use actix_web::http::StatusCode;
use actix_web::test::TestRequest;
use headless_lms_models::test_helper::{
    backend_pid, insert_lti_platform_registration, insert_lti_platform_resource_link,
    insert_opened_lti_platform_link, run_until_blocked, take_lti_link_score_changes,
};
use models::lti::{LtiRegistrationState, lti_platform_registrations};
use models::roles::{self, RoleDomain, UserRole};
use serde_json::{Value, json};

use super::*;
use crate::test_helper::lti::{Browser, TestApp};
use crate::test_helper::*;

struct Fixture {
    course: Uuid,
    language_group: Uuid,
    /// Another language version of the course.
    translation: Uuid,
    platform: Uuid,
    inactive_platform: Uuid,
    /// Of both versions.
    teacher: Uuid,
    /// Of both versions.
    assistant: Uuid,
    /// Of `course` only.
    teacher_of_one: Uuid,
    reviewer: Uuid,
    student: Uuid,
}

impl Fixture {
    async fn create() -> Self {
        let mut conn = IsolatedConn::init().await;
        let mut tx = conn.begin().await;
        insert_data!(tx: tx; user: teacher);
        insert_data!(tx: tx; user: assistant);
        insert_data!(tx: tx; user: teacher_of_one);
        insert_data!(tx: tx; user: reviewer);
        insert_data!(tx: tx; user: student);
        insert_data!(tx: tx, user: teacher; org: org);
        insert_data!(tx: tx, user: teacher, org: org; course: course);
        let translation = models::library::copying::copy_course(
            tx.as_mut(),
            course,
            &models::courses::NewCourse {
                name: "Translation".to_string(),
                slug: Uuid::new_v4().to_string(),
                organization_id: org,
                language_code: "fi".to_string(),
                teacher_in_charge_name: "Teacher".to_string(),
                teacher_in_charge_email: "teacher@example.com".to_string(),
                description: "Description".to_string(),
                is_draft: false,
                is_test_mode: false,
                is_unlisted: false,
                copy_user_permissions: false,
                is_joinable_by_code_only: true,
                join_code: Some(Uuid::new_v4().to_string()),
                ask_marketing_consent: false,
                flagged_answers_threshold: None,
                can_add_chatbot: false,
            },
            true,
            teacher,
        )
        .await
        .unwrap();
        for (user, role, course) in [
            (teacher, UserRole::Teacher, course),
            (teacher, UserRole::Teacher, translation.id),
            (assistant, UserRole::Assistant, course),
            (assistant, UserRole::Assistant, translation.id),
            (teacher_of_one, UserRole::Teacher, course),
            (reviewer, UserRole::Reviewer, course),
        ] {
            roles::insert(tx.as_mut(), user, role, RoleDomain::Course(course))
                .await
                .unwrap();
        }
        let platform = insert_lti_platform_registration(tx.as_mut()).await;
        let inactive_platform = insert_lti_platform_registration(tx.as_mut()).await;
        let inactive = LtiRegistrationState::Inactive;
        lti_platform_registrations::set_state(tx.as_mut(), inactive_platform.id, inactive)
            .await
            .unwrap();
        tx.commit().await;
        Self {
            course,
            language_group: translation.course_language_group_id,
            translation: translation.id,
            platform: platform.id,
            inactive_platform: inactive_platform.id,
            teacher,
            assistant,
            teacher_of_one,
            reviewer,
            student,
        }
    }

    fn target(&self) -> LtiTarget {
        let language_group = self.language_group;
        CourseContent::Course { language_group }.into()
    }

    fn uri(&self, course: Uuid) -> String {
        format!("/api/v0/main-frontend/lti/course-publications/{course}")
    }

    fn platform_uri(&self, platform: Uuid) -> String {
        format!("{}/platforms/{platform}", self.uri(self.course))
    }

    fn publish(&self, platform: Uuid, grade_sync: bool) -> TestRequest {
        TestRequest::put()
            .uri(&self.platform_uri(platform))
            .set_json(json!({ "grade_sync": grade_sync }))
    }

    fn report(&self, mode: LtiReportMode) -> TestRequest {
        TestRequest::put()
            .uri(&format!("{}/report-mode", self.platform_uri(self.platform)))
            .set_json(json!({ "report_mode": mode }))
    }

    fn unpublish(&self) -> TestRequest {
        TestRequest::delete().uri(&self.platform_uri(self.platform))
    }

    /// Without the platforms of other tests. Asked of the other version, which shares the publication.
    async fn listed(&self, browser: &Browser) -> Value {
        let request = TestRequest::get().uri(&self.uri(self.translation));
        let mut list: Value = browser.send(request).await.json();
        list["platforms"]
            .as_array_mut()
            .unwrap()
            .retain(|platform| platform["registration_id"] == json!(self.platform));
        list
    }
}

#[actix_web::test]
async fn staff_publish_and_unpublish_every_language_version() {
    let fixture = Fixture::create().await;
    let app = TestApp::new().await;
    let assistant = app.browser(fixture.assistant).await;
    for request in [fixture.publish(fixture.platform, true), fixture.unpublish()] {
        assert_eq!(assistant.send(request).await.status, StatusCode::OK);
    }

    let teacher = app.browser(fixture.teacher).await;
    let scores_per_minute = init_app_conf()
        .unwrap()
        .lti_configuration
        .syncer_requests_per_minute;
    let expected = |grade_sync: Option<bool>| {
        json!({
            "scores_per_minute": scores_per_minute,
            "target": format!("course:{}", fixture.language_group),
            "platforms": [{
                "registration_id": fixture.platform,
                "name": "Test platform",
                "state": "active",
                "grade_sync": grade_sync,
                "report_mode": grade_sync.map(|_| "points"),
                "learner_count": 0,
            }],
        })
    };
    assert_eq!(fixture.listed(&teacher).await, expected(None));
    for (request, grade_sync) in [
        (fixture.publish(fixture.platform, true), Some(true)),
        (fixture.publish(fixture.platform, false), Some(false)),
        (fixture.unpublish(), None),
        // Finds nothing to remove.
        (fixture.unpublish(), None),
    ] {
        assert_eq!(teacher.send(request).await.status, StatusCode::OK);
        assert_eq!(fixture.listed(&teacher).await, expected(grade_sync));
    }

    let (sent, not_sent, unpublished) = (
        "course published, scores are sent",
        "course published, scores are not sent",
        "course unpublished",
    );
    let logged = app
        .logged_changes(fixture.target(), fixture.assistant, fixture.platform)
        .await;
    assert_eq!(logged, [sent, unpublished]);
    let logged = app
        .logged_changes(fixture.target(), fixture.teacher, fixture.platform)
        .await;
    assert_eq!(logged, [sent, not_sent, unpublished]);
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
async fn only_those_who_may_edit_every_language_version_publish() {
    let fixture = Fixture::create().await;
    let app = TestApp::new().await;
    for (user, may_see) in [
        (fixture.teacher_of_one, StatusCode::OK),
        (fixture.reviewer, StatusCode::FORBIDDEN),
        (fixture.student, StatusCode::FORBIDDEN),
    ] {
        let browser = app.browser(user).await;
        let list = TestRequest::get().uri(&fixture.uri(fixture.course));
        assert_eq!(browser.send(list).await.status, may_see);
        for request in [
            fixture.publish(fixture.platform, true),
            fixture.report(LtiReportMode::Completion),
            fixture.unpublish(),
        ] {
            let answer = browser.send(request).await;
            assert_eq!(answer.status, StatusCode::FORBIDDEN);
        }
        assert!(
            app.logged_changes(fixture.target(), user, fixture.platform)
                .await
                .is_empty()
        );
    }
}

#[actix_web::test]
async fn turning_scores_on_notes_the_links_of_the_course() {
    let mut conn = IsolatedConn::init().await;
    let mut tx = conn.begin().await;
    let platform = insert_lti_platform_registration(tx.as_mut()).await.id;
    insert_data!(tx: tx; user: user);
    insert_data!(tx: tx, user: user; org: org);
    insert_data!(tx: tx, user: user, org: org; course: course);
    let language_group = models::courses::get_course_language_group_id(tx.as_mut(), course)
        .await
        .unwrap();
    let target = LtiTarget::Content(CourseContent::Course { language_group });
    let link = insert_lti_platform_resource_link(tx.as_mut(), platform, target)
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
        publish(tx.as_mut(), user, language_group, platform, grade_sync)
            .await
            .unwrap();
        let noted = take_lti_link_score_changes(tx.as_mut(), link).await;
        assert_eq!(noted, expected);
    }
}

#[actix_web::test]
async fn staff_change_what_a_course_reports() {
    let fixture = Fixture::create().await;
    let app = TestApp::new().await;
    let teacher = app.browser(fixture.teacher).await;
    let answer = teacher.send(fixture.report(LtiReportMode::Grade)).await;
    assert_eq!(answer.status, StatusCode::NOT_FOUND);

    let publish = fixture.publish(fixture.platform, true);
    assert_eq!(teacher.send(publish).await.status, StatusCode::OK);
    // The second time changes nothing.
    for mode in [
        LtiReportMode::Grade,
        LtiReportMode::Grade,
        LtiReportMode::Completion,
        LtiReportMode::Points,
    ] {
        let answer = teacher.send(fixture.report(mode)).await;
        assert_eq!(answer.status, StatusCode::OK);
        let platform = &fixture.listed(&teacher).await["platforms"][0];
        assert_eq!(platform["report_mode"], json!(mode));
        assert_eq!(platform["grade_sync"], json!(true));
    }
    assert_eq!(
        app.logged_changes(fixture.target(), fixture.teacher, fixture.platform)
            .await,
        [
            "course published, scores are sent",
            "course reports the grade",
            "course reports completion",
            "course reports points",
        ]
    );
}

/// The links that the open transaction has noted. `other` is a connection that does not see them.
async fn noted_in(tx: &mut PgConnection, other: &mut PgConnection, links: &[Uuid]) -> Vec<Uuid> {
    let committed = lti_score_changes::get_all(other).await.unwrap();
    let mut seen = lti_score_changes::get_all(tx).await.unwrap();
    seen.retain(|note| !committed.contains(note));
    seen.into_iter()
        .map(|note| note.lti_platform_resource_link_id)
        .filter(|link| links.contains(link))
        .collect()
}

#[actix_web::test]
async fn simultaneous_changes_of_the_report_mode_wait_for_each_other() {
    let fixture = Fixture::create().await;
    let (user, group, platform) = (fixture.teacher, fixture.language_group, fixture.platform);
    let pool = TestApp::new().await.pool;
    let mut conn = pool.acquire().await.unwrap();
    publish(&mut conn, user, group, platform, true)
        .await
        .unwrap();
    let course = LtiTarget::Content(CourseContent::Course {
        language_group: group,
    });
    let chapter = LtiTarget::Content(CourseContent::Chapter(Uuid::new_v4()));
    let learners = [fixture.student, fixture.reviewer];
    // A link to a part of the course reports points in every mode.
    let links = [
        insert_opened_lti_platform_link(&mut conn, platform, course, &learners).await,
        insert_opened_lti_platform_link(&mut conn, platform, chapter, &learners[..1]).await,
    ];
    let platforms = lti_course_publications::get_platforms_for_course(&mut conn, group)
        .await
        .unwrap();
    let counted = platforms
        .iter()
        .find(|listed| listed.registration_id == platform)
        .unwrap();
    assert_eq!(counted.learner_count, 2);

    // The second round goes back to the mode that is stored until the first change commits. Only the
    // last one asks for what the first change stores, so it notes nothing.
    let noted = &links[..1];
    for (first, second, expected) in [
        (LtiReportMode::Completion, LtiReportMode::Grade, noted),
        (LtiReportMode::Completion, LtiReportMode::Grade, noted),
        (LtiReportMode::Points, LtiReportMode::Points, &[]),
    ] {
        let mut tx = pool.begin().await.unwrap();
        set_report_mode(&mut tx, user, group, platform, first)
            .await
            .unwrap();
        assert_eq!(noted_in(&mut tx, &mut conn, &links).await, noted);
        let mut other = pool.begin().await.unwrap();
        let (holder, waiter) = (backend_pid(&mut tx).await, backend_pid(&mut other).await);
        let mut change = Box::pin(set_report_mode(&mut other, user, group, platform, second));
        run_until_blocked(&mut conn, &mut change, waiter, holder).await;
        tx.commit().await.unwrap();
        change.await.unwrap();
        assert_eq!(noted_in(&mut other, &mut conn, &links).await, expected);
        other.commit().await.unwrap();

        let publication = lti_course_publications::get_by_course_language_group_and_registration(
            &mut conn, group, platform,
        )
        .await
        .unwrap()
        .unwrap();
        assert_eq!(publication.report_mode, second);
    }

    // Noted without scores too: turning them on may then remove what the platform has.
    publish(&mut conn, user, group, platform, false)
        .await
        .unwrap();
    let mut tx = pool.begin().await.unwrap();
    set_report_mode(&mut tx, user, group, platform, LtiReportMode::Grade)
        .await
        .unwrap();
    assert_eq!(noted_in(&mut tx, &mut conn, &links).await, noted);
}
