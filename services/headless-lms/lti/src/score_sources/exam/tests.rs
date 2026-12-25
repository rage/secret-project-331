use chrono::{Duration, SubsecRound};
use headless_lms_models::exams::FINAL_AFTER_END;
use headless_lms_models::lti::exam_scores::test_exam::TestExam;
use headless_lms_models::lti::target::LtiTarget;
use headless_lms_models::test_helper::*;
use sqlx::Connection;

use super::*;

const GRADED: ExerciseGradingProgress = ExerciseGradingProgress::FullyGraded;

fn hours_from_now(hours: i64) -> Option<DateTime<Utc>> {
    Some(Utc::now() + Duration::hours(hours))
}

/// The learner opens the exam from a new platform.
async fn open(conn: &mut PgConnection, exam: TestExam, user: Uuid) {
    let registration = insert_lti_platform_registration(conn).await.id;
    insert_opened_lti_platform_link(conn, registration, LtiTarget::Exam(exam.id), &[user]).await;
}

/// A held score's reason is tested on its own, so when it is looked at again is left out here.
const HELD: ScoreOutcome = ScoreOutcome::Hold { until: None };

async fn outcome(conn: &mut PgConnection, exam: TestExam, user: Uuid) -> ScoreOutcome {
    match score(conn, exam.id, user).await.unwrap() {
        ScoreOutcome::Hold { .. } => HELD,
        outcome @ (ScoreOutcome::Send(_) | ScoreOutcome::KeepOr(_) | ScoreOutcome::Nothing) => {
            outcome
        }
    }
}

fn points(given: f64) -> ScoreOutcome {
    ScoreOutcome::Send(LearnerScore {
        points: Some(Points {
            given,
            maximum: 10.0,
        }),
        activity_progress: ActivityProgress::Completed,
        grading_progress: GradingProgress::FullyGraded,
    })
}

#[tokio::test]
async fn nothing_leaves_before_the_exam_has_ended() {
    insert_data!(:tx, :user, :org, :course, instance: _instance, course_module: _module, :chapter, :page);
    let exam = TestExam::insert(tx.as_mut(), org, course, page, chapter).await;
    open(tx.as_mut(), exam, user).await;
    exams::enroll(tx.as_mut(), exam.id, user, false)
        .await
        .unwrap();
    // The learner handed in long ago.
    let started_at = Utc::now() - Duration::hours(9);
    exams::update_exam_start_time(tx.as_mut(), exam.id, user, started_at)
        .await
        .unwrap();
    let ended_at = Utc::now() - Duration::hours(8);
    exams::update_exam_ended_at(tx.as_mut(), exam.id, user, ended_at)
        .await
        .unwrap();
    for exercise in 0..2 {
        exam.answer(tx.as_mut(), user, exercise, Some(1.25), GRADED)
            .await;
    }

    for grade_manually in [false, true] {
        exam.grade_manually(tx.as_mut(), grade_manually).await;
        if grade_manually {
            for exercise in 0..2 {
                exam.decide(tx.as_mut(), user, exercise, 1.25, false).await;
            }
        }
        // The learner's own time ran out hours ago, or outlasts the exam.
        for time_minutes in [60, 1_000_000] {
            exams::edit_for_testing(tx.as_mut(), exam.id, |it| it.time_minutes = time_minutes)
                .await
                .unwrap();
            for ends_at in [None, hours_from_now(1)] {
                exam.set_end(tx.as_mut(), ends_at).await;
                assert_eq!(
                    outcome(tx.as_mut(), exam, user).await,
                    HELD,
                    "manual: {grade_manually}, minutes: {time_minutes}, end: {ends_at:?}"
                );
            }
            exam.set_end(tx.as_mut(), hours_from_now(-1)).await;
            assert_eq!(outcome(tx.as_mut(), exam, user).await, points(2.5));
        }
    }

    // Not even that there is no score.
    exams::reset_progress_by_exam_id_and_user_id(tx.as_mut(), exam.id, user)
        .await
        .unwrap();
    exam.set_end(tx.as_mut(), hours_from_now(1)).await;
    assert_eq!(outcome(tx.as_mut(), exam, user).await, HELD);
}

