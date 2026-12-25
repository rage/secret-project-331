//! What a learner's score is for each kind of launch target.

pub mod completion;
mod course;
pub mod exam;
pub mod maximum;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use headless_lms_models::lti::lti_course_publications::LtiReportMode;
use secrecy::SecretString;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::LtiTarget;
use crate::error::LtiResult;
use crate::protocol::ags::{ActivityProgress, GradingProgress, Score};

/// What to do with a learner's score right now.
#[derive(Debug, Clone, Copy, PartialEq)]
#[must_use]
pub enum ScoreOutcome {
    Send(LearnerScore),
    /// Whatever the platform has must stay as it is. Send this only if it has been told nothing yet.
    KeepOr(LearnerScore),
    /// The score must not leave yet. `until` is `None` if that depends on something else than time.
    Hold {
        until: Option<DateTime<Utc>>,
    },
    /// There is no score. Clears the one sent earlier, if it was removed here.
    Nothing,
}

/// Points out of a maximum. The platform scales them to its own column.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Points {
    pub given: f64,
    pub maximum: f64,
}

/// A score before it is known where it goes and when.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LearnerScore {
    pub points: Option<Points>,
    pub activity_progress: ActivityProgress,
    pub grading_progress: GradingProgress,
}

impl LearnerScore {
    /// The one way to a [`Score`]. `sub` is the platform's id for the learner.
    pub(crate) fn into_message(self, sub: SecretString, timestamp: DateTime<Utc>) -> Score {
        Score {
            user_id: sub,
            score_given: self.points.map(|points| points.given),
            score_maximum: self.points.map(|points| points.maximum),
            activity_progress: self.activity_progress,
            grading_progress: self.grading_progress,
            timestamp,
            // It must not tell the platform why a completion failed.
            comment: None,
        }
    }
}

/// Computes learners' scores. Only a link to a whole course has a report mode other than points.
#[async_trait]
pub trait ScoreSource: Send + Sync {
    async fn score(
        &self,
        conn: &mut PgConnection,
        target: &LtiTarget,
        report_mode: LtiReportMode,
        user_id: Uuid,
    ) -> LtiResult<ScoreOutcome>;
}

/// The scores of this app's content. The other sources are for tests of the syncer.
pub struct TargetScoreSource;

#[async_trait]
impl ScoreSource for TargetScoreSource {
    async fn score(
        &self,
        conn: &mut PgConnection,
        target: &LtiTarget,
        report_mode: LtiReportMode,
        user_id: Uuid,
    ) -> LtiResult<ScoreOutcome> {
        match *target {
            LtiTarget::Exam(exam_id) => exam::score(conn, exam_id, user_id).await,
            LtiTarget::Content(content) => course::score(conn, content, report_mode, user_id).await,
        }
    }
}
