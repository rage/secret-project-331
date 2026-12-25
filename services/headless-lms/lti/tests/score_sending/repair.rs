//! What the syncer finds and does without being told, and what it leaves alone.

use std::collections::BTreeSet;
use std::num::NonZeroU32;

use headless_lms_lti::delivery::syncer::SyncSummary;
use headless_lms_models::exercises;
use headless_lms_models::library::user_exercise_state_updater::update_user_exercise_state;
use headless_lms_models::lti::exam_scores::{self, ExamLink};
use headless_lms_models::lti::failure_digest;
use headless_lms_models::lti::lti_platform_resource_links::{
    self, LtiLineItemProblem, LtiLineItemStatus,
};
use headless_lms_models::lti::lti_score_changes::{self, ScoreChangeKind};
use headless_lms_models::lti::lti_service_calls::{LtiPlatformService, LtiServiceCallPageRow};
use headless_lms_models::teacher_grading_decisions::{self, TeacherDecisionType};
use headless_lms_models::user_exercise_states::{self, UserExerciseState, UserExerciseStateUpdate};

use super::*;

/// Enough for the daily look at a score.
const DAY: Duration = Duration::hours(27);

/// The only link to the exam, as staff see it.
async fn exam_link_of(world: &World) -> ExamLink {
    let mut links = exam_scores::get_links(&mut *world.conn().await, world.exam.id)
        .await
        .unwrap();
    assert_eq!(links.len(), 1);
    links.remove(0)
}

/// How many times the platform has been asked about a column.
async fn column_checks(world: &World) -> usize {
    let calls = world.calls().await;
    let is_check = |call: &&LtiServiceCallPageRow| call.service == LtiPlatformService::LineItems;
    calls.iter().filter(is_check).count()
}

#[tokio::test]
async fn a_wrong_column_is_found_before_there_is_a_score() {
    let world = World::new().await;
    let link = world.exam_link(1);
    world.own_column(1, "another");
    world.open_as_staff(world.user().await, &link).await;
    world.sync().await;
    let seen = exam_link_of(&world).await;
    assert_eq!(
        seen.line_item_problem,
        Some(LtiLineItemProblem::AnotherLink)
    );

    // Everyone else who opens it causes no other check until a day has passed.
    let (learners, _) = world.learners_of(&link, 5).await;
    tokio::join!(world.pass(), world.pass());
    world.sync_after(Duration::hours(12)).await;
    assert_eq!(column_checks(&world).await, 1);
    world.own_column(1, &link.name);
    world.sync_after(DAY).await;
    assert_eq!(column_checks(&world).await, 2);
    let seen = exam_link_of(&world).await;
    assert_eq!(seen.line_item, LtiLineItemStatus::Confirmed);

    // Only the look at the column came early.
    world.give_in_exam(learners[0], 0, 3.0).await;
    world.sync_after(DAY).await;
    assert_eq!(world.take_received(), []);
    world.end_exam().await;
    world.sync().await;
    assert_eq!(world.take_points(), [Some(3.0)]);
}

#[tokio::test]
async fn an_unanswered_early_check_is_repeated_hourly_and_delays_no_score() {
    let world = World::new().await;
    let link = world.exam_link(1);
    world.fail_reading_columns(Some(503));
    // The launches succeed without asking the platform.
    let (learners, _) = world.learners_of(&link, 5).await;
    assert_eq!(world.calls().await, []);
    for _ in 0..10 {
        world.sync_after(Duration::minutes(5)).await;
    }
    assert_eq!(column_checks(&world).await, 1);
    world.sync_after(Duration::minutes(20)).await;
    assert_eq!(column_checks(&world).await, 2);

    world.fail_reading_columns(None);
    world.give_in_exam(learners[0], 0, 3.0).await;
    world.end_exam().await;
    world.sync().await;
    assert_eq!(world.take_points(), [Some(3.0)]);
}