#[tokio::test]
async fn an_answer_saved_as_the_exam_ends_is_part_of_the_score() {
    insert_data!(:tx, :user, :org, :course, instance: _instance, course_module: _module, :chapter, :page);
    let exam = TestExam::insert(tx.as_mut(), org, course, page, chapter).await;
    open(tx.as_mut(), exam, user).await;
    exam.answer(tx.as_mut(), user, 0, Some(4.0), GRADED).await;
    let ended_at = Utc::now() - Duration::seconds(5);
    exam.set_end(tx.as_mut(), Some(ended_at)).await;
    // PostgreSQL keeps microseconds.
    let until = (ended_at + FINAL_AFTER_END).trunc_subsecs(6);
    let held = score(tx.as_mut(), exam.id, user).await.unwrap();
    assert_eq!(held, ScoreOutcome::Hold { until: Some(until) });

    exam.answer(tx.as_mut(), user, 1, Some(6.0), GRADED).await;
    exam.set_end(tx.as_mut(), Some(Utc::now() - FINAL_AFTER_END))
        .await;
    assert_eq!(outcome(tx.as_mut(), exam, user).await, points(10.0));
}

#[tokio::test]
async fn a_manually_graded_exam_waits_until_every_answer_has_a_published_decision() {
    insert_data!(:tx, :user, :org, :course, instance: _instance, course_module: _module, :chapter, :page);
    let exam = TestExam::insert(tx.as_mut(), org, course, page, chapter).await;
    open(tx.as_mut(), exam, user).await;
    exam.grade_manually(tx.as_mut(), true).await;
    exam.set_end(tx.as_mut(), hours_from_now(-1)).await;
    // Points of automatic grading do not count.
    exam.answer(tx.as_mut(), user, 0, Some(4.0), GRADED).await;
    assert_eq!(outcome(tx.as_mut(), exam, user).await, HELD);
    exam.decide(tx.as_mut(), user, 0, 3.0, true).await;
    assert_eq!(outcome(tx.as_mut(), exam, user).await, HELD);
    exam.decide(tx.as_mut(), user, 0, 3.0, false).await;
    // The other exercise is not answered.
    assert_eq!(outcome(tx.as_mut(), exam, user).await, points(3.0));

    exam.answer(
        tx.as_mut(),
        user,
        1,
        None,
        ExerciseGradingProgress::PendingManual,
    )
    .await;
    assert_eq!(outcome(tx.as_mut(), exam, user).await, HELD);
    exam.decide(tx.as_mut(), user, 1, 5.5, false).await;
    assert_eq!(outcome(tx.as_mut(), exam, user).await, points(8.5));
    // A correction that is not published yet.
    exam.decide(tx.as_mut(), user, 1, 6.0, true).await;
    assert_eq!(outcome(tx.as_mut(), exam, user).await, HELD);
}

#[tokio::test]
async fn an_automatically_graded_exam_waits_for_grading_and_obeys_the_teacher() {
    insert_data!(:tx, :user, :org, :course, instance: _instance, course_module: _module, :chapter, :page);
    let exam = TestExam::insert(tx.as_mut(), org, course, page, chapter).await;
    open(tx.as_mut(), exam, user).await;
    exam.set_end(tx.as_mut(), hours_from_now(-1)).await;
    exam.answer(tx.as_mut(), user, 0, Some(0.1), GRADED).await;
    for progress in [
        ExerciseGradingProgress::Pending,
        ExerciseGradingProgress::PendingManual,
        ExerciseGradingProgress::Failed,
    ] {
        exam.answer(tx.as_mut(), user, 1, Some(0.2), progress).await;
        assert_eq!(outcome(tx.as_mut(), exam, user).await, HELD);
    }
    exam.answer(tx.as_mut(), user, 1, Some(0.2), GRADED).await;
    // Without the noise of adding single precision numbers.
    assert_eq!(outcome(tx.as_mut(), exam, user).await, points(0.3));

    exam.decide(tx.as_mut(), user, 1, 6.0, true).await;
    assert_eq!(outcome(tx.as_mut(), exam, user).await, HELD);
    exam.decide(tx.as_mut(), user, 1, 6.0, false).await;
    assert_eq!(outcome(tx.as_mut(), exam, user).await, points(6.1));
}

