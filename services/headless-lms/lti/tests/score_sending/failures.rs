//! What happens to scores when a platform fails.

use super::*;

/// Lets time pass until every score that can be sent has been.
async fn wait_out(world: &World) {
    for _ in 0..8 {
        world.sync_after(LONG).await;
    }
}

#[tokio::test]
async fn a_failed_score_is_tried_ever_less_often_until_it_arrives() {
    let world = World::new().await;
    let (learners, _) = world.learners_of(&world.exam_link(1), 1).await;
    world.give_in_exam(learners[0], 0, 3.0).await;
    world.end_exam().await;
    world.answer(1, Answer::Refuses(500));
    world.sync().await;
    world.sync().await;
    assert_eq!(world.take_received().len(), 1);
    assert_eq!(world.seen(learners[0]).await, Some(Seen::Retrying));

    // A day of passes every quarter of an hour.
    for _ in 0..96 {
        world.sync_after(Duration::minutes(15)).await;
    }
    let tried = world.take_received().len();
    assert!((4..=14).contains(&tried), "{tried}");

    world.answer(1, Answer::Accepts);
    world.sync_after(LONG).await;
    assert_eq!(world.take_points(), [Some(3.0)]);
    assert_eq!(world.seen(learners[0]).await, Some(Seen::Sent));
}

#[tokio::test]
async fn a_score_refused_for_a_week_is_given_up_until_staff_send_it_again() {
    let world = World::new().await;
    let (learners, id) = world.learners_of(&world.exam_link(1), 1).await;
    world.give_in_exam(learners[0], 0, 3.0).await;
    world.end_exam().await;
    world.answer(1, Answer::Refuses(403));
    world.sync().await;
    for _ in 0..20 {
        world.sync_after(LONG).await;
        assert_eq!(world.seen(learners[0]).await, Some(Seen::Retrying));
    }
    for _ in 0..8 {
        world.sync_after(LONG).await;
    }
    assert_eq!(world.seen(learners[0]).await, Some(Seen::GivenUp));
    world.take_received();
    world.answer(1, Answer::Accepts);
    world.sync_after(LONG).await;
    assert_eq!(world.take_received(), []);

    world.send_again(id, Some(learners[0])).await;
    world.sync().await;
    assert_eq!(world.take_points(), [Some(3.0)]);
    assert_eq!(world.seen(learners[0]).await, Some(Seen::Sent));
}

#[tokio::test]
async fn a_launch_sends_a_given_up_score_again() {
    let world = World::new().await;
    let link = world.course_link(1);
    let (learners, _) = world.learners_of(&link, 1).await;
    world.give(learners[0], 0, 3.0).await;
    world.answer(1, Answer::Refuses(413));
    world.sync().await;
    assert_eq!(world.seen_in_course().await, (0, 1));
    world.answer(1, Answer::Accepts);
    world.open(learners[0], &link).await;
    world.sync_after(SHORT).await;
    assert_eq!(world.grade(1, learners[0]), Some(Some(3.0)));
    assert_eq!(world.seen_in_course().await, (0, 0));
}

#[tokio::test]
async fn points_that_arrived_although_the_platform_failed_are_corrected() {
    let world = World::new().await;
    let (learners, _) = world.learners_of(&world.course_link(1), 2).await;
    let [back, reset] = learners[..] else {
        unreachable!()
    };
    world.give(back, 0, 2.0).await;
    world.sync().await;
    world.answer(1, Answer::StoresAndFails(500));
    world.give(back, 0, 9.0).await;
    world.sync_after(SHORT).await;
    world.give(reset, 0, 8.0).await;
    world.sync_after(LONG).await;
    assert_eq!(world.grade(1, back), Some(Some(9.0)));
    assert_eq!(world.grade(1, reset), Some(Some(8.0)));

    world.answer(1, Answer::Accepts);
    world.give(back, 0, 2.0).await;
    world.reset_exercise(reset, 0).await;
    world.sync_after(LONG).await;
    assert_eq!(world.grade(1, back), Some(Some(2.0)));
    assert_eq!(world.grade(1, reset), Some(None));
}

#[tokio::test]
async fn a_syncer_that_dies_while_sending_loses_nothing() {
    let world = World::new().await;
    let (learners, _) = world.learners_of(&world.course_link(1), 1).await;
    world.give(learners[0], 0, 2.0).await;
    world.crash_while_sending().await;
    assert_eq!(world.grade(1, learners[0]), Some(Some(2.0)));
    // Nobody has recorded that these points arrived.
    world.reset_exercise(learners[0], 0).await;
    world.sync_after(LONG).await;
    assert_eq!(world.grade(1, learners[0]), Some(None));

    world.give(learners[0], 0, 3.0).await;
    world.later(SHORT).await;
    world.crash_while_sending().await;
    world.sync_after(LONG).await;
    assert_eq!(world.grade(1, learners[0]), Some(Some(3.0)));
    world.take_received();
    world.sync_after(LONG).await;
    assert_eq!(world.take_received(), []);
}