#[tokio::test]
async fn early_checks_leave_a_failing_platform_alone() {
    let world = World::new().await;
    world.fail_reading_columns(Some(503));
    for column in 1..=8 {
        world.learners_of(&world.course_link(column), 1).await;
    }
    for _ in 0..10 {
        world.sync().await;
    }
    // The failures in a row that pause a platform.
    assert_eq!(column_checks(&world).await, 5);
}

#[tokio::test]
async fn a_column_that_would_get_no_scores_is_not_checked() {
    let world = World::new().await;
    world.send_exam_scores(false).await;
    world.learners_of(&world.exam_link(1), 1).await;
    let stopped = world.course_link(2);
    world.launch(&stopped).await;
    world.stop(&stopped).await;
    world.learners_of(&stopped, 1).await;
    world.sync().await;
    world.sync_after(DAY).await;
    assert_eq!(world.calls().await, []);

    world.send_exam_scores(true).await;
    world.start(&stopped).await;
    world.sync().await;
    assert_eq!(column_checks(&world).await, 2);
}

/// The learner's state in the first exercise of the course.
async fn state_of(world: &World, user: Uuid) -> UserExerciseState {
    let conn = &mut *world.conn().await;
    let exercise = exercises::get_by_id(conn, world.exercises[0])
        .await
        .unwrap();
    user_exercise_states::get_users_current_by_exercise(conn, user, &exercise)
        .await
        .unwrap()
}

#[tokio::test]
async fn the_daily_look_sends_a_change_that_nothing_noted() {
    let world = World::new().await;
    let (learners, _) = world.learners_of(&world.course_link(1), 1).await;
    world.give(learners[0], 0, 5.0).await;
    world.sync().await;
    world.take_received();
    let state = state_of(&world, learners[0]).await;
    user_exercise_states::update(
        &mut *world.conn().await,
        UserExerciseStateUpdate {
            id: state.id,
            score_given: Some(8.0),
            activity_progress: state.activity_progress,
            reviewing_stage: state.reviewing_stage,
            grading_progress: state.grading_progress,
        },
    )
    .await
    .unwrap();
    world.sync_after(LONG).await;
    assert_eq!(world.take_received(), []);
    world.sync_after(DAY).await;
    assert_eq!(world.take_points(), [Some(8.0)]);
    world.sync_after(DAY).await;
    assert_eq!(world.take_received(), []);
}

/// Whatever empties the tables here by mistake must not empty a gradebook.
#[tokio::test]
async fn points_that_are_gone_without_a_cause_stay_on_the_platform() {
    let world = World::new().await;
    let (learners, id) = world.learners_of(&world.course_link(1), 1).await;
    world.give(learners[0], 0, 5.0).await;
    world.sync().await;
    world.take_received();
    let state = state_of(&world, learners[0]).await;
    user_exercise_states::delete_for_testing(&mut *world.conn().await, state.id)
        .await
        .unwrap();
    for _ in 0..3 {
        world.sync_after(DAY).await;
    }
    world.open(learners[0], &world.course_link(1)).await;
    world.sync().await;
    assert_eq!(world.take_received(), []);
    assert_eq!(world.grade(1, learners[0]), Some(Some(5.0)));

    world.send_again(id, None).await;
    world.sync().await;
    assert_eq!(world.grade(1, learners[0]), Some(None));
}

#[tokio::test]
async fn an_exam_score_leaves_when_the_exam_ends_without_anyone_doing_anything() {
    let world = World::new().await;
    let (learners, _) = world.learners_of(&world.exam_link(1), 1).await;
    world.give_in_exam(learners[0], 0, 3.0).await;
    world.set_exam_end(Utc::now() + Duration::minutes(90)).await;
    world.sync().await;
    world.sync_after(Duration::minutes(80)).await;
    assert_eq!(world.take_received(), []);
    world.sync_after(Duration::minutes(16)).await;
    assert_eq!(world.take_points(), [Some(3.0)]);
}

