//! What changes while a launch waits for the learner.

use std::mem::discriminant;

use headless_lms_lti::tool::linking::{self, LinkStanding};
use models::lti::LtiRegistrationState;

use super::*;

async fn deactivate_platform(fixture: &Fixture) {
    let (conn, inactive) = (&mut connection().await, LtiRegistrationState::Inactive);
    lti_platform_registrations::set_state(conn, fixture.registration_id, inactive)
        .await
        .unwrap();
}

#[actix_web::test]
async fn a_platform_deactivated_while_a_launch_waits_is_refused() {
    let app = TestApp::new().await;
    for (is_linked, is_picker) in [(false, false), (true, false), (false, true), (true, true)] {
        let fixture = Fixture::insert().await;
        let learner = fixture.learner;
        let launch = if is_picker {
            fixture.picker_launch()
        } else {
            fixture.launch.clone()
        };
        let browser = app.browser(learner).await;
        let launch = Waiting::start(&app, &launch).await;
        if is_linked {
            fixture.link("7", learner).await;
        } else {
            assert_eq!(launch.open(&browser).await["status"], "confirm_link");
        }
        deactivate_platform(&fixture).await;

        let step = if is_linked {
            launch.open(&browser).await
        } else {
            launch.confirm(&browser, learner).await
        };
        assert_refused(&step, LtiErrorCode::RegistrationInactive);
        assert_eq!(step["problem"], "not_connected");
        assert_eq!(fixture.linked_sub(learner).await.is_some(), is_linked);
        assert_eq!(left_by_launches(learner).await, (0, 0, 0));
    }

    // Reading is not offered either.
    let fixture = Fixture::insert().await;
    let course = CourseLaunch::insert_public(&fixture).await;
    let launch = Waiting::start(&app, &course.launch).await;
    deactivate_platform(&fixture).await;
    assert_eq!(launch.look(&app.guest()).await, sign_in_only());
}

#[actix_web::test]
async fn content_unpublished_while_a_launch_waits_opens_and_leaves_nothing() {
    let app = TestApp::new().await;
    let fixture = Fixture::insert().await;
    let (learner, registration_id) = (fixture.learner, fixture.registration_id);
    let course = CourseLaunch::insert(&fixture).await;
    let browser = app.browser(learner).await;
    let conn = &mut connection().await;
    let exam =
        lti_exam_publications::get_by_exam_and_registration(conn, fixture.exam_id, registration_id)
            .await
            .unwrap()
            .unwrap();
    let published_course = lti_course_publications::get_by_course_language_group_and_registration(
        conn,
        course.language_group,
        registration_id,
    )
    .await
    .unwrap()
    .unwrap();
    for (launch, is_exam) in [(&fixture.launch, true), (&course.launch, false)] {
        let launch = Waiting::start(&app, launch).await;
        assert_eq!(launch.open(&browser).await["status"], "confirm_link");
        if is_exam {
            lti_exam_publications::delete(conn, exam.id).await.unwrap();
        } else {
            lti_course_publications::delete(conn, published_course.id)
                .await
                .unwrap();
        }
        let step = launch.confirm(&browser, learner).await;
        assert_refused(&step, LtiErrorCode::TargetNotPublished);
        assert_eq!(fixture.linked_sub(learner).await, None);
        assert_eq!(left_by_launches(learner).await, (0, 0, 0));
    }
}

#[actix_web::test]
async fn an_account_switched_after_the_question_is_asked_again() {
    let app = TestApp::new().await;
    let fixture = Fixture::insert().await;
    let (learner, other) = (fixture.learner, fixture.other);
    let course = CourseLaunch::insert(&fixture).await;
    let launch = Waiting::start(&app, &course.launch).await;
    let first = app.browser(learner).await;
    assert_eq!(launch.open(&first).await["status"], "confirm_link");

    // The learner's confirmation arrives when another account is signed in.
    let switched = app.browser(other).await;
    let step = launch.confirm(&switched, learner).await;
    assert_eq!(step["status"], "confirm_link");
    assert_eq!(step["user_id"], json!(other));
    assert_eq!(step["parties"]["account_email"], email_of(other).await);
    for user in [learner, other] {
        assert_eq!(fixture.linked_sub(user).await, None);
        assert_eq!(left_by_launches(user).await, (0, 0, 0));
    }

    let step = launch.confirm(&switched, other).await;
    assert_eq!(step, opened(&course.path));
    assert_eq!(left_by_launches(other).await, (1, 1, 1));
    assert_eq!(left_by_launches(learner).await, (0, 0, 0));
}

#[actix_web::test]
async fn a_launch_that_another_account_opened_is_refused_and_links_nothing() {
    let app = TestApp::new().await;
    let fixture = Fixture::insert().await;
    let (learner, other) = (fixture.learner, fixture.other);
    let launch = Waiting::start(&app, &fixture.launch).await;
    let is_set = lti_launches::set_user(&mut connection().await, launch.launch_id, other).await;
    assert!(is_set.unwrap());

    let step = launch.confirm(&app.browser(learner).await, learner).await;
    assert_refused(&step, LtiErrorCode::LaunchExpired);
    let detail = reference(&step).await.error_detail.unwrap();
    assert!(
        detail.ends_with("another account has opened this launch"),
        "{detail}"
    );
    assert_eq!(logged(launch.launch_id).await.user_id, Some(other));
    assert_eq!(fixture.linked_sub(learner).await, None);
    assert!(!fixture.is_eligible(learner).await);
}

#[actix_web::test]
async fn a_link_made_in_the_meantime_is_a_conflict_not_an_error() {
    insert_data!(:tx, user: learner);
    insert_data!(tx: tx; user: other);
    let registration_id = insert_lti_platform_registration(tx.as_mut()).await.id;
    lti_user_links::insert(tx.as_mut(), registration_id, &"7".into(), other)
        .await
        .unwrap();
    for (sub, user, expected) in [
        ("7", learner, LinkStanding::SubLinkedElsewhere),
        ("8", other, LinkStanding::UserLinkedElsewhere),
    ] {
        let standing = linking::link(tx.as_mut(), registration_id, &sub.into(), user).await;
        assert_eq!(discriminant(&standing.unwrap()), discriminant(&expected));
    }
    // The transaction is still usable, and a double confirmation ends linked.
    let standing = linking::link(tx.as_mut(), registration_id, &"7".into(), other).await;
    assert!(matches!(standing.unwrap(), LinkStanding::Linked(_)));
}

#[actix_web::test]
async fn a_launch_survives_a_failure_of_this_server() {
    let app = TestApp::new().await;
    let fixture = Fixture::insert().await;
    let browser = app.browser(fixture.learner).await;
    let launch = Waiting::start(&app, &fixture.launch).await;
    app.pool.close().await;
    let answer = launch.send(&browser, "", json!({})).await;
    assert_eq!(answer.status, StatusCode::INTERNAL_SERVER_ERROR);

    let app = TestApp::new().await;
    let step = launch.open(&app.browser(fixture.learner).await).await;
    assert_eq!(step["status"], "confirm_link");
}
