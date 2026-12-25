//! The completion of the whole course, or its grade, in place of points.

use headless_lms_models::lti::lti_course_publications::LtiReportMode;
use headless_lms_models::lti::target_scores::{self, LtiCompletion};
use sqlx::PgConnection;
use uuid::Uuid;

use super::{LearnerScore, Points, ScoreOutcome};
use crate::error::LtiResult;
use crate::protocol::ags::{ActivityProgress, GradingProgress};

const MAX_GRADE: i32 = 5;

/// What is sent for a completion.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Reported {
    /// 1 of 1 or 0 of 1.
    Completion,
    /// The grade of 5.
    Grade,
}

impl Reported {
    /// `None` for points.
    pub(super) fn of(report_mode: LtiReportMode) -> Option<Self> {
        match report_mode {
            LtiReportMode::Points => None,
            LtiReportMode::Completion => Some(Self::Completion),
            LtiReportMode::Grade => Some(Self::Grade),
        }
    }

    fn maximum(self) -> i32 {
        match self {
            Self::Completion => 1,
            Self::Grade => MAX_GRADE,
        }
    }
}

/// The maximum of what a link to the whole course reports. `None` for points, whose maximum depends on
/// the course.
pub fn reported_maximum(report_mode: LtiReportMode) -> Option<f64> {
    Reported::of(report_mode).map(|reported| f64::from(reported.maximum()))
}

/// What a learner's completions of the course come to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CourseResult {
    Passed {
        grade: Option<i32>,
    },
    Failed,
    /// Only a suspicion of cheating is reviewed, and the platform must not learn of it: it keeps what it
    /// has, or is told that the course is in progress.
    UnderReview,
    /// A pass that waits for other modules. Sent like a course in progress.
    WaitsForModules,
}

pub(super) async fn score(
    conn: &mut PgConnection,
    course_language_group_id: Uuid,
    user_id: Uuid,
    reported: Reported,
) -> LtiResult<ScoreOutcome> {
    let completions =
        target_scores::get_course_completions(conn, user_id, course_language_group_id).await?;
    if let Some(result) = course_result(&completions) {
        let score = score_of(result, reported);
        return Ok(match result {
            CourseResult::UnderReview => ScoreOutcome::KeepOr(score),
            _ => ScoreOutcome::Send(score),
        });
    }
    let exercises =
        target_scores::get_exercises_of_course_versions(conn, course_language_group_id).await?;
    let is_started = target_scores::get_scored_version(conn, user_id, &exercises)
        .await?
        .is_some();
    Ok(if is_started {
        ScoreOutcome::Send(in_progress())
    } else {
        ScoreOutcome::Nothing
    })
}

/// A fail from confirmed cheating in any language version, else the best pass that waits for nothing,
/// else that one is reviewed, else that one waits for modules, else a fail.
fn course_result(completions: &[LtiCompletion]) -> Option<CourseResult> {
    if completions
        .iter()
        .any(|completion| completion.is_failed_for_cheating)
    {
        return Some(CourseResult::Failed);
    }
    if let Some(best) = completions
        .iter()
        .filter(|completion| {
            completion.passed
                && !completion.needs_to_be_reviewed
                && completion.prerequisite_modules_completed
        })
        .max_by_key(|completion| completion.grade)
    {
        return Some(CourseResult::Passed { grade: best.grade });
    }
    if completions
        .iter()
        .any(|completion| completion.needs_to_be_reviewed)
    {
        return Some(CourseResult::UnderReview);
    }
    if completions
        .iter()
        .any(|completion| completion.passed && !completion.prerequisite_modules_completed)
    {
        return Some(CourseResult::WaitsForModules);
    }
    (!completions.is_empty()).then_some(CourseResult::Failed)
}

