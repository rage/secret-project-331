//! Scores of a course.

use headless_lms_lti::LtiTarget;
use headless_lms_models::library::language_versions::membership;
use headless_lms_models::library::language_versions::types::{
    JoinLanguageVersionRequest, SplitLanguageVersionRequest,
};
use headless_lms_models::lti::lti_course_publications::LtiReportMode;
use headless_lms_models::lti::{LtiRegistrationState, lti_platform_registrations, lti_user_links};
use headless_lms_models::test_helper::*;
use headless_lms_models::{courses, exercises};

use super::*;

#[tokio::test]
async fn a_score_is_sent_once_and_again_only_when_it_changes() {
    let world = World::new().await;
    let link = world.course_link(1);
    let (learners, _) = world.learners_of(&link, 1).await;
    world.give(learners[0], 0, 7.5).await;
    world.sync().await;
    let received = |points| Received {
        column: 1,
        sub: sub_of(learners[0]),
        points: Some(points),
        maximum: Some(20.0),
    };
    assert_eq!(world.take_received(), [received(7.5)]);

    for _ in 0..2 {
        world.sync_after(SHORT).await;
        world.open(learners[0], &link).await;
    }
    world.sync_after(SHORT).await;
    assert_eq!(world.take_received(), []);

    world.give(learners[0], 1, 4.0).await;
    world.sync().await;
    assert_eq!(world.take_received(), [received(11.5)]);
}

#[tokio::test]
async fn changes_before_a_pass_share_a_request() {
    let world = World::new().await;
    let (learners, _) = world.learners_of(&world.course_link(1), 1).await;
    for points in [1.0, 2.0, 3.0] {
        world.give(learners[0], 0, points).await;
    }
    world.sync().await;
    assert_eq!(world.take_points(), [Some(3.0)]);
}

#[tokio::test]
async fn a_change_during_a_request_is_sent_next() {
    let world = World::new().await;
    let (learners, _) = world.learners_of(&world.course_link(1), 1).await;
    world.give(learners[0], 0, 1.0).await;
    world.sync_while(world.give(learners[0], 0, 2.0)).await;
    world.sync_after(SHORT).await;
    assert_eq!(world.grade(1, learners[0]), Some(Some(2.0)));
    assert_eq!(world.take_points(), [Some(1.0), Some(2.0)]);
}

#[tokio::test]
async fn a_reset_during_a_request_clears_the_grade_next() {
    let world = World::new().await;
    let (learners, _) = world.learners_of(&world.course_link(1), 1).await;
    world.give(learners[0], 0, 1.0).await;
    world.sync_while(world.reset_exercise(learners[0], 0)).await;
    world.sync_after(SHORT).await;
    assert_eq!(world.grade(1, learners[0]), Some(None));
}

#[tokio::test]
async fn a_reset_clears_the_grade_once() {
    let world = World::new().await;
    let link = world.course_link(1);
    let (learners, _) = world.learners_of(&link, 1).await;
    world.give(learners[0], 0, 5.0).await;
    world.sync().await;
    world.reset_exercise(learners[0], 0).await;
    world.sync_after(SHORT).await;
    assert_eq!(world.take_points(), [Some(5.0), None]);
    assert_eq!(world.grade(1, learners[0]), Some(None));

    // A grade that a teacher types on the platform afterwards stays.
    world.type_grade(1, learners[0], 3.0);
    world.open(learners[0], &link).await;
    world.sync_after(SHORT).await;
    world.sync_after(LONG).await;
    assert_eq!(world.take_points(), []);

    world.give(learners[0], 0, 6.0).await;
    world.sync().await;
    assert_eq!(world.grade(1, learners[0]), Some(Some(6.0)));
}

#[tokio::test]
async fn a_learner_without_work_gets_no_request() {
    let world = World::new().await;
    let (learners, link) = world.learners_of(&world.course_link(1), 2).await;
    world.sync().await;
    world.send_again(link, Some(learners[0])).await;
    world.sync_after(SHORT).await;
    assert_eq!(world.take_received(), []);
    assert_eq!(world.seen_in_course().await, (0, 0));
}