#[tokio::test]
async fn without_an_attempt_nothing_is_sent() {
    insert_data!(:tx, :user, :org, :course, instance: _instance, course_module: _module, :chapter, :page);
    let exam = TestExam::insert(tx.as_mut(), org, course, page, chapter).await;
    exam.set_end(tx.as_mut(), hours_from_now(-1)).await;
    assert_eq!(
        outcome(tx.as_mut(), exam, user).await,
        ScoreOutcome::Nothing
    );
    open(tx.as_mut(), exam, user).await;
    assert_eq!(
        outcome(tx.as_mut(), exam, user).await,
        ScoreOutcome::Nothing
    );
    for (is_teacher_testing, expected) in [(false, points(1.0)), (true, ScoreOutcome::Nothing)] {
        let mut savepoint = PgConnection::begin(tx.as_mut()).await.unwrap();
        exams::enroll(&mut savepoint, exam.id, user, is_teacher_testing)
            .await
            .unwrap();
        assert_eq!(
            outcome(&mut savepoint, exam, user).await,
            ScoreOutcome::Nothing
        );
        exam.answer(&mut savepoint, user, 0, Some(1.0), GRADED)
            .await;
        assert_eq!(outcome(&mut savepoint, exam, user).await, expected);
        savepoint.rollback().await.unwrap();
    }
}

/// `answered` and `decided` say what the learner and the teacher did, by exercise.
#[tokio::test]
async fn a_decision_counts_without_an_answer() {
    use ExamHoldReason::*;
    let hidden = |given| Some((given, true));
    let published = |given| Some((given, false));
    for (grade_manually, answered, decided, expected) in [
        (true, [false, false], [None, None], Ok(None)),
        (true, [false, false], [published(0.0), None], Ok(Some(0.0))),
        (true, [false, false], [hidden(0.0), None], Err(GradeHidden)),
        (
            true,
            [false, false],
            [published(0.0), hidden(0.0)],
            Err(GradeHidden),
        ),
        (true, [true, false], [published(3.0), None], Ok(Some(3.0))),
        (
            true,
            [true, false],
            [published(3.0), published(2.0)],
            Ok(Some(5.0)),
        ),
        (
            true,
            [true, false],
            [published(3.0), hidden(2.0)],
            Err(GradeHidden),
        ),
        (
            true,
            [true, false],
            [None, published(0.0)],
            Err(GradeMissing),
        ),
        (true, [true, false], [None, hidden(0.0)], Err(GradeHidden)),
        (false, [false, false], [published(0.0), None], Ok(Some(0.0))),
        (false, [false, false], [hidden(0.0), None], Err(GradeHidden)),
        // Automatic grading gives 1 point for an answer.
        (false, [true, false], [None, published(2.0)], Ok(Some(3.0))),
        (false, [true, false], [None, hidden(2.0)], Err(GradeHidden)),
    ] {
        insert_data!(:tx, :user, :org, :course, instance: _instance, course_module: _module, :chapter, :page);
        let case = format!("manual: {grade_manually}, {answered:?}, {decided:?}");
        let exam = TestExam::insert(tx.as_mut(), org, course, page, chapter).await;
        open(tx.as_mut(), exam, user).await;
        exam.grade_manually(tx.as_mut(), grade_manually).await;
        for exercise in 0..2 {
            if answered[exercise] {
                exam.answer(tx.as_mut(), user, exercise, Some(1.0), GRADED)
                    .await;
            }
            if let Some((given, hidden)) = decided[exercise] {
                exam.decide(tx.as_mut(), user, exercise, given, hidden)
                    .await;
            }
        }
        exam.set_end(tx.as_mut(), hours_from_now(1)).await;
        assert_eq!(reason(tx.as_mut(), exam, user).await, Some(NotEnded));
        exam.set_end(tx.as_mut(), hours_from_now(-1)).await;
        assert_eq!(
            reason(tx.as_mut(), exam, user).await,
            expected.err(),
            "{case}"
        );
        let sent = match expected {
            Ok(None) => ScoreOutcome::Nothing,
            Ok(Some(given)) => points(given),
            Err(_) => HELD,
        };
        assert_eq!(outcome(tx.as_mut(), exam, user).await, sent, "{case}");
    }

    // Not for a teacher who tries the exam.
    insert_data!(:tx, :user, :org, :course, instance: _instance, course_module: _module, :chapter, :page);
    let exam = TestExam::insert(tx.as_mut(), org, course, page, chapter).await;
    open(tx.as_mut(), exam, user).await;
    exam.set_end(tx.as_mut(), hours_from_now(-1)).await;
    exams::enroll(tx.as_mut(), exam.id, user, true)
        .await
        .unwrap();
    exam.decide(tx.as_mut(), user, 0, 0.0, false).await;
    assert_eq!(
        outcome(tx.as_mut(), exam, user).await,
        ScoreOutcome::Nothing
    );
}