#[tokio::test]
async fn an_outage_of_weeks_gives_nothing_up() {
    let world = World::new().await;
    let (learners, _) = world.learners_of(&world.exam_link(1), 12).await;
    for learner in &learners {
        world.give_in_exam(*learner, 0, 3.0).await;
    }
    world.end_exam().await;
    world.go_down(Some((503, "")));
    for _ in 0..60 {
        world.sync_after(LONG).await;
    }
    for learner in &learners {
        let seen = world.seen(*learner).await.unwrap();
        assert!(matches!(seen, Seen::Waiting | Seen::Retrying), "{seen:?}");
    }
    world.go_down(None);
    world.take_received();
    world.sync_after(LONG).await;
    world.sync_after(LONG).await;
    assert_eq!(world.take_received().len(), learners.len());
}

/// The platform may have the later points, whatever it answered.
#[tokio::test]
async fn points_that_go_back_after_an_unknown_answer_are_sent_again() {
    let world = World::new().await;
    let (learners, _) = world.learners_of(&world.course_link(1), 1).await;
    world.give(learners[0], 0, 5.0).await;
    world.sync().await;
    world.answer(1, Answer::StoresAndFails(504));
    world.give(learners[0], 0, 8.0).await;
    world.sync().await;
    assert_eq!(world.grade(1, learners[0]), Some(Some(8.0)));
    world.answer(1, Answer::Accepts);
    world.give(learners[0], 0, 5.0).await;
    world.sync_after(LONG).await;
    assert_eq!(world.grade(1, learners[0]), Some(Some(5.0)));
}

#[tokio::test]
async fn a_launch_sends_what_was_earned_before() {
    let world = World::new().await;
    let learner = world.learner().await;
    world.give(learner, 0, 6.0).await;
    world.open(learner, &world.course_link(1)).await;
    world.sync().await;
    assert_eq!(world.take_points(), [Some(6.0)]);
}

#[tokio::test]
async fn a_launch_sends_no_exam_score_that_the_platform_has() {
    let world = World::new().await;
    let link = world.exam_link(1);
    let (learners, _) = world.learners_of(&link, 1).await;
    world.give_in_exam(learners[0], 0, 3.0).await;
    world.end_exam().await;
    world.sync().await;
    assert_eq!(world.take_points(), [Some(3.0)]);
    world.open(learners[0], &link).await;
    world.sync().await;
    assert_eq!(world.take_received(), []);
}

/// Platforms refuse the scores of teachers who try the exam.
#[tokio::test]
async fn the_refused_scores_of_staff_are_not_retried_and_hold_back_nobody() {
    let world = World::new().await;
    let link = world.exam_link(1);
    let mut staff = Vec::new();
    for _ in 0..7 {
        let user = world.learner().await;
        world.open_as_staff(user, &link).await;
        world.give_in_exam(user, 0, 3.0).await;
        staff.push(user);
    }
    world.end_exam().await;
    world.answer(1, Answer::Refuses(400));
    world.sync().await;
    // Finding the column may make the first one due again.
    let tried: BTreeSet<String> = world.take_received().into_iter().map(|it| it.sub).collect();
    assert_eq!(tried.len(), staff.len());
    for user in &staff {
        assert_eq!(world.seen(*user).await, Some(Seen::GivenUp));
    }
    world.sync_after(DAY).await;
    assert_eq!(world.take_received(), []);
    let told = failure_digest::get_failing_links(&mut *world.conn().await, Utc::now())
        .await
        .unwrap();
    assert!(
        told.iter()
            .all(|link| link.registration_id != world.registration)
    );

    world.answer(1, Answer::Accepts);
    let learner = world.learner().await;
    world.open(learner, &link).await;
    world.give_in_exam(learner, 0, 2.0).await;
    world.sync().await;
    assert_eq!(world.take_points(), [Some(2.0)]);

    // Now the platform counts one of them as a learner.
    world.open(staff[0], &link).await;
    world.sync().await;
    assert_eq!(world.take_points(), [Some(3.0)]);
}