#[tokio::test]
async fn a_chapter_link_gets_the_chapters_points() {
    let world = World::new().await;
    let exercise = exercises::get_by_id(&mut *world.conn().await, world.exercises[0])
        .await
        .unwrap();
    let chapter = exercise.chapter_id.unwrap();
    let whole = world.course_link(1);
    let part = world.link_to(CourseContent::Chapter(chapter).into(), 2);
    let learner = world.learner().await;
    for link in [&whole, &part] {
        world.open(learner, link).await;
    }
    world.give(learner, 0, 5.0).await;
    world.sync().await;
    assert_eq!(world.grade(1, learner), Some(Some(5.0)));
    assert_eq!(world.grade(2, learner), Some(Some(5.0)));
    // Work done before the learner opened a link.
    let late = world.learner().await;
    world.give(late, 0, 6.0).await;
    world.open(late, &part).await;
    world.sync().await;
    assert_eq!(world.grade(2, late), Some(Some(6.0)));
}

#[tokio::test]
async fn nothing_is_sent_while_sending_is_off_and_everything_once_it_is_on() {
    let world = World::new().await;
    world.send_course_scores(false, LtiReportMode::Points).await;
    let (learners, _) = world.learners_of(&world.course_link(1), 2).await;
    for user in &learners {
        world.give(*user, 0, 5.0).await;
    }
    world.sync().await;
    world.sync_after(LONG).await;
    assert_eq!(world.take_received(), []);

    world.send_course_scores(true, LtiReportMode::Points).await;
    world.sync_after(SHORT).await;
    for user in learners {
        assert_eq!(world.grade(1, user), Some(Some(5.0)));
    }
}

#[tokio::test]
async fn a_deactivated_platform_gets_its_scores_after_it_is_active_again() {
    let world = World::new().await;
    let (learners, _) = world.learners_of(&world.course_link(1), 1).await;
    let set_state = async |state| {
        lti_platform_registrations::set_state(&mut *world.conn().await, world.registration, state)
            .await
            .unwrap();
    };
    set_state(LtiRegistrationState::Inactive).await;
    world.give(learners[0], 0, 5.0).await;
    world.sync().await;
    assert_eq!(world.take_received(), []);
    set_state(LtiRegistrationState::Active).await;
    world.sync_after(SHORT).await;
    assert_eq!(world.grade(1, learners[0]), Some(Some(5.0)));
}

#[tokio::test]
async fn a_learner_on_another_platform_account_gets_the_score_there() {
    let world = World::new().await;
    let link = world.course_link(1);
    let (learners, _) = world.learners_of(&link, 1).await;
    let user = learners[0];
    world.give(user, 0, 5.0).await;
    world.sync().await;

    let mut conn = world.conn().await;
    let account = lti_user_links::get_by_registration_and_user(&mut conn, world.registration, user)
        .await
        .unwrap()
        .unwrap();
    lti_user_links::unlink(&mut conn, account.id, user, user)
        .await
        .unwrap();
    world.give(user, 0, 6.0).await;
    world.sync_after(SHORT).await;
    assert_eq!(world.take_points(), [Some(5.0)]);

    world.open_as(user, &link, "another account").await;
    world.sync_after(SHORT).await;
    assert_eq!(world.grade_of(1, "another account"), Some(Some(6.0)));
    assert_eq!(world.grade(1, user), Some(Some(5.0)));
}

#[tokio::test]
async fn a_stopped_link_gets_nothing_until_it_is_started() {
    let world = World::new().await;
    let old = world.course_link(1);
    let mut new = world.course_link(2);
    new.context = "this year".to_string();
    let learner = world.learner().await;
    let old_id = world.open(learner, &old).await;
    world.open(learner, &new).await;
    world.give(learner, 0, 4.0).await;
    world.sync().await;

    world.stop(&old).await;
    world.give(learner, 0, 5.0).await;
    world.sync_after(SHORT).await;
    world.send_again(old_id, None).await;
    world.sync_after(SHORT).await;
    assert_eq!(world.grade(1, learner), Some(Some(4.0)));
    assert_eq!(world.grade(2, learner), Some(Some(5.0)));

    world.start(&old).await;
    world.sync_after(SHORT).await;
    assert_eq!(world.grade(1, learner), Some(Some(5.0)));
}

