//! What a launch leaves: enrollments, access, and the way back.

use models::course_instance_enrollments;
use sqlx::Connection;

use super::*;
use crate::domain::authorization::authorize_access_to_course_material;

#[actix_web::test]
async fn a_public_course_can_be_read_or_linked_and_reading_records_nothing() {
    let app = TestApp::new().await;
    let fixture = Fixture::insert().await;
    let learner = fixture.learner;
    let course = CourseLaunch::insert_public(&fixture).await;
    let launch = Waiting::start(&app, &course.launch).await;

    // Looking spends nothing.
    for _ in 0..2 {
        let step = launch.look(&app.guest()).await;
        let offered = json!({ "status": "sign_in", "reading": reading(&course.path) });
        assert_eq!(step, offered);
    }
    assert_eq!(logged(launch.launch_id).await.user_id, None);

    let browser = app.browser(learner).await;
    assert_eq!(launch.open(&browser).await["status"], "confirm_link");
    assert_eq!(fixture.linked_sub(learner).await, None);
    assert_eq!(left_by_launches(learner).await, (0, 0, 0));
    let step = launch.confirm(&browser, learner).await;
    assert_eq!(step, opened(&course.path));
    assert_eq!(left_by_launches(learner).await, (1, 1, 1));
}

/// Neither the reading, nor the login after it, nor a launch without a user id.
#[actix_web::test]
async fn only_a_linked_launch_gives_access_to_a_course_that_needs_a_join_code() {
    let app = TestApp::new().await;
    let fixture = Fixture::insert().await;
    let learner = fixture.learner;
    let course = CourseLaunch::insert_public(&fixture).await;
    let launch = Waiting::start(&app, &course.launch).await;
    let step = launch.look(&app.guest()).await;
    assert_eq!(step["reading"], reading(&course.path));
    course.edit(|it| it.is_joinable_by_code_only = true).await;

    let browser = app.browser(learner).await;
    assert_eq!(launch.open(&browser).await["status"], "confirm_link");
    let nobodys = Waiting::start(&app, &anonymous(&course.launch)).await;
    assert_eq!(nobodys.open(&browser).await["status"], "anonymous");
    for is_confirmed in [false, true] {
        if is_confirmed {
            launch.confirm(&browser, learner).await;
        }
        let conn = &mut connection().await;
        let access =
            authorize_access_to_course_material(conn, Some(learner), course.course_id).await;
        assert_eq!(access.is_ok(), is_confirmed);
        // Not for anyone else either.
        let users = models::join_code_uses::get_user_ids_by_course_id(conn, course.course_id)
            .await
            .unwrap();
        assert_eq!(users.len(), usize::from(is_confirmed));
    }

    // Opening it again changes nothing.
    let again = Waiting::start(&app, &course.launch).await;
    assert_eq!(again.open(&browser).await, opened(&course.path));
    assert_eq!(left_by_launches(learner).await, (1, 1, 1));
}

#[actix_web::test]
async fn a_refused_course_launch_records_and_enrolls_nothing() {
    let app = TestApp::new().await;
    for expected in ["platform_user_linked", "account_linked", "anonymous"] {
        let fixture = Fixture::insert().await;
        let (learner, other) = (fixture.learner, fixture.other);
        let mut launch = CourseLaunch::insert(&fixture).await.launch;
        match expected {
            "platform_user_linked" => drop(fixture.link("7", other).await),
            "account_linked" => drop(fixture.link("8", learner).await),
            _ => launch.sub = None,
        }
        let browser = app.browser(learner).await;
        for is_confirming in [false, true] {
            let launch = Waiting::start(&app, &launch).await;
            let step = if is_confirming {
                launch.confirm(&browser, learner).await
            } else {
                launch.open(&browser).await
            };
            let field = if expected == "anonymous" {
                "status"
            } else {
                "conflict"
            };
            assert_eq!(step[field], expected, "{step}");
            for user in [learner, other] {
                assert_eq!(left_by_launches(user).await, (0, 0, 0));
            }
        }
    }
}

#[actix_web::test]
async fn a_failed_enrollment_does_not_stop_the_launch() {
    let app = TestApp::with_lock_timeout().await;
    let fixture = Fixture::insert().await;
    let learner = fixture.learner;
    let course = CourseLaunch::insert(&fixture).await;
    let mut conn = connection().await;
    let instance =
        models::course_instances::get_course_instances_for_course(&mut conn, course.course_id)
            .await
            .unwrap()
            .remove(0);
    let mut unfinished = conn.begin().await.unwrap();
    course_instance_enrollments::insert(&mut unfinished, learner, course.course_id, instance.id)
        .await
        .unwrap();

    let launch = Waiting::start(&app, &course.launch).await;
    let step = launch.confirm(&app.browser(learner).await, learner).await;
    unfinished.rollback().await.unwrap();
    assert_eq!(step, opened(&course.path));
    assert_eq!(fixture.linked_sub(learner).await.as_deref(), Some("7"));
    assert_eq!(left_by_launches(learner).await, (1, 0, 1));
}

#[actix_web::test]
async fn the_way_back_is_offered_only_to_the_platforms_own_site() {
    let app = TestApp::new().await;
    let fixture = Fixture::insert().await;
    let (learner, registration_id) = (fixture.learner, fixture.registration_id);
    fixture.link("7", learner).await;
    let course = CourseLaunch::insert_public(&fixture).await;
    let registration =
        lti_platform_registrations::get_by_id(&mut connection().await, registration_id).await;
    let issuer = registration.unwrap().issuer.unwrap();
    let host = issuer.strip_prefix("https://").unwrap();
    let browser = app.browser(learner).await;

    let back = format!("{issuer}/mod/lti/return.php?course=1");
    for (url, is_offered) in [
        (Some(back), true),
        (None, false),
        (Some("https://evil.example.com/".to_string()), false),
        (Some(format!("https://{host}@evil.example.com/")), false),
        (Some(format!("https://learner@{host}/")), false),
        (Some(format!("http://{host}/")), false),
        (Some(format!("javascript:alert(1)//{host}")), false),
    ] {
        let mut launch = course.launch.clone();
        let LaunchContent::Open { return_url, .. } = &mut launch.content else {
            panic!("not for a target");
        };
        return_url.clone_from(&url);
        let expected = if is_offered {
            json!({ "platform_name": PLATFORM, "url": url })
        } else {
            Value::Null
        };
        let launch = Waiting::start(&app, &launch).await;
        let step = launch.look(&app.guest()).await;
        assert_eq!(step["reading"]["return_link"], expected, "{url:?}");
        let step = launch.open(&browser).await;
        assert_eq!(step["status"], "opened", "{url:?}");
        assert_eq!(step["return_link"], expected, "{url:?}");
    }
}

#[actix_web::test]
async fn an_error_redirect_carries_the_code_the_reference_and_the_problem() {
    let id = Uuid::new_v4();
    let response = continue_error_redirect(LtiErrorCode::TargetNotPublished, Some(id));
    assert_eq!(
        response.headers().get(header::LOCATION).unwrap(),
        &format!("/lti/continue?error=target_not_published&reference={id}&problem=content")
    );
}
