//! What the tests use of the engine beyond the hooks of the app and the syncer's pass.

use headless_lms_models::lti::lti_course_publications::{self, LtiReportMode};
use headless_lms_models::lti::lti_score_changes::{self, ScoreChangeKind};
use headless_lms_models::lti::lti_scores::{self, LtiScoreStatus};
use headless_lms_models::lti::scored_content::ScoredContent;
use headless_lms_models::lti::{
    course_link_scores, lti_exam_publications, lti_platform_resource_links,
};

use super::*;

/// What staff see of a learner's score.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Seen {
    Waiting,
    Sent,
    NothingToSend,
    Retrying,
    GivenUp,
}

impl World {
    /// The exam's score on the exam page.
    pub async fn seen(&self, user: Uuid) -> Option<Seen> {
        let mut conn = self.conn().await;
        let rows = lti_scores::get_by_exam(&mut conn, self.exam.id)
            .await
            .unwrap();
        let row = rows.into_iter().find(|row| row.user_id == user)?;
        Some(match row.status {
            LtiScoreStatus::Failing => Seen::Retrying,
            LtiScoreStatus::Waiting => Seen::Waiting,
            LtiScoreStatus::Sent => Seen::Sent,
            LtiScoreStatus::Nothing => Seen::NothingToSend,
            LtiScoreStatus::GivenUp => Seen::GivenUp,
        })
    }

    /// How many learners' scores wait and how many were given up, on the course page.
    pub async fn seen_in_course(&self) -> (i64, i64) {
        let mut conn = self.conn().await;
        let links = course_link_scores::get_by_course(&mut conn, self.course, self.group)
            .await
            .unwrap();
        links.iter().fold((0, 0), |(waiting, failed), link| {
            (
                waiting + link.waiting_learners,
                failed + link.failed_learners,
            )
        })
    }

    pub async fn send_course_scores(&self, is_on: bool, report_mode: LtiReportMode) {
        let mut conn = self.conn().await;
        let (group, platform) = (self.group, self.registration);
        lti_course_publications::upsert(&mut conn, group, platform, is_on, report_mode)
            .await
            .unwrap();
        lti_score_changes::report_mode_changed(&mut conn, group, platform)
            .await
            .unwrap();
        let content = ScoredContent::Course {
            language_group: group,
        };
        self.note(content, is_on).await;
    }

    pub async fn send_exam_scores(&self, is_on: bool) {
        let mut conn = self.conn().await;
        lti_exam_publications::upsert(&mut conn, self.exam.id, self.registration, is_on)
            .await
            .unwrap();
        self.note(ScoredContent::Exam(self.exam.id), is_on).await;
    }

    async fn note(&self, content: ScoredContent, is_on: bool) {
        if is_on {
            let (mut conn, platform) = (self.conn().await, Some(self.registration));
            lti_score_changes::content_changed(
                &mut conn,
                content,
                platform,
                ScoreChangeKind::Changed,
            )
            .await
            .unwrap();
        }
    }

    /// The exam's settings were edited.
    pub async fn exam_edited(&self) {
        let (mut conn, content) = (self.conn().await, ScoredContent::Exam(self.exam.id));
        lti_score_changes::content_changed(&mut conn, content, None, ScoreChangeKind::Changed)
            .await
            .unwrap();
    }

    pub async fn send_again(&self, link: Uuid, user: Option<Uuid>) {
        let mut tx = self.pool.begin().await.unwrap();
        lti_platform_resource_links::send_scores_again(&mut tx, link, user)
            .await
            .unwrap();
        tx.commit().await.unwrap();
    }

    /// Staff stop the scores of the link.
    pub async fn stop(&self, link: &Link) {
        self.set_stopped(link, true).await;
    }

    pub async fn start(&self, link: &Link) {
        self.set_stopped(link, false).await;
    }

    async fn set_stopped(&self, link: &Link, is_stopped: bool) {
        let mut tx = self.pool.begin().await.unwrap();
        let id = lti_platform_resource_links::get_by_deployment(&mut tx, self.deployment)
            .await
            .unwrap()
            .into_iter()
            .find(|it| it.resource_link_id == link.name)
            .unwrap()
            .id;
        lti_platform_resource_links::set_scores_stopped(&mut tx, id, is_stopped)
            .await
            .unwrap();
        tx.commit().await.unwrap();
    }
}