#[tokio::test]
async fn a_link_that_refuses_everyone_leaves_the_requests_to_others() {
    let mut world = World::new().await;
    world.config.syncer_requests_per_minute = NonZeroU32::new(30).unwrap();
    let (refused, fine) = (world.course_link(1), world.course_link(2));
    world.answer(1, Answer::Refuses(403));
    let (learners, _) = world.learners_of(&refused, 40).await;
    for learner in &learners {
        world.give(*learner, 0, 1.0).await;
    }
    let (others, _) = world.learners_of(&fine, 5).await;
    for learner in &others {
        world.give(*learner, 0, 2.0).await;
    }
    world.sync().await;
    let received = world.take_received();
    let count = |column| {
        let of_column = |received: &&Received| received.column == column;
        received.iter().filter(of_column).count()
    };
    assert_eq!((count(1), count(2)), (5, 5));

    // Every score arrives once the platform takes them.
    world.answer(1, Answer::Accepts);
    for _ in 0..4 {
        world.sync_after(LONG).await;
    }
    for learner in &learners {
        assert_eq!(world.grade(1, *learner), Some(Some(1.0)));
    }
}

/// A 400 says that the learner is not enrolled there, which staff can mend.
#[tokio::test]
async fn a_learners_score_is_tried_again_after_a_400_or_422() {
    let world = World::new().await;
    let (learners, _) = world.learners_of(&world.exam_link(1), 1).await;
    world.give_in_exam(learners[0], 0, 3.0).await;
    world.end_exam().await;
    for status in [400, 422] {
        world.answer(1, Answer::Refuses(status));
        world.sync_after(LONG).await;
        assert_eq!(world.take_received().len(), 1, "{status}");
        assert_eq!(world.seen(learners[0]).await, Some(Seen::Retrying));
    }
    world.answer(1, Answer::Accepts);
    world.sync_after(LONG).await;
    assert_eq!(world.take_points(), [Some(3.0)]);
}

#[tokio::test]
async fn sending_again_reaches_everyone_who_was_given_up() {
    let world = World::new().await;
    let (learners, id) = world.learners_of(&world.exam_link(1), 3).await;
    for learner in &learners {
        world.give_in_exam(*learner, 0, 3.0).await;
    }
    world.end_exam().await;
    world.answer(1, Answer::Refuses(400));
    for _ in 0..40 {
        world.sync_after(LONG).await;
    }
    for learner in &learners {
        assert_eq!(world.seen(*learner).await, Some(Seen::GivenUp));
    }
    world.take_received();
    world.answer(1, Answer::Accepts);
    world.send_again(id, None).await;
    world.sync().await;
    assert_eq!(world.take_received().len(), 3);
}

#[tokio::test]
async fn staff_see_why_a_link_has_no_column() {
    let world = World::new().await;
    let link = world.exam_link(1);
    let (learners, id) = world.learners_of(&link, 1).await;
    world.give_in_exam(learners[0], 0, 3.0).await;
    world.end_exam().await;
    let set_scopes = async |scopes: &str| {
        lti_platform_resource_links::edit_for_testing(&mut *world.conn().await, id, |it| {
            it.ags_scopes = vec![scopes.to_string()];
            it.line_item_checked_at = None;
            it.line_item_problem = None;
        })
        .await
        .unwrap();
    };
    use LtiLineItemProblem::{AnotherLink, Gone, NoOwner, NoScope};
    for problem in [NoScope, NoOwner, AnotherLink, Gone] {
        match problem {
            NoScope => set_scopes("score").await,
            NoOwner => {
                let read = "https://purl.imsglobal.org/spec/lti-ags/scope/lineitem.readonly";
                set_scopes(read).await;
                world.own_column(1, "");
            }
            AnotherLink => world.own_column(1, "another"),
            _ => world.remove_column(1),
        }
        world.sync_after(DAY).await;
        let seen = exam_link_of(&world).await;
        assert_eq!(seen.line_item, LtiLineItemStatus::Named);
        assert_eq!(seen.line_item_problem, Some(problem));
        assert_eq!(world.seen(learners[0]).await, Some(Seen::Waiting));
    }
    assert_eq!(world.take_received(), []);

    world.own_column(1, &link.name);
    world.sync_after(DAY).await;
    let seen = exam_link_of(&world).await;
    assert_eq!(seen.line_item, LtiLineItemStatus::Confirmed);
    assert_eq!(seen.line_item_problem, None);
    assert_eq!(world.take_points(), [Some(3.0)]);
}