fn score_of(result: CourseResult, reported: Reported) -> LearnerScore {
    let given = match (result, reported) {
        (CourseResult::Failed, _) => 0,
        (CourseResult::Passed { .. }, Reported::Completion) => 1,
        (CourseResult::Passed { grade: Some(grade) }, Reported::Grade) => grade,
        // Full marks would be a 5 that nobody gave.
        (CourseResult::Passed { grade: None }, Reported::Grade) => {
            return LearnerScore {
                points: None,
                activity_progress: ActivityProgress::Completed,
                grading_progress: GradingProgress::NotReady,
            };
        }
        (CourseResult::UnderReview | CourseResult::WaitsForModules, _) => return in_progress(),
    };
    LearnerScore {
        points: Some(Points {
            given: f64::from(given),
            maximum: f64::from(reported.maximum()),
        }),
        activity_progress: ActivityProgress::Completed,
        grading_progress: GradingProgress::FullyGraded,
    }
}

fn in_progress() -> LearnerScore {
    LearnerScore {
        points: None,
        activity_progress: ActivityProgress::InProgress,
        grading_progress: GradingProgress::Pending,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PASS: LtiCompletion = LtiCompletion {
        passed: true,
        grade: Some(3),
        needs_to_be_reviewed: false,
        prerequisite_modules_completed: true,
        is_failed_for_cheating: false,
    };
    const FAIL: LtiCompletion = LtiCompletion {
        passed: false,
        grade: Some(0),
        ..PASS
    };
    const FLAGGED: LtiCompletion = LtiCompletion {
        needs_to_be_reviewed: true,
        grade: Some(5),
        ..PASS
    };
    const INCOMPLETE: LtiCompletion = LtiCompletion {
        prerequisite_modules_completed: false,
        grade: Some(5),
        ..PASS
    };
    const CHEATED: LtiCompletion = LtiCompletion {
        is_failed_for_cheating: true,
        ..FAIL
    };

    #[test]
    fn of_several_completions_the_right_one_counts() {
        let without_grade = LtiCompletion {
            grade: None,
            ..PASS
        };
        let better = LtiCompletion {
            grade: Some(4),
            ..PASS
        };
        let passed = |grade| Some(CourseResult::Passed { grade });
        for (completions, expected) in [
            (vec![], None),
            (vec![PASS, better, CHEATED], Some(CourseResult::Failed)),
            (vec![PASS, better, without_grade, FAIL], passed(Some(4))),
            (vec![FLAGGED, INCOMPLETE, PASS], passed(Some(3))),
            (vec![without_grade, FAIL], passed(None)),
            (
                vec![FAIL, INCOMPLETE, FLAGGED],
                Some(CourseResult::UnderReview),
            ),
            (vec![FAIL, INCOMPLETE], Some(CourseResult::WaitsForModules)),
            (vec![FAIL], Some(CourseResult::Failed)),
        ] {
            assert_eq!(course_result(&completions), expected, "{completions:?}");
            let reversed: Vec<_> = completions.into_iter().rev().collect();
            assert_eq!(course_result(&reversed), expected, "{reversed:?}");
        }
    }

    #[test]
    fn each_result_is_reported_in_each_mode() {
        let points = |result, reported| {
            let score = score_of(result, reported);
            assert_eq!(
                score.points.is_some(),
                score.grading_progress == GradingProgress::FullyGraded
            );
            score.points.map(|points| (points.given, points.maximum))
        };
        for (result, as_completion, as_grade) in [
            (
                CourseResult::Passed { grade: Some(3) },
                Some((1.0, 1.0)),
                Some((3.0, 5.0)),
            ),
            (CourseResult::Passed { grade: None }, Some((1.0, 1.0)), None),
            (CourseResult::Failed, Some((0.0, 1.0)), Some((0.0, 5.0))),
            (CourseResult::UnderReview, None, None),
            (CourseResult::WaitsForModules, None, None),
        ] {
            assert_eq!(points(result, Reported::Completion), as_completion);
            assert_eq!(points(result, Reported::Grade), as_grade);
        }
    }
}
