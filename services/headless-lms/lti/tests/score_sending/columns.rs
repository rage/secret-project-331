//! Whose column a score goes to.

use super::*;

#[tokio::test]
async fn another_links_column_gets_no_scores() {
    let world = World::new().await;
    let link = world.exam_link(1);
    world.own_column(2, "someone else's");
    let wrong = Link {
        column: 2,
        ..link.clone()
    };
    let (learners, _) = world.learners_of(&wrong, 1).await;
    let user = learners[0];
    world.give_in_exam(user, 0, 3.0).await;
    world.end_exam().await;
    world.sync().await;
    world.sync_after(LONG).await;
    assert_eq!(world.take_received(), []);
    assert_ne!(world.seen(user).await, Some(Seen::Sent));

    // The next launch that names the right one.
    world.open(user, &link).await;
    world.sync().await;
    assert_eq!(world.grade(1, user), Some(Some(3.0)));

    // Afterwards a wrong one neither moves nor stops the scores.
    world.open(user, &wrong).await;
    world.give_in_exam(user, 1, 4.0).await;
    world.sync_after(SHORT).await;
    world.give_in_exam(user, 1, 5.0).await;
    world.sync_after(SHORT).await;
    assert_eq!(world.grade(1, user), Some(Some(8.0)));
    assert_eq!(world.grade(2, user), None);
}

#[tokio::test]
async fn a_column_named_during_a_request_moves_no_scores() {
    let world = World::new().await;
    let link = world.course_link(1);
    world.own_column(2, "someone else's");
    let (learners, _) = world.learners_of(&link, 1).await;
    world.give(learners[0], 0, 3.0).await;
    let wrong = Link { column: 2, ..link };
    world
        .sync_while(async {
            world.launch(&wrong).await;
        })
        .await;
    world.give(learners[0], 0, 4.0).await;
    world.sync_after(SHORT).await;
    assert_eq!(world.grade(1, learners[0]), Some(Some(4.0)));
    assert_eq!(world.grade(2, learners[0]), None);
}

#[tokio::test]
async fn a_launch_without_a_column_stops_no_scores() {
    let world = World::new().await;
    let link = world.course_link(1);
    let (learners, _) = world.learners_of(&link, 1).await;
    world.sync().await;
    world.launch_naming(&link, None).await;
    world.give(learners[0], 0, 3.0).await;
    world.sync_after(SHORT).await;
    assert_eq!(world.grade(1, learners[0]), Some(Some(3.0)));
}

#[tokio::test]
async fn a_new_column_gets_everyones_scores() {
    let world = World::new().await;
    let link = world.course_link(1);
    let (learners, _) = world.learners_of(&link, 2).await;
    for user in &learners {
        world.give(*user, 0, 3.0).await;
    }
    world.sync().await;
    world.remove_column(1);
    world.give(learners[0], 0, 4.0).await;
    world.sync_after(SHORT).await;
    world.sync_after(LONG).await;

    world.own_column(2, &link.name);
    world.open(learners[1], &Link { column: 2, ..link }).await;
    world.sync_after(LONG).await;
    assert_eq!(world.grade(2, learners[0]), Some(Some(4.0)));
    assert_eq!(world.grade(2, learners[1]), Some(Some(3.0)));
}

#[tokio::test]
async fn scores_wait_for_a_column() {
    let world = World::new().await;
    let link = world.exam_link(1);
    let user = world.learner().await;
    world.launch_naming(&link, None).await;
    world.give_in_exam(user, 0, 3.0).await;
    world.end_exam().await;
    world.sync().await;
    world.open(user, &link).await;
    world.sync().await;
    assert_eq!(world.take_points(), [Some(3.0)]);
}

#[tokio::test]
async fn a_column_that_cannot_be_read_holds_back_only_its_own_scores() {
    let world = World::new().await;
    let known = world.exam_link(1);
    let (first, _) = world.learners_of(&known, 1).await;
    world.give_in_exam(first[0], 0, 3.0).await;
    world.end_exam().await;
    world.sync().await;

    world.fail_reading_columns(Some(500));
    let (second, _) = world.learners_of(&world.exam_link(2), 1).await;
    world.give_in_exam(second[0], 0, 4.0).await;
    world.give_in_exam(first[0], 0, 2.0).await;
    world.sync_after(SHORT).await;
    world.sync_after(LONG).await;
    assert_eq!(world.grade(1, first[0]), Some(Some(2.0)));
    assert_eq!(world.grade(2, second[0]), None);
    assert_ne!(world.seen(second[0]).await, Some(Seen::GivenUp));

    world.fail_reading_columns(None);
    world.sync_after(LONG).await;
    assert_eq!(world.grade(2, second[0]), Some(Some(4.0)));
}

#[tokio::test]
async fn an_address_off_the_platforms_site_gets_no_request() {
    let world = World::new().await;
    let link = world.course_link(1);
    let (learners, _) = world.learners_of(&link, 1).await;
    world.sync().await;
    world.give(learners[0], 0, 3.0).await;
    // The same stub under another host, which the registration does not name.
    let elsewhere = world.column_url(1).replace("127.0.0.1", "localhost");
    let new = Link {
        name: "new".to_string(),
        ..link
    };
    world.own_column(1, "new");
    let (others, _) = world
        .learners_of(
            &Link {
                column: 3,
                ..new.clone()
            },
            1,
        )
        .await;
    world.launch_naming(&new, Some(&elsewhere)).await;
    world.give(others[0], 0, 5.0).await;
    world.sync_after(SHORT).await;
    world.sync_after(LONG).await;
    assert_eq!(world.grade(1, others[0]), None);
}