#[tokio::test]
async fn a_refused_score_holds_back_no_other() {
    let world = World::new().await;
    let refused = world.exam_link(1);
    let (first, _) = world.learners_of(&refused, 1).await;
    let (second, _) = world.learners_of(&world.exam_link(2), 1).await;
    for user in first.iter().chain(&second) {
        world.give_in_exam(*user, 0, 3.0).await;
    }
    world.end_exam().await;
    for status in [403, 413, 500] {
        world.answer(1, Answer::Refuses(status));
        world
            .give_in_exam(second[0], 1, status as f32 / 100.0)
            .await;
        world.open(first[0], &refused).await;
        world.sync_after(LONG).await;
        let points = 3.0 + f64::from(status as f32 / 100.0);
        let grade = world.grade(2, second[0]).unwrap().unwrap();
        assert!((grade - points).abs() < 0.01, "{status}: {grade}");
    }
    assert_eq!(world.grade(1, first[0]), None);
}

#[tokio::test]
async fn a_conflicting_time_is_tried_again() {
    let world = World::new().await;
    let (learners, _) = world.learners_of(&world.course_link(1), 1).await;
    world.give(learners[0], 0, 3.0).await;
    world.answer(1, Answer::Refuses(409));
    world.sync().await;
    world.answer(1, Answer::Accepts);
    world.sync_after(LONG).await;
    assert_eq!(world.grade(1, learners[0]), Some(Some(3.0)));
}

#[tokio::test]
async fn a_platform_that_asks_to_wait_is_left_alone() {
    let world = World::new().await;
    let link = world.course_link(1);
    world.use_link(&link).await;
    let (learners, _) = world.learners_of(&link, 3).await;
    for user in &learners {
        world.give(*user, 0, 3.0).await;
    }
    world.go_down(Some((429, "3600")));
    world.sync().await;
    world.sync().await;
    assert_eq!(world.take_received().len(), 1);
    world.go_down(None);
    world.sync().await;
    assert_eq!(world.take_received(), []);
    wait_out(&world).await;
    for user in learners {
        assert_eq!(world.grade(1, user), Some(Some(3.0)));
    }
}

#[tokio::test]
async fn a_platform_that_is_down_gets_few_requests_and_then_every_score() {
    let world = World::new().await;
    let link = world.exam_link(1);
    world.end_exam().await;
    world.use_link(&link).await;
    let (learners, _) = world.learners_of(&link, 12).await;
    for user in &learners {
        world.give_in_exam(*user, 0, 3.0).await;
    }
    world.go_down(Some((503, "")));
    for _ in 0..24 {
        world.sync_after(Duration::seconds(10)).await;
    }
    let tried = world.take_received().len();
    assert!((1..=6).contains(&tried), "{tried}");
    for user in &learners {
        assert_ne!(world.seen(*user).await, Some(Seen::GivenUp));
    }
    for _ in 0..24 {
        world.sync_after(Duration::hours(1)).await;
    }
    world.go_down(None);
    wait_out(&world).await;
    for user in learners {
        assert_eq!(world.grade(1, user), Some(Some(3.0)));
        assert_eq!(world.seen(user).await, Some(Seen::Sent));
    }
}

#[tokio::test]
async fn no_more_requests_are_made_than_allowed() {
    let mut world = World::new().await;
    world.config.syncer_requests_per_minute = 5.try_into().unwrap();
    let (learners, _) = world.learners_of(&world.course_link(1), 8).await;
    for user in &learners {
        world.give(*user, 0, 3.0).await;
    }
    world.sync().await;
    world.sync().await;
    let sent = world.take_received().len();
    assert!((1..=5).contains(&sent), "{sent}");
    for _ in 0..5 {
        world.sync_after(SHORT).await;
    }
    for user in learners {
        assert_eq!(world.grade(1, user), Some(Some(3.0)));
    }
}

#[tokio::test]
async fn syncers_side_by_side_send_each_score_once() {
    let world = World::new().await;
    let (learners, _) = world.learners_of(&world.course_link(1), 8).await;
    for user in &learners {
        world.give(*user, 0, 3.0).await;
    }
    tokio::join!(world.pass(), world.pass(), world.pass());
    world.sync_after(SHORT).await;
    assert_eq!(world.take_received().len(), 8);
}
