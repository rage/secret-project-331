//! Scores of an exam: none may be lost, and none may leave early.

use headless_lms_models::teacher_grading_decisions;

use super::*;

#[tokio::test]
async fn a_score_is_held_until_the_exam_has_ended() {
    let world = World::new().await;
    let link = world.exam_link(1);
    let (learners, id) = world.learners_of(&link, 2).await;
    for user in &learners {
        world.give_in_exam(*user, 0, 3.0).await;
    }
    world.sync().await;
    world.send_again(id, None).await;
    world.sync_after(LONG).await;
    assert_eq!(world.take_received(), []);
    assert_eq!(world.seen(learners[0]).await, Some(Seen::Waiting));

    // An answer may still be on its way just after the end.
    world.set_exam_end(Utc::now() - Duration::minutes(1)).await;
    world.sync().await;
    assert_eq!(world.take_received(), []);

    world.end_exam().await;
    world.sync().await;
    for user in learners {
        assert_eq!(world.grade(1, user), Some(Some(3.0)));
        assert_eq!(world.seen(user).await, Some(Seen::Sent));
    }
    assert_eq!(world.take_received()[0].maximum, Some(10.0));
}

#[tokio::test]
async fn a_longer_exam_holds_the_scores_again() {
    let world = World::new().await;
    let (learners, _) = world.learners_of(&world.exam_link(1), 1).await;
    world.give_in_exam(learners[0], 0, 3.0).await;
    world.end_exam().await;
    world.sync().await;
    world.set_exam_end(Utc::now() + Duration::hours(1)).await;
    world.give_in_exam(learners[0], 1, 5.0).await;
    world.sync_after(SHORT).await;
    assert_eq!(world.take_points(), [Some(3.0)]);

    world.end_exam().await;
    world.sync_after(SHORT).await;
    assert_eq!(world.take_points(), [Some(8.0)]);
}

#[tokio::test]
async fn a_grade_is_held_until_it_is_published() {
    let world = World::new().await;
    world
        .exam
        .grade_manually(&mut *world.conn().await, true)
        .await;
    let (learners, _) = world.learners_of(&world.exam_link(1), 1).await;
    let user = learners[0];
    world.give_in_exam(user, 0, 3.0).await;
    world.end_exam().await;
    world.sync().await;
    let decision = world
        .exam
        .decide(&mut *world.conn().await, user, 0, 2.0, true)
        .await;
    world.sync_after(LONG).await;
    assert_eq!(world.take_received(), []);
    assert_eq!(world.seen(user).await, Some(Seen::Waiting));

    teacher_grading_decisions::update_teacher_grading_decision_hidden_field(
        &mut *world.conn().await,
        decision.id,
        false,
    )
    .await
    .unwrap();
    world.sync().await;
    assert_eq!(world.take_points(), [Some(2.0)]);
}

#[tokio::test]
async fn points_that_change_after_the_end_are_sent_again() {
    let world = World::new().await;
    let (learners, _) = world.learners_of(&world.exam_link(1), 1).await;
    world.give_in_exam(learners[0], 0, 3.0).await;
    world.end_exam().await;
    world.sync().await;
    world.give_in_exam(learners[0], 0, 1.0).await;
    world.sync_after(SHORT).await;
    assert_eq!(world.take_points(), [Some(3.0), Some(1.0)]);
}

#[tokio::test]
async fn a_reset_clears_the_grade_once_and_new_answers_count() {
    let world = World::new().await;
    let link = world.exam_link(1);
    let (learners, _) = world.learners_of(&link, 1).await;
    let user = learners[0];
    world.give_in_exam(user, 0, 3.0).await;
    world.end_exam().await;
    world.sync().await;
    world.reset_exam(user).await;
    world.sync_after(SHORT).await;
    assert_eq!(world.take_points(), [Some(3.0), None]);

    // A grade that a teacher types on the platform afterwards stays.
    world.type_grade(1, user, 2.0);
    for _ in 0..2 {
        world.open(user, &link).await;
        world.sync_after(SHORT).await;
    }
    assert_eq!(world.take_points(), []);

    world.give_in_exam(user, 0, 4.0).await;
    world.sync().await;
    assert_eq!(world.grade(1, user), Some(Some(4.0)));
}

#[tokio::test]
async fn a_reset_while_the_exam_is_open_is_cleared_after_its_end() {
    let world = World::new().await;
    let (learners, _) = world.learners_of(&world.exam_link(1), 1).await;
    world.give_in_exam(learners[0], 0, 3.0).await;
    world.end_exam().await;
    world.sync().await;
    world.set_exam_end(Utc::now() + Duration::hours(1)).await;
    world.reset_exam(learners[0]).await;
    world.sync_after(SHORT).await;
    assert_eq!(world.grade(1, learners[0]), Some(Some(3.0)));
    world.end_exam().await;
    world.sync_after(SHORT).await;
    assert_eq!(world.grade(1, learners[0]), Some(None));
}

#[tokio::test]
async fn scores_from_before_sending_was_on_are_sent() {
    let world = World::new().await;
    world.send_exam_scores(false).await;
    let (learners, _) = world.learners_of(&world.exam_link(1), 1).await;
    world.give_in_exam(learners[0], 0, 3.0).await;
    world.end_exam().await;
    world.sync().await;
    assert_eq!(world.take_received(), []);
    assert_ne!(world.seen(learners[0]).await, Some(Seen::Sent));
    world.send_exam_scores(true).await;
    world.sync_after(SHORT).await;
    assert_eq!(world.take_points(), [Some(3.0)]);
}

#[tokio::test]
async fn a_stopped_exam_is_sent_after_the_start() {
    let world = World::new().await;
    let link = world.exam_link(1);
    let (learners, _) = world.learners_of(&link, 1).await;
    world.give_in_exam(learners[0], 0, 3.0).await;
    world.stop(&link).await;
    world.end_exam().await;
    world.sync().await;
    world.sync_after(LONG).await;
    assert_eq!(world.take_received(), []);
    world.start(&link).await;
    world.sync().await;
    assert_eq!(world.take_points(), [Some(3.0)]);
}

#[tokio::test]
async fn exam_scores_go_before_many_scores_of_a_course() {
    let mut world = World::new().await;
    world.config.syncer_requests_per_minute = 6.try_into().unwrap();
    let (many, _) = world.learners_of(&world.course_link(1), 12).await;
    for user in many {
        world.give(user, 0, 5.0).await;
    }
    let (learners, _) = world.learners_of(&world.exam_link(2), 1).await;
    world.give_in_exam(learners[0], 0, 3.0).await;
    world.end_exam().await;
    world.sync().await;
    assert_eq!(world.take_received()[0].column, 2);
    world.sync_after(SHORT).await;
    assert!(!world.take_received().is_empty());
}