async fn reason(conn: &mut PgConnection, exam: TestExam, user: Uuid) -> Option<ExamHoldReason> {
    let reasons = hold_reasons(conn, exam.id, &HashSet::from([user]))
        .await
        .unwrap();
    let is_held = outcome(conn, exam, user).await == HELD;
    assert_eq!(reasons.contains_key(&user), is_held);
    reasons.get(&user).copied()
}

#[tokio::test]
async fn a_held_score_has_the_first_reason_that_applies() {
    use ExamHoldReason::*;
    insert_data!(:tx, :user, :org, :course, instance: _instance, course_module: _module, :chapter, :page);
    let exam = TestExam::insert(tx.as_mut(), org, course, page, chapter).await;
    open(tx.as_mut(), exam, user).await;
    exam.answer(tx.as_mut(), user, 0, None, ExerciseGradingProgress::Pending)
        .await;
    exam.answer(tx.as_mut(), user, 1, Some(2.0), GRADED).await;
    for (ends_at, expected) in [
        (None, NoEndTime),
        (hours_from_now(1), NotEnded),
        (Some(Utc::now() - Duration::minutes(1)), JustEnded),
        (hours_from_now(-1), GradingUnfinished),
    ] {
        exam.set_end(tx.as_mut(), ends_at).await;
        assert_eq!(reason(tx.as_mut(), exam, user).await, Some(expected));
    }
    exam.grade_manually(tx.as_mut(), true).await;
    assert_eq!(reason(tx.as_mut(), exam, user).await, Some(GradeMissing));
    // The other answer still has no grade.
    exam.decide(tx.as_mut(), user, 1, 2.0, true).await;
    assert_eq!(reason(tx.as_mut(), exam, user).await, Some(GradeHidden));
    exam.decide(tx.as_mut(), user, 0, 1.0, false).await;
    exam.decide(tx.as_mut(), user, 1, 2.0, false).await;
    assert_eq!(reason(tx.as_mut(), exam, user).await, None);
}

#[tokio::test]
async fn the_reasons_of_many_learners_are_not_mixed() {
    insert_data!(:tx, user: waiting, :org, :course, instance: _instance, course_module: _module, :chapter, :page);
    insert_data!(tx: tx; user: ready);
    insert_data!(tx: tx; user: not_asked);
    let exam = TestExam::insert(tx.as_mut(), org, course, page, chapter).await;
    exam.set_end(tx.as_mut(), hours_from_now(-1)).await;
    for user in [waiting, ready, not_asked] {
        open(tx.as_mut(), exam, user).await;
        exam.answer(tx.as_mut(), user, 0, Some(1.0), GRADED).await;
    }
    exam.decide(tx.as_mut(), waiting, 0, 3.0, true).await;
    exam.decide(tx.as_mut(), not_asked, 0, 3.0, true).await;
    let reasons = hold_reasons(tx.as_mut(), exam.id, &HashSet::from([waiting, ready]))
        .await
        .unwrap();
    assert_eq!(
        reasons,
        HashMap::from([(waiting, ExamHoldReason::GradeHidden)])
    );
}

#[tokio::test]
async fn a_hidden_decision_holds_even_when_its_points_are_in_the_state() {
    insert_data!(:tx, :user, :org, :course, instance: _instance, course_module: _module, :chapter, :page);
    let exam = TestExam::insert(tx.as_mut(), org, course, page, chapter).await;
    open(tx.as_mut(), exam, user).await;
    exam.set_end(tx.as_mut(), hours_from_now(-1)).await;
    exam.answer(tx.as_mut(), user, 0, Some(1.0), GRADED).await;
    for grade_manually in [true, false] {
        exam.grade_manually(tx.as_mut(), grade_manually).await;
        exam.decide(tx.as_mut(), user, 0, 3.0, true).await;
        // The app puts the points of a hidden decision into the state too.
        exam.answer(tx.as_mut(), user, 0, Some(3.0), GRADED).await;
        assert_eq!(
            reason(tx.as_mut(), exam, user).await,
            Some(ExamHoldReason::GradeHidden)
        );
        exam.decide(tx.as_mut(), user, 0, 3.0, false).await;
        assert_eq!(outcome(tx.as_mut(), exam, user).await, points(3.0));
    }
}
