//! Points of a course, chapter, page or exercise in the language version whose points count, or what a
//! course reports instead.

use headless_lms_models::lti::lti_course_publications::LtiReportMode;
use headless_lms_models::lti::target_scores::{self, LtiPoints};
use sqlx::PgConnection;
use uuid::Uuid;

use super::completion::{self, Reported};
use super::{LearnerScore, Points, ScoreOutcome};
use crate::CourseContent;
use crate::error::LtiResult;
use crate::protocol::ags::{ActivityProgress, GradingProgress};

pub(super) async fn score(
    conn: &mut PgConnection,
    content: CourseContent,
    report_mode: LtiReportMode,
    user_id: Uuid,
) -> LtiResult<ScoreOutcome> {
    if let CourseContent::Course { language_group } = content
        && let Some(reported) = Reported::of(report_mode)
    {
        return completion::score(conn, language_group, user_id, reported).await;
    }
    let exercises = target_scores::get_exercises_of_content(conn, content).await?;
    let Some(version_id) = target_scores::get_scored_version(conn, user_id, &exercises).await?
    else {
        return Ok(ScoreOutcome::Nothing);
    };
    let exercise_ids: Vec<Uuid> = exercises
        .iter()
        .filter(|exercise| exercise.version_id == version_id)
        .map(|exercise| exercise.exercise_id)
        .collect();
    let points = target_scores::get_points(conn, user_id, &exercise_ids).await?;
    Ok(outcome(&points))
}

fn outcome(points: &LtiPoints) -> ScoreOutcome {
    // A maximum of zero is not a valid score.
    if points.started == 0 || points.score_maximum <= 0 {
        return ScoreOutcome::Nothing;
    }
    let grading_progress = if points.score_given.is_some() {
        // Some platforms clear the grade for any other value, so a running total has to claim this one.
        GradingProgress::FullyGraded
    } else if points.waits_for_teacher {
        GradingProgress::PendingManual
    } else {
        GradingProgress::Pending
    };
    let activity_progress = if points.finished == points.exercises {
        ActivityProgress::Completed
    } else {
        ActivityProgress::InProgress
    };
    ScoreOutcome::Send(LearnerScore {
        points: points.score_given.map(|given| Points {
            given,
            maximum: points.score_maximum as f64,
        }),
        activity_progress,
        grading_progress,
    })
}

#[cfg(test)]
mod tests;