#[tokio::test]
async fn work_reset_during_a_stop_is_cleared_after_it() {
    let world = World::new().await;
    let link = world.course_link(1);
    let (learners, _) = world.learners_of(&link, 1).await;
    world.give(learners[0], 0, 4.0).await;
    world.sync().await;
    world.stop(&link).await;
    world.reset_exercise(learners[0], 0).await;
    world.sync_after(SHORT).await;
    assert_eq!(world.grade(1, learners[0]), Some(Some(4.0)));
    world.start(&link).await;
    world.sync_after(SHORT).await;
    assert_eq!(world.grade(1, learners[0]), Some(None));
}

/// Another version of the course with an exercise of 20 points, in a language group of its own.
async fn another_course(world: &World) -> (Uuid, Uuid, Uuid) {
    let author = world.user().await;
    let mut tx = world.pool.begin().await.unwrap();
    let org = world.org;
    insert_data!(tx: tx, user: author, org: org; course: course, instance: instance, course_module: _module, chapter: _chapter, page: _page, exercise: exercise);
    courses::edit_for_testing(&mut tx, course, |it| it.language_code = "fi".to_string())
        .await
        .unwrap();
    exercises::edit_for_testing(&mut tx, exercise, |it| it.score_maximum = 20)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    (course, instance.id, exercise)
}

async fn join(world: &World, course: Uuid) {
    let staff = world.user().await;
    let mut conn = world.conn().await;
    let preview = membership::join_preview(&mut conn, world.group, course)
        .await
        .unwrap();
    let request = JoinLanguageVersionRequest {
        course_id: course,
        expected_student_count: preview.expected_student_count,
    };
    membership::join_course(&mut conn, world.group, staff, &request)
        .await
        .unwrap();
}

async fn split_off(world: &World, course: Uuid) {
    let staff = world.user().await;
    let mut conn = world.conn().await;
    let preview = membership::split_preview(&mut conn, world.group, course)
        .await
        .unwrap();
    let request = SplitLanguageVersionRequest {
        course_id: course,
        expected_student_count: preview.expected_student_count,
    };
    membership::split_course(&mut conn, world.group, staff, &request)
        .await
        .unwrap();
}

#[tokio::test]
async fn a_joined_language_version_counts_and_a_split_one_does_not() {
    let world = World::new().await;
    let (course, instance, exercise) = another_course(&world).await;
    let link = world.course_link(1);
    let (learners, _) = world.learners_of(&link, 2).await;
    let [both, only_other] = learners[..] else {
        unreachable!()
    };
    world.give(both, 0, 4.0).await;
    for user in [both, only_other] {
        world.enroll(user, course, instance).await;
        world.give_in(course, exercise, user, 15.0).await;
    }
    world.sync().await;
    assert_eq!(world.grade(1, only_other), None);

    join(&world, course).await;
    world.sync_after(SHORT).await;
    for user in [both, only_other] {
        assert_eq!(world.grade(1, user), Some(Some(15.0)));
    }

    // The grade of someone who has no work left under the link stays.
    split_off(&world, course).await;
    world.sync_after(SHORT).await;
    assert_eq!(world.grade(1, both), Some(Some(4.0)));
    assert_eq!(world.grade(1, only_other), Some(Some(15.0)));
}

#[tokio::test]
async fn a_link_that_opens_something_else_sends_the_score_of_that() {
    let world = World::new().await;
    let mut link = world.course_link(1);
    let (learners, _) = world.learners_of(&link, 1).await;
    world.give(learners[0], 0, 4.0).await;
    world.give_in_exam(learners[0], 0, 3.0).await;
    world.end_exam().await;
    world.sync().await;
    assert_eq!(world.grade(1, learners[0]), Some(Some(4.0)));

    link.target = LtiTarget::Exam(world.exam.id);
    world.open(learners[0], &link).await;
    world.sync_after(SHORT).await;
    assert_eq!(world.grade(1, learners[0]), Some(Some(3.0)));
}
