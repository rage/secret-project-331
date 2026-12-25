use super::*;

fn due(is_learner: bool, failure_count: i32, failing_since: Option<DateTime<Utc>>) -> DueScore {
    DueScore {
        id: Uuid::nil(),
        resource_link_id: Uuid::nil(),
        user_id: Uuid::nil(),
        target: LtiTarget::Exam(Uuid::nil()),
        sub: Some("1".to_string().into()),
        is_learner,
        is_stopped: false,
        may_clear: false,
        sent_digest: None,
        sent_at: None,
        may_have_points: false,
        failure_count,
        failing_since,
    }
}

#[test]
fn retries_grow_apart_and_end_a_week_after_the_first_failure() {
    let now = Utc::now();
    let week = Duration::days(7);
    let retry = |due: &DueScore, cause| plan_retry(due, cause, now, week);
    for (failures, minutes) in [(0, 1), (1, 2), (5, 32), (20, 360), (i32::MAX, 360)] {
        let retry = retry(&due(true, failures, None), FailureCause::Request);
        let waits = retry.at.unwrap() - now;
        let expected = Duration::minutes(minutes);
        let jitter = Duration::seconds(JITTER_SECS);
        assert!(waits >= expected - jitter && waits <= expected + jitter);
        assert_eq!(retry.failing_since, Some(now));
    }
    // The last attempt is made when the week ends.
    let since = now - week + Duration::hours(1);
    let last = retry(&due(true, 30, Some(since)), FailureCause::NotFound);
    assert_eq!(last.at, Some(since + week));
    let over = due(true, 30, Some(now - week));
    assert_eq!(retry(&over, FailureCause::Request).at, None);
    // Of the platform's own failures there can be any number.
    let outage = retry(&over, FailureCause::Platform);
    assert!(outage.at.is_some());
    let first = retry(&due(true, 0, None), FailureCause::Platform);
    assert_eq!(first.failing_since, None);

    assert_eq!(retry(&due(true, 0, None), FailureCause::Final).at, None);
    assert_eq!(retry(&due(false, 0, None), FailureCause::Request).at, None);
    assert!(
        retry(&due(false, 0, None), FailureCause::NotFound)
            .at
            .is_some()
    );
}

#[test]
fn pauses_double_up_to_half_an_hour() {
    let minutes =
        |failures| pause_after(failures, 5, first_pause(false)).map(|pause| pause.num_minutes());
    assert_eq!(
        [1, 4, 5, 6, 7, 8, 1000].map(minutes),
        [None, None, Some(5), Some(10), Some(20), Some(30), Some(30)]
    );
}

#[test]
fn scores_are_at_least_a_second_apart() {
    let now = Utc::now();
    let second = Duration::seconds(1);
    assert_eq!(score_time(None, now), now);
    assert_eq!(score_time(Some(now - second * 2), now), now);
    assert_eq!(score_time(Some(now), now), now + second);
}

#[test]
fn everything_that_makes_another_grade_makes_another_digest() {
    let score = LearnerScore {
        points: Some(crate::score_sources::Points {
            given: 1.0,
            maximum: 10.0,
        }),
        activity_progress: ActivityProgress::Completed,
        grading_progress: GradingProgress::FullyGraded,
    };
    let changed = [
        LearnerScore {
            points: Some(crate::score_sources::Points {
                given: 1.0,
                maximum: 20.0,
            }),
            ..score
        },
        LearnerScore {
            points: None,
            ..score
        },
        LearnerScore {
            activity_progress: ActivityProgress::InProgress,
            ..score
        },
        LearnerScore {
            grading_progress: GradingProgress::Pending,
            ..score
        },
    ];
    let mut digests: Vec<String> = changed
        .map(|score| digest("a", &"1".to_string().into(), &score))
        .to_vec();
    digests.push(digest("a", &"1".to_string().into(), &score));
    digests.push(digest("b", &"1".to_string().into(), &score));
    digests.push(digest("a", &"2".to_string().into(), &score));
    let unique: std::collections::HashSet<_> = digests.iter().collect();
    assert_eq!(unique.len(), digests.len());
    assert_eq!(digest("a", &"1".to_string().into(), &score), digests[4]);
}
