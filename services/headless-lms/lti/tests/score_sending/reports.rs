//! What a link to a whole course reports about its completion.

use headless_lms_models::course_module_completions::{
    self, CourseModuleCompletionGranter, NewCourseModuleCompletion,
};
use headless_lms_models::lti::lti_course_publications::LtiReportMode;
use headless_lms_models::{course_modules, suspected_cheaters};
use serde_json::{Value, json};

use super::*;

struct Completed {
    world: World,
    user: Uuid,
    module: Uuid,
    completion: Uuid,
}

/// The platform has been told that the learner passed the course.
async fn completed(grade: Option<i32>) -> Completed {
    let world = World::new().await;
    world
        .send_course_scores(true, LtiReportMode::Completion)
        .await;
    let user = world.learners_of(&world.course_link(1), 1).await.0[0];
    let mut conn = world.conn().await;
    let module = course_modules::get_default_by_course_id(&mut conn, world.course)
        .await
        .unwrap()
        .id;
    let new = NewCourseModuleCompletion {
        course_id: world.course,
        course_module_id: module,
        user_id: user,
        completion_date: Utc::now(),
        completion_registration_attempt_date: None,
        completion_language: "en".to_string(),
        eligible_for_ects: true,
        email: "student@example.com".to_string(),
        grade,
        passed: true,
    };
    let granter = CourseModuleCompletionGranter::Automatic;
    let completion =
        course_module_completions::insert(&mut conn, PKeyPolicy::Generate, &new, granter)
            .await
            .unwrap()
            .id;
    course_module_completions::update_prerequisite_modules_completed(&mut conn, completion, true)
        .await
        .unwrap();
    drop(conn);
    world.sync().await;
    assert_eq!(world.take_bodies(), [body(user, 1.0, 1.0)]);
    Completed {
        world,
        user,
        module,
        completion,
    }
}

/// Nothing else is in the body, so nothing says why.
fn body(user: Uuid, given: f64, maximum: f64) -> Value {
    json!({
        "userId": sub_of(user),
        "scoreGiven": given,
        "scoreMaximum": maximum,
        "activityProgress": "Completed",
        "gradingProgress": "FullyGraded",
    })
}

#[tokio::test]
async fn a_confirmed_cheating_case_sends_a_fail_and_a_dismissed_one_the_pass() {
    let Completed {
        world,
        user,
        module,
        ..
    } = completed(None).await;
    let course = world.course;
    let mut conn = world.conn().await;
    suspected_cheaters::insert(&mut conn, user, course, module, Some(1), 1)
        .await
        .unwrap();
    suspected_cheaters::confirm_cheater_by_user_id_and_course_id(&mut conn, user, course)
        .await
        .unwrap();
    world.sync().await;
    assert_eq!(world.take_bodies(), [body(user, 0.0, 1.0)]);
    suspected_cheaters::dismiss_by_user_id_and_course_id(&mut conn, user, course)
        .await
        .unwrap();
    world.sync().await;
    assert_eq!(world.take_bodies(), [body(user, 1.0, 1.0)]);
}

/// The learner sees the platform's gradebook, so a pass that goes away would tell of the suspicion.
#[tokio::test]
async fn a_pass_that_goes_to_review_stays_and_another_link_gets_a_course_in_progress() {
    let Completed {
        world,
        user,
        completion,
        ..
    } = completed(Some(4)).await;
    let mut conn = world.conn().await;
    course_module_completions::update_needs_to_be_reviewed(&mut conn, completion, true)
        .await
        .unwrap();
    world.sync().await;
    world.sync_after(Duration::days(2)).await;
    assert_eq!(world.take_bodies(), Vec::<Value>::new());
    world.open(user, &world.course_link(2)).await;
    world.sync().await;
    // What a learner gets who has only started.
    let in_progress = json!({
        "userId": sub_of(user),
        "activityProgress": "InProgress",
        "gradingProgress": "Pending",
    });
    assert_eq!(world.take_bodies(), [in_progress]);
}

#[tokio::test]
async fn another_report_mode_replaces_what_the_platform_has() {
    let Completed { world, user, .. } = completed(Some(4)).await;
    world.send_course_scores(true, LtiReportMode::Grade).await;
    world.sync().await;
    assert_eq!(world.take_bodies(), [body(user, 4.0, 5.0)]);

    // Nothing here has points, so the grade goes. Links to a part of the course report points always.
    world.send_course_scores(false, LtiReportMode::Points).await;
    world.sync().await;
    assert_eq!(world.take_bodies(), Vec::<Value>::new());
    world.send_course_scores(true, LtiReportMode::Points).await;
    world.sync().await;
    assert_eq!(world.grade(1, user), Some(None));
}