/// Staff may have set the column's maximum on the platform. Only the score says ours.
#[tokio::test]
async fn nothing_changes_the_maximum_of_a_column() {
    let world = World::new().await;
    let (learners, _) = world.learners_of(&world.course_link(1), 1).await;
    world.give(learners[0], 0, 5.0).await;
    world.sync().await;
    exercises::edit_for_testing(&mut *world.conn().await, world.exercises[1], |it| {
        it.score_maximum = 30;
    })
    .await
    .unwrap();
    world.sync_after(DAY).await;
    let maximums: Vec<_> = world.take_received().iter().map(|it| it.maximum).collect();
    assert_eq!(maximums, [Some(20.0), Some(40.0)]);
    for call in world.calls().await {
        let is_score = call.url.ends_with("/scores") || call.url.ends_with("/token");
        let expected = if is_score { "POST" } else { "GET" };
        assert_eq!(call.http_method, expected, "{}", call.url);
    }
}

/// A peer review changes the points of its giver first and then of its receiver, and publishing the grades
/// of an exam changes those of many.
#[tokio::test]
async fn opposite_changes_of_two_learners_do_not_wait_for_each_other() {
    let world = World::new().await;
    let (course, exam) = (world.course_link(1), world.exam_link(2));
    let learners = [world.learner().await, world.learner().await];
    let mut decisions = Vec::new();
    for (index, learner) in learners.into_iter().enumerate() {
        world.open(learner, &course).await;
        world.open(learner, &exam).await;
        let mut conn = world.conn().await;
        for exercise in [index, 1 - index] {
            let state = user_exercise_states::get_or_create_user_exercise_state(
                &mut conn,
                learner,
                world.exercises[exercise],
                Some(world.course),
                None,
            )
            .await
            .unwrap();
            decisions.push((exercise, state.id));
        }
    }
    let mut transactions = [
        world.pool.begin().await.unwrap(),
        world.pool.begin().await.unwrap(),
    ];
    // One after another on purpose: a step that waited for the other transaction would hang.
    let changes = async {
        for (exercise, state) in decisions {
            let tx = &mut transactions[exercise];
            teacher_grading_decisions::upsert_by_state_id_and_exercise_id(
                tx,
                state,
                world.exercises[exercise],
                TeacherDecisionType::CustomPoints,
                1.0,
                None,
                None,
                false,
            )
            .await
            .unwrap();
            update_user_exercise_state(tx, state).await.unwrap();
        }
        for (transaction, learner) in [(0, 0), (1, 1), (0, 1), (1, 0)] {
            let tx = &mut transactions[transaction];
            let changed = ScoreChangeKind::Changed;
            lti_score_changes::exam_result_changed(tx, world.exam.id, learners[learner], changed)
                .await
                .unwrap();
        }
    };
    tokio::time::timeout(std::time::Duration::from_secs(20), changes)
        .await
        .expect("a change waited for the other one");
    for transaction in transactions {
        transaction.commit().await.unwrap();
    }
    world.sync().await;
    for learner in learners {
        assert_eq!(world.grade(1, learner), Some(Some(2.0)));
    }
}

