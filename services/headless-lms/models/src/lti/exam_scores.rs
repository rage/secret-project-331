//! What the exam score source reads. When a result becomes final is decided in [`get_openings`] alone.

use utoipa::ToSchema;

use super::lti_platform_resource_links::{
    LtiLineItemProblem, LtiLineItemStatus, MAX_SHOWN_TITLE_CHARS,
};
use super::lti_score_changes::{self, ScoreChangeKind};
use super::target::LtiTarget;
use crate::exams::FINAL_AFTER_END;
use crate::exercises::GradingProgress;
use crate::prelude::*;

/// A learner who has opened an exam through a link that still opens it.
#[derive(Debug, Clone, PartialEq)]
pub struct ExamOpening {
    pub user_id: Uuid,
    pub grade_manually: bool,
    /// From when the learner's answers can no longer change. `None` means never.
    pub final_at: Option<DateTime<Utc>>,
}

/// Everyone who has opened the exam from a platform, or one of them. Empty if the exam is deleted.
pub async fn get_openings(
    conn: &mut PgConnection,
    exam_id: Uuid,
    user_id: Option<Uuid>,
) -> ModelResult<Vec<ExamOpening>> {
    let res = sqlx::query_as!(
        ExamOpening,
        r#"
SELECT DISTINCT lu.user_id,
  e.grade_manually,
  -- The rule: a margin after the end of the exam, even for a learner whose own time ran out earlier,
  -- because others may still be answering.
  e.ends_at + make_interval(secs => $4) AS final_at
FROM lti_platform_link_users lu
  JOIN lti_platform_resource_links rl ON rl.id = lu.lti_platform_resource_link_id
  AND rl.target = lu.target
  JOIN exams e ON e.id = $1
WHERE lu.target = $2
  AND (
    $3::uuid IS NULL
    OR lu.user_id = $3
  )
  AND lu.deleted_at IS NULL
  AND rl.deleted_at IS NULL
  AND e.deleted_at IS NULL
        "#,
        exam_id,
        LtiTarget::Exam(exam_id) as LtiTarget,
        user_id,
        FINAL_AFTER_END.as_seconds_f64()
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

/// A grading decision was published. Does nothing for the state of a course's exercise, or for one that
/// has been reset.
pub async fn decision_published(
    conn: &mut PgConnection,
    user_exercise_state_id: Uuid,
) -> ModelResult<()> {
    let state = sqlx::query!(
        r#"
SELECT user_id,
  exam_id AS "exam_id!"
FROM user_exercise_states
WHERE id = $1
  AND exam_id IS NOT NULL
  AND deleted_at IS NULL
        "#,
        user_exercise_state_id
    )
    .fetch_optional(&mut *conn)
    .await?;
    if let Some(state) = state {
        lti_score_changes::exam_result_changed(
            conn,
            state.exam_id,
            state.user_id,
            ScoreChangeKind::Changed,
        )
        .await?;
    }
    Ok(())
}

/// How a learner did in one exercise of an exam.
#[derive(Debug, Clone, PartialEq)]
pub struct ExamExerciseResult {
    pub user_id: Uuid,
    pub score_maximum: i32,
    pub is_answered: bool,
    /// The points of the exercise state. May come from a decision that is not published yet.
    pub score_given: Option<f32>,
    pub grading_progress: Option<GradingProgress>,
    /// The points of the teacher's latest decision, published or not.
    pub decision_score: Option<f32>,
    pub is_decision_published: Option<bool>,
}

/// Each learner's results in every exercise of the exam, unanswered ones included.
pub async fn get_exercise_results(
    conn: &mut PgConnection,
    exam_id: Uuid,
    user_ids: &[Uuid],
) -> ModelResult<Vec<ExamExerciseResult>> {
    let res = sqlx::query_as!(
        ExamExerciseResult,
        r#"
SELECT u.user_id AS "user_id!",
  e.score_maximum,
  EXISTS (
    SELECT 1
    FROM exercise_slide_submissions ess
    WHERE ess.exercise_id = e.id
      AND ess.exam_id = $1
      AND ess.user_id = u.user_id
      AND ess.deleted_at IS NULL
  ) AS "is_answered!",
  ues.score_given AS "score_given?",
  ues.grading_progress AS "grading_progress?",
  tgd.score_given AS "decision_score?",
  NOT tgd.hidden AS "is_decision_published?"
FROM exercises e
  CROSS JOIN UNNEST($2::uuid []) AS u(user_id)
  LEFT JOIN user_exercise_states ues ON ues.exercise_id = e.id
  AND ues.exam_id = $1
  AND ues.user_id = u.user_id
  AND ues.deleted_at IS NULL
  LEFT JOIN LATERAL (
    SELECT d.score_given,
      d.hidden
    FROM teacher_grading_decisions d
    WHERE d.user_exercise_state_id = ues.id
      AND d.deleted_at IS NULL
    ORDER BY d.created_at DESC
    LIMIT 1
  ) tgd ON TRUE
WHERE e.exam_id = $1
  AND e.deleted_at IS NULL
        "#,
        exam_id,
        user_ids
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

/// A platform's link that opens an exam.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct ExamLink {
    pub resource_link_id: Uuid,
    pub registration_id: Uuid,
    pub platform_name: String,
    /// The platform's name for its course that the link is in.
    pub context_title: Option<String>,
    /// The platform's name for the link. Anything can be in it.
    pub link_title: Option<String>,
    pub line_item: LtiLineItemStatus,
    pub line_item_problem: Option<LtiLineItemProblem>,
    /// Whether the exam is published to the platform with its scores.
    pub is_sending: bool,
    /// When staff stopped the link's scores.
    pub scores_stopped_at: Option<DateTime<Utc>>,
}

/// The links that open the exam now, also from platforms that it is not published to. Those of deleted
/// platforms and deployments are left out.
pub async fn get_links(conn: &mut PgConnection, exam_id: Uuid) -> ModelResult<Vec<ExamLink>> {
    let res = sqlx::query_as!(
        ExamLink,
        r#"
SELECT rl.id AS resource_link_id,
  pr.id AS registration_id,
  pr.name AS platform_name,
  rl.context_title,
  LEFT(NULLIF(TRIM(rl.title), ''), $3) AS link_title,
  CASE
    WHEN rl.line_item_url IS NOT NULL THEN 'confirmed'
    WHEN rl.named_line_item_url IS NOT NULL THEN 'named'
    ELSE 'missing'
  END AS "line_item!: LtiLineItemStatus",
  rl.line_item_problem,
  EXISTS (
    SELECT 1
    FROM lti_exam_publications ep
    WHERE ep.exam_id = $2
      AND ep.lti_platform_registration_id = pr.id
      AND ep.grade_sync
      AND ep.deleted_at IS NULL
  ) AS "is_sending!",
  rl.scores_stopped_at
FROM lti_platform_resource_links rl
  JOIN lti_platform_deployments pd ON pd.id = rl.lti_platform_deployment_id
  JOIN lti_platform_registrations pr ON pr.id = pd.lti_platform_registration_id
WHERE rl.target = $1
  AND rl.deleted_at IS NULL
  AND pd.deleted_at IS NULL
  AND pr.deleted_at IS NULL
ORDER BY pr.name,
  rl.context_title,
  rl.title,
  rl.id
        "#,
        LtiTarget::Exam(exam_id) as LtiTarget,
        exam_id,
        MAX_SHOWN_TITLE_CHARS
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

/// An exam with two answerable exercises, for the tests of everything that sends its scores.
#[cfg(any(test, feature = "test-helpers"))]
#[allow(clippy::unwrap_used, reason = "only tests use it")]
pub mod test_exam {
    use super::*;
    use crate::exercise_slide_submissions::{
        NewExerciseSlideSubmission, insert_exercise_slide_submission,
    };
    use crate::exercise_task_gradings::UserPointsUpdateStrategy;
    use crate::exercises::ActivityProgress;
    use crate::library::user_exercise_state_updater::update_user_exercise_state;
    use crate::teacher_grading_decisions::{
        TeacherDecisionType, TeacherGradingDecision, upsert_by_state_id_and_exercise_id,
    };
    use crate::user_exercise_states::{self, ReviewingStage, UserExerciseStateUpdate};
    use crate::{exams, exercise_slides, exercises, user_exercise_slide_states};

    #[derive(Debug, Clone, Copy)]
    pub struct TestExam {
        pub id: Uuid,
        /// Worth 4 and 6 points.
        pub exercises: [Uuid; 2],
        slides: [Uuid; 2],
    }

    impl TestExam {
        /// Exercises can only be inserted into a course, so they are moved from there to the exam.
        pub async fn insert(
            conn: &mut PgConnection,
            organization_id: Uuid,
            course_id: Uuid,
            page_id: Uuid,
            chapter_id: Uuid,
        ) -> Self {
            let id = crate::test_helper::insert_lti_test_exam(conn, organization_id).await;
            let mut exercises = [Uuid::nil(); 2];
            let mut slides = [Uuid::nil(); 2];
            for (index, score_maximum) in [4, 6].into_iter().enumerate() {
                let exercise = exercises::insert(
                    conn,
                    PKeyPolicy::Generate,
                    course_id,
                    "",
                    page_id,
                    chapter_id,
                    index as i32 + 10,
                )
                .await
                .unwrap();
                exercises::edit_for_testing(conn, exercise, |it| {
                    it.course_id = None;
                    it.chapter_id = None;
                    it.exam_id = Some(id);
                    it.score_maximum = score_maximum;
                })
                .await
                .unwrap();
                exercises[index] = exercise;
                slides[index] = exercise_slides::insert(conn, PKeyPolicy::Generate, exercise, 0)
                    .await
                    .unwrap();
            }
            Self {
                id,
                exercises,
                slides,
            }
        }

        pub async fn set_end(&self, conn: &mut PgConnection, ends_at: Option<DateTime<Utc>>) {
            exams::edit_for_testing(conn, self.id, |it| it.ends_at = ends_at)
                .await
                .unwrap();
        }

        pub async fn grade_manually(&self, conn: &mut PgConnection, grade_manually: bool) {
            exams::edit_for_testing(conn, self.id, |it| it.grade_manually = grade_manually)
                .await
                .unwrap();
        }

        async fn state(&self, conn: &mut PgConnection, user: Uuid, exercise: usize) -> Uuid {
            user_exercise_states::get_or_create_user_exercise_state(
                conn,
                user,
                self.exercises[exercise],
                None,
                Some(self.id),
            )
            .await
            .unwrap()
            .id
        }

        /// Answers an exercise, with what automatic grading made of it.
        pub async fn answer(
            &self,
            conn: &mut PgConnection,
            user: Uuid,
            exercise: usize,
            score_given: Option<f32>,
            grading_progress: GradingProgress,
        ) {
            insert_exercise_slide_submission(
                conn,
                NewExerciseSlideSubmission {
                    exercise_slide_id: self.slides[exercise],
                    course_id: None,
                    exam_id: Some(self.id),
                    user_id: user,
                    exercise_id: self.exercises[exercise],
                    user_points_update_strategy:
                        UserPointsUpdateStrategy::CanAddPointsButCannotRemovePoints,
                },
            )
            .await
            .unwrap();
            let id = self.state(conn, user, exercise).await;
            user_exercise_states::update(
                conn,
                UserExerciseStateUpdate {
                    id,
                    score_given,
                    activity_progress: ActivityProgress::Completed,
                    reviewing_stage: ReviewingStage::NotStarted,
                    grading_progress,
                },
            )
            .await
            .unwrap();
        }

        /// Grades the user's answer, or grades it again, the way every write path does.
        pub async fn grade(
            &self,
            conn: &mut PgConnection,
            user: Uuid,
            exercise: usize,
            score_given: f32,
        ) {
            let state = self.state(conn, user, exercise).await;
            user_exercise_states::upsert_selected_exercise_slide_id(
                conn,
                user,
                self.exercises[exercise],
                None,
                Some(self.id),
                Some(self.slides[exercise]),
            )
            .await
            .unwrap();
            let slide_state = user_exercise_slide_states::get_or_insert_by_unique_index(
                conn,
                state,
                self.slides[exercise],
            )
            .await
            .unwrap()
            .id;
            user_exercise_slide_states::update(
                conn,
                slide_state,
                Some(score_given),
                GradingProgress::FullyGraded,
            )
            .await
            .unwrap();
            update_user_exercise_state(conn, state).await.unwrap();
        }

        /// The teacher grades the exercise.
        pub async fn decide(
            &self,
            conn: &mut PgConnection,
            user: Uuid,
            exercise: usize,
            score_given: f32,
            hidden: bool,
        ) -> TeacherGradingDecision {
            let state = self.state(conn, user, exercise).await;
            upsert_by_state_id_and_exercise_id(
                conn,
                state,
                self.exercises[exercise],
                TeacherDecisionType::CustomPoints,
                score_given,
                None,
                None,
                hidden,
            )
            .await
            .unwrap()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::test_exam::TestExam;
    use super::*;
    use crate::lti::lti_score_changes::ScoreChangeKind;
    use crate::lti::{
        lti_exam_publications, lti_platform_deployments, lti_platform_resource_links,
    };
    use crate::teacher_grading_decisions::update_teacher_grading_decision_hidden_field;
    use crate::test_helper::*;

    #[tokio::test]
    async fn only_a_published_decision_and_a_reset_are_noted() {
        insert_data!(:tx, :user, :org, :course, instance: _instance, course_module: _module, :chapter, :page);
        let conn: &mut PgConnection = tx.as_mut();
        let exam = TestExam::insert(conn, org, course, page, chapter).await;
        let registration = insert_lti_platform_registration(conn).await.id;
        let target = LtiTarget::Exam(exam.id);
        let link = insert_opened_lti_platform_link(conn, registration, target, &[user]).await;

        let decision = exam.decide(conn, user, 0, 1.0, true).await;
        update_teacher_grading_decision_hidden_field(conn, decision.id, true)
            .await
            .unwrap();
        assert_eq!(take_lti_score_changes(conn, user).await, []);

        update_teacher_grading_decision_hidden_field(conn, decision.id, false)
            .await
            .unwrap();
        let changed = [(link, ScoreChangeKind::Changed)];
        assert_eq!(take_lti_score_changes(conn, user).await, changed);
        exam.decide(conn, user, 0, 2.0, false).await;
        assert!(!take_lti_score_changes(conn, user).await.is_empty());

        crate::exams::reset_progress_by_exam_id_and_user_id(conn, exam.id, user)
            .await
            .unwrap();
        let reset = (link, ScoreChangeKind::Reset);
        assert!(take_lti_score_changes(conn, user).await.contains(&reset));

        let state_that_was_reset = decision.user_exercise_state_id;
        decision_published(conn, state_that_was_reset)
            .await
            .unwrap();
        assert_eq!(take_lti_score_changes(conn, user).await, []);
    }

    #[tokio::test]
    async fn a_decision_on_an_unanswered_exercise_is_a_result() {
        insert_data!(:tx, :user, :org, :course, instance: _instance, course_module: _module, :chapter, :page);
        let conn: &mut PgConnection = tx.as_mut();
        let exam = TestExam::insert(conn, org, course, page, chapter).await;
        let of_decision = async |conn: &mut PgConnection| {
            let results = get_exercise_results(conn, exam.id, &[user]).await.unwrap();
            assert_eq!(results.len(), 2);
            assert!(!results.iter().any(|result| result.is_answered));
            let mut graded = results
                .iter()
                .filter_map(|result| Some((result.decision_score?, result.is_decision_published?)));
            let first = graded.next();
            assert_eq!(graded.next(), None);
            first
        };
        assert_eq!(of_decision(conn).await, None);
        for hidden in [true, false] {
            exam.decide(conn, user, 1, 0.0, hidden).await;
            assert_eq!(of_decision(conn).await, Some((0.0, !hidden)));
        }
        crate::exams::reset_progress_by_exam_id_and_user_id(conn, exam.id, user)
            .await
            .unwrap();
        assert_eq!(of_decision(conn).await, None);
    }

    #[tokio::test]
    async fn links_tell_whether_they_send() {
        insert_data!(:tx, user: _user, :org);
        let conn: &mut PgConnection = tx.as_mut();
        let exam = insert_lti_test_exam(conn, org).await;
        let registration = insert_lti_platform_registration(conn).await.id;
        let link =
            insert_lti_platform_resource_link(conn, registration, LtiTarget::Exam(exam)).await;
        for grade_sync in [None, Some(false), Some(true)] {
            if let Some(grade_sync) = grade_sync {
                lti_exam_publications::upsert(conn, exam, registration, grade_sync)
                    .await
                    .unwrap();
            }
            let links = get_links(conn, exam).await.unwrap();
            assert_eq!(links.len(), 1);
            assert_eq!(links[0].resource_link_id, link.id);
            assert_eq!(links[0].is_sending, grade_sync == Some(true));
            assert_eq!(links[0].line_item, LtiLineItemStatus::Confirmed);
        }
        lti_platform_deployments::delete(conn, link.lti_platform_deployment_id)
            .await
            .unwrap();
        assert!(get_links(conn, exam).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn links_to_an_exam_are_told_apart_by_the_platforms_titles() {
        insert_data!(:tx, user: _user, :org);
        let conn: &mut PgConnection = tx.as_mut();
        let exam = insert_lti_test_exam(conn, org).await;
        let registration = insert_lti_platform_registration(conn).await.id;
        let long = "ä".repeat(300);
        for title in [
            Some(" Retake "),
            Some("<b>Exam</b>"),
            Some(" "),
            None,
            Some(&long),
        ] {
            let link =
                insert_lti_platform_resource_link(conn, registration, LtiTarget::Exam(exam)).await;
            lti_platform_resource_links::edit_for_testing(conn, link.id, |it| {
                it.title = title.map(str::to_string);
            })
            .await
            .unwrap();
        }
        let links = get_links(conn, exam).await.unwrap();
        let mut titles: Vec<_> = links.into_iter().map(|link| link.link_title).collect();
        titles.sort();
        let shown = ["<b>Exam</b>", "Retake", &"ä".repeat(255)].map(|it| Some(it.to_string()));
        assert_eq!(titles[..2], [None, None]);
        assert_eq!(titles[2..], shown);
    }
}
