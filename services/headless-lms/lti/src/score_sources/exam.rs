//! Exam points. A score leaves only after the learner's result is final and, in a manually graded
//! exam, after the grading decisions are published.

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Utc};
use headless_lms_models::exams::{self, FINAL_AFTER_END};
use headless_lms_models::exercises::GradingProgress as ExerciseGradingProgress;
use headless_lms_models::lti::exam_scores::{self, ExamExerciseResult};
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use utoipa::ToSchema;
use uuid::Uuid;

use super::{LearnerScore, Points, ScoreOutcome};
use crate::error::LtiResult;
use crate::protocol::ags::{ActivityProgress, GradingProgress};

pub(super) async fn score(
    conn: &mut PgConnection,
    exam_id: Uuid,
    user_id: Uuid,
) -> LtiResult<ScoreOutcome> {
    let openings = exam_scores::get_openings(conn, exam_id, Some(user_id)).await?;
    let Some(opening) = openings.first() else {
        return Ok(ScoreOutcome::Nothing);
    };
    // Before anything else, so that nothing at all is sent while the exam is open.
    if time_hold(opening.final_at, Utc::now()).is_some() {
        return Ok(ScoreOutcome::Hold {
            until: opening.final_at,
        });
    }
    let is_teacher_testing = exams::get_enrollment(conn, exam_id, user_id)
        .await?
        .is_some_and(|enrollment| enrollment.is_teacher_testing);
    if is_teacher_testing {
        return Ok(ScoreOutcome::Nothing);
    }
    let results = exam_scores::get_exercise_results(conn, exam_id, &[user_id]).await?;
    Ok(match points_of(&results, opening.grade_manually) {
        ExamPoints::Unpublished(_) => ScoreOutcome::Hold { until: None },
        ExamPoints::Final(points) => ScoreOutcome::Send(LearnerScore {
            points: Some(points),
            activity_progress: ActivityProgress::Completed,
            grading_progress: GradingProgress::FullyGraded,
        }),
        ExamPoints::None => ScoreOutcome::Nothing,
    })
}

/// Why a score may not leave yet. The first that applies is the one to tell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ExamHoldReason {
    /// Without an end the results never become final.
    NoEndTime,
    NotEnded,
    /// The margin after the end has not passed.
    JustEnded,
    GradeHidden,
    /// In a manually graded exam.
    GradeMissing,
    /// In an automatically graded exam.
    GradingUnfinished,
}

/// Why the scores of these learners wait. Leaves out those whose score may leave or who have none.
pub async fn hold_reasons(
    conn: &mut PgConnection,
    exam_id: Uuid,
    user_ids: &HashSet<Uuid>,
) -> LtiResult<HashMap<Uuid, ExamHoldReason>> {
    let now = Utc::now();
    let mut reasons = HashMap::new();
    let mut graded = HashMap::new();
    for opening in exam_scores::get_openings(conn, exam_id, None).await? {
        if !user_ids.contains(&opening.user_id) {
            continue;
        }
        if let Some(reason) = time_hold(opening.final_at, now) {
            reasons.insert(opening.user_id, reason);
        } else {
            graded.insert(opening.user_id, opening.grade_manually);
        }
    }
    if graded.is_empty() {
        return Ok(reasons);
    }
    let users: Vec<Uuid> = graded.keys().copied().collect();
    let mut results: HashMap<Uuid, Vec<ExamExerciseResult>> = HashMap::new();
    for result in exam_scores::get_exercise_results(conn, exam_id, &users).await? {
        results.entry(result.user_id).or_default().push(result);
    }
    for (user_id, results) in results {
        let Some(&grade_manually) = graded.get(&user_id) else {
            continue;
        };
        if let ExamPoints::Unpublished(reason) = points_of(&results, grade_manually) {
            reasons.insert(user_id, reason);
        }
    }
    Ok(reasons)
}

/// `None` once the learner's answers are final.
fn time_hold(final_at: Option<DateTime<Utc>>, now: DateTime<Utc>) -> Option<ExamHoldReason> {
    match final_at {
        None => Some(ExamHoldReason::NoEndTime),
        Some(final_at) if now < final_at - FINAL_AFTER_END => Some(ExamHoldReason::NotEnded),
        Some(final_at) if now < final_at => Some(ExamHoldReason::JustEnded),
        Some(_) => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum ExamPoints {
    /// Nothing is answered or graded by the teacher, or the exam gives no points.
    None,
    /// Some answer or grade has no points that the learner may see.
    Unpublished(ExamHoldReason),
    Final(Points),
}

fn points_of(results: &[ExamExerciseResult], grade_manually: bool) -> ExamPoints {
    let maximum: i32 = results.iter().map(|result| result.score_maximum).sum();
    let counted: Vec<_> = results.iter().filter(|result| counts(result)).collect();
    if maximum <= 0 || counted.is_empty() {
        return ExamPoints::None;
    }
    let mut given = 0.0;
    let mut hold = None;
    for result in counted {
        match published_points(result, grade_manually) {
            Ok(points) => given += f64::from(points),
            Err(reason) => hold = Some(hold.map_or(reason, |earlier| reason.min(earlier))),
        }
    }
    if let Some(reason) = hold {
        return ExamPoints::Unpublished(reason);
    }
    ExamPoints::Final(Points {
        given: (given * 100.0).round() / 100.0,
        maximum: f64::from(maximum),
    })
}

/// Without an answer an exercise has points, or holds the score, only by the teacher's decision.
fn counts(result: &ExamExerciseResult) -> bool {
    result.is_answered || result.is_decision_published.is_some()
}

/// An error while the points are being graded or the teacher has not published them.
fn published_points(
    result: &ExamExerciseResult,
    grade_manually: bool,
) -> Result<f32, ExamHoldReason> {
    match result.is_decision_published {
        Some(true) => result.decision_score.ok_or(ExamHoldReason::GradeMissing),
        // The exercise state already has the points of the unpublished decision.
        Some(false) => Err(ExamHoldReason::GradeHidden),
        None if grade_manually => Err(ExamHoldReason::GradeMissing),
        None => result
            .score_given
            .filter(|_| result.grading_progress == Some(ExerciseGradingProgress::FullyGraded))
            .ok_or(ExamHoldReason::GradingUnfinished),
    }
}

#[cfg(test)]
mod tests;