/// The platform reads the column but does not know the learner.
#[tokio::test]
async fn a_column_that_is_found_again_starts_no_given_up_score_over() {
    let world = World::new().await;
    let link = world.course_link(1);
    let (unknown, _) = world.learners_of(&link, 1).await;
    world.give(unknown[0], 0, 1.0).await;
    world.answer(1, Answer::Refuses(404));
    for _ in 0..12 {
        world.sync_after(DAY).await;
    }
    assert_eq!(world.seen_in_course().await, (0, 1));
    world.answer(1, Answer::Accepts);
    world.take_received();
    let (known, _) = world.learners_of(&link, 1).await;
    world.give(known[0], 0, 2.0).await;
    world.sync_after(DAY).await;
    assert_eq!(world.take_points(), [Some(2.0)]);
    assert_eq!(world.seen_in_course().await, (0, 1));
}

#[tokio::test]
async fn a_refusal_by_a_platform_that_works_again_pauses_nothing() {
    let world = World::new().await;
    let (refused, fine) = (world.exam_link(1), world.course_link(2));
    let (learners, _) = world.learners_of(&refused, 1).await;
    let (others, _) = world.learners_of(&fine, 1).await;
    world.give_in_exam(learners[0], 0, 1.0).await;
    world.end_exam().await;
    world.go_down(Some((503, "")));
    for _ in 0..8 {
        world.sync_after(LONG).await;
    }
    world.go_down(None);
    world.answer(1, Answer::Refuses(400));
    world.sync_after(LONG).await;

    // The failures of the outage are forgotten, so the platform's next one does not pause it.
    world.answer(1, Answer::Refuses(500));
    world.give(others[0], 0, 2.0).await;
    world.take_received();
    world.sync_after(LONG).await;
    let received = world.take_received();
    let columns: Vec<u32> = received.iter().map(|score| score.column).collect();
    assert_eq!(columns, [1, 2]);
}

#[tokio::test]
async fn a_published_grade_is_sent_to_a_learner_who_answered_nothing() {
    let world = World::new().await;
    world
        .exam
        .grade_manually(&mut *world.conn().await, true)
        .await;
    let (learners, _) = world.learners_of(&world.exam_link(1), 2).await;
    world.end_exam().await;
    world.sync().await;
    let decide = async |hidden| {
        let conn = &mut *world.conn().await;
        world.exam.decide(conn, learners[0], 0, 0.0, hidden).await;
    };
    decide(true).await;
    world.sync_after(DAY).await;
    assert_eq!(world.take_received(), []);
    decide(false).await;
    world.sync().await;
    assert_eq!(world.take_points(), [Some(0.0)]);
    assert_eq!(world.grade(1, learners[1]), None);
}

/// Confirming the column asks for everyone's scores, which must not include the one that has just been sent.
#[tokio::test]
async fn the_first_score_of_a_link_is_sent_once() {
    let one = |sent, failed, given_up| SyncSummary {
        sent,
        failed,
        given_up,
        rested: 0,
    };
    for (answer, expected) in [
        (Answer::Refuses(410), one(0, 0, 1)),
        (Answer::Refuses(500), one(0, 1, 0)),
        (Answer::Accepts, one(1, 0, 0)),
    ] {
        let world = World::new().await;
        let (learners, id) = world.learners_of(&world.course_link(1), 1).await;
        world.give(learners[0], 0, 3.0).await;
        world.answer(1, answer);
        let summary = world.syncer().run_once(Some(world.registration)).await;
        assert_eq!(summary.unwrap(), expected);
        world.sync().await;
        assert_eq!(world.take_points(), [Some(3.0)]);

        world.answer(1, Answer::Accepts);
        world.send_again(id, None).await;
        world.sync().await;
        assert_eq!(world.take_points(), [Some(3.0)]);
        assert_eq!(world.seen_in_course().await, (0, 0));
    }
}
