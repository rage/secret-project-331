//! Turns a tool's score into an exercise grading.

use chrono::{DateTime, Utc};
use headless_lms_authorization::authorize_access_to_course_exercise;
use headless_lms_models::{
    ModelResult, courses,
    error::TryToOptional,
    exercises::{self, Exercise},
    library::grading::{self, ExternalScore, ExternalScoreLock, ExternalScoreOutcome},
    lti::{lti_tool_resource_link_users, lti_tool_resource_links::LtiToolResourceLink},
    teacher_grading_decisions, user_chapter_locking_statuses, user_course_settings,
    user_exercise_states::UserExerciseState,
};
use sqlx::PgConnection;
use uuid::Uuid;

use super::links;
use crate::LtiResult;
use crate::error::is_allowed;
use crate::protocol::ags::{ActivityProgress, GradingProgress, ReceivedScore};

/// Longer comments are cut, since a comment is shown to the learner and stored with every score.
const MAX_COMMENT_CHARS: usize = 5000;

/// What became of a tool's score.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolScoreOutcome {
    Recorded,
    /// The tool withdrew its score.
    Cleared,
    /// The teacher's points stay until the exercise is reset for the learner.
    OverriddenByTeacher,
    /// The same score again, or nothing to withdraw.
    Unchanged,
    /// The tool has not finished grading. Earlier points stay.
    NotFinal,
    /// The same score or a later one has come. Nothing was done.
    NotNewer,
    /// The exercise was reset while the score waited. Final, so that a retry does not undo the reset.
    DroppedByReset,
    Refused(ToolScoreRefusal),
}

/// Why a tool's score was refused. All are final: the tool gains nothing by retrying.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolScoreRefusal {
    /// The tool does not own the line item, or the exercise is gone.
    NotFound,
    /// The timestamp is too far ahead, or not a plausible time at all.
    InvalidTimestamp,
    /// Not an id that the tool has got from us.
    UnknownLearner,
    NotLaunched,
    NotInCourse,
    /// The tool or the link's deployment is not active, or the course does not use the link.
    ToolNotAvailable,
    InvalidScore,
    /// The course or the chapter is not open to the learner.
    NotOpen,
    DeadlinePassed,
    /// The chapter or the exercise is locked for the learner.
    Locked,
}

impl ToolScoreOutcome {
    /// The name for logs.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Recorded => "recorded",
            Self::Cleared => "cleared",
            Self::OverriddenByTeacher => "overridden_by_teacher",
            Self::Unchanged => "unchanged",
            Self::NotFinal => "not_final",
            Self::NotNewer => "not_newer",
            Self::DroppedByReset => "dropped_by_reset",
            Self::Refused(refusal) => match refusal {
                ToolScoreRefusal::NotFound => "not_found",
                ToolScoreRefusal::InvalidTimestamp => "invalid_timestamp",
                ToolScoreRefusal::UnknownLearner => "unknown_learner",
                ToolScoreRefusal::NotLaunched => "not_launched",
                ToolScoreRefusal::NotInCourse => "not_in_course",
                ToolScoreRefusal::ToolNotAvailable => "tool_not_available",
                ToolScoreRefusal::InvalidScore => "invalid_score",
                ToolScoreRefusal::NotOpen => "not_open",
                ToolScoreRefusal::DeadlinePassed => "deadline_passed",
                ToolScoreRefusal::Locked => "locked",
            },
        }
    }
}

/// An exercise whose points a tool reports.
#[derive(Debug, Clone)]
pub(super) struct ScoredExercise {
    pub(super) link: LtiToolResourceLink,
    pub(super) exercise: Exercise,
}

impl ScoredExercise {
    /// The exercise of the link. `None` if it is gone or no longer uses the tool.
    pub(super) async fn of_link(
        conn: &mut PgConnection,
        link: LtiToolResourceLink,
    ) -> ModelResult<Option<Self>> {
        let Some(exercise_id) = link.exercise_id else {
            return Ok(None);
        };
        let exercise = exercises::get_non_deleted_by_id(conn, exercise_id)
            .await
            .optional()?
            .filter(|exercise| {
                exercise.uses_lti_tool
                    && exercise.exam_id.is_none()
                    && exercise.course_id == Some(link.course_id)
            });
        Ok(exercise.map(|exercise| Self { link, exercise }))
    }

    /// Why the tool may not send this learner's scores at all.
    pub(super) async fn refusal_for(
        &self,
        conn: &mut PgConnection,
        user_id: Uuid,
    ) -> LtiResult<Option<ToolScoreRefusal>> {
        // First: only a learner who has launched may get another answer than an unknown one.
        if !lti_tool_resource_link_users::has_launched(conn, self.link.id, user_id).await? {
            return Ok(Some(ToolScoreRefusal::NotLaunched));
        }
        if !links::gives_access(conn, &self.link).await? {
            return Ok(Some(ToolScoreRefusal::ToolNotAvailable));
        }
        let is_in_course = is_in_course(conn, user_id, self.link.course_id).await?;
        Ok((!is_in_course).then_some(ToolScoreRefusal::NotInCourse))
    }

    /// Records a final score of a learner; the points go through the user exercise state updater.
    /// `submitted_at` decides whether the deadline had passed. Commit unless this refuses the score.
    ///
    /// The caller has locked the learner's `state` and checked that no newer score has come.
    pub(super) async fn apply(
        &self,
        tx: &mut PgConnection,
        user_id: Uuid,
        state: Option<UserExerciseState>,
        score: &ReceivedScore,
        submitted_at: DateTime<Utc>,
    ) -> LtiResult<ToolScoreOutcome> {
        use ToolScoreOutcome::*;
        use ToolScoreRefusal::*;

        let Self { link, exercise } = self;
        let Ok(fraction) = score_fraction(score) else {
            return Ok(Refused(InvalidScore));
        };
        if let Some(state) = &state
            && teacher_grading_decisions::try_to_get_latest_grading_decision_by_user_exercise_state_id(
                tx, state.id,
            )
            .await?
            .is_some()
        {
            return Ok(OverriddenByTeacher);
        }
        // The same rule as for the learner's own answers.
        let access = authorize_access_to_course_exercise(
            tx,
            Some(user_id),
            link.course_id,
            exercise.chapter_id,
        )
        .await;
        if !is_allowed(access)? {
            return Ok(Refused(NotOpen));
        }
        if exercises::submission_deadline_has_passed(tx, exercise, submitted_at).await? {
            return Ok(Refused(DeadlinePassed));
        }
        let is_exercise_locked =
            state.is_some_and(|state| !state.reviewing_stage.accepts_submissions());
        if is_exercise_locked || is_chapter_locked(tx, user_id, exercise, link.course_id).await? {
            return Ok(Refused(Locked));
        }

        let score = ExternalScore {
            fraction,
            comment: score.comment.as_deref().and_then(stored_comment),
            raw: serde_json::json!({
                "lti_score": {
                    "scoreGiven": score.score_given,
                    "scoreMaximum": score.score_maximum,
                    "timestamp": score.timestamp,
                    "activityProgress": score.activity_progress,
                    "submittedAt": score.submitted_at,
                }
            }),
        };
        Ok(
            match grading::apply_external_score(tx, exercise, user_id, &score).await? {
                ExternalScoreOutcome::Recorded(_) => Recorded,
                ExternalScoreOutcome::Cleared(_) => Cleared,
                ExternalScoreOutcome::Unchanged => Unchanged,
            },
        )
    }

    /// Locks the learner's state, so that the checks in [`Self::apply`] still hold when the score is
    /// written.
    pub(super) async fn lock_state(
        &self,
        tx: &mut PgConnection,
        user_id: Uuid,
    ) -> ModelResult<ExternalScoreLock> {
        grading::lock_state_for_external_score(tx, &self.exercise, user_id).await
    }
}

/// Whether the learner takes the course in this language version.
pub(super) async fn is_in_course(
    conn: &mut PgConnection,
    user_id: Uuid,
    course_id: Uuid,
) -> ModelResult<bool> {
    let settings =
        user_course_settings::get_user_course_settings_by_course_id(conn, user_id, course_id)
            .await?;
    Ok(settings.is_some_and(|settings| settings.current_course_id == course_id))
}

/// Whether the message sets or withdraws the points. Tools say that an attempt was reset with
/// `Initialized` and no score.
pub(super) fn is_final(score: &ReceivedScore) -> bool {
    score.grading_progress == GradingProgress::FullyGraded
        || (score.score_given.is_none() && score.activity_progress == ActivityProgress::Initialized)
}

/// Whether the message says that the learner has handed in their work.
pub(super) fn is_submitted(score: &ReceivedScore) -> bool {
    matches!(
        score.activity_progress,
        ActivityProgress::Submitted | ActivityProgress::Completed
    )
}

struct InvalidNumbers;

/// The share of the points; `None` if the tool reports that there is no score.
fn score_fraction(score: &ReceivedScore) -> Result<Option<f64>, InvalidNumbers> {
    match (score.score_given, score.score_maximum) {
        (None, _) => Ok(None),
        (Some(given), Some(maximum))
            if given.is_finite() && given >= 0.0 && maximum.is_finite() && maximum > 0.0 =>
        {
            Ok(Some(given / maximum))
        }
        _ => Err(InvalidNumbers),
    }
}

/// The comment without control characters other than line breaks and tabs, cut to
/// [`MAX_COMMENT_CHARS`]. Postgres refuses NUL in text.
fn stored_comment(comment: &str) -> Option<String> {
    let mut comment: String = comment
        .replace("\r\n", "\n")
        .chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
        .collect();
    if let Some((end, _)) = comment.char_indices().nth(MAX_COMMENT_CHARS) {
        comment.truncate(end);
        comment.pop();
        comment.push('…');
    }
    (!comment.trim().is_empty()).then_some(comment)
}

async fn is_chapter_locked(
    conn: &mut PgConnection,
    user_id: Uuid,
    exercise: &Exercise,
    course_id: Uuid,
) -> ModelResult<bool> {
    let Some(chapter_id) = exercise.chapter_id else {
        return Ok(false);
    };
    let course = courses::get_course(conn, course_id).await?;
    if !course.chapter_locking_enabled {
        return Ok(false);
    }
    let statuses = user_chapter_locking_statuses::get_or_derive_all_with_locks_for_course(
        conn, user_id, &course,
    )
    .await?;
    Ok(statuses
        .get(&chapter_id)
        .is_none_or(|status| status.lock.is_some()))
}

#[cfg(test)]
pub(super) mod tests {
    use chrono::TimeDelta;
    use headless_lms_models::{
        CourseOrExamId, PKeyPolicy,
        course_instance_enrollments::{self, NewCourseInstanceEnrollment},
        exercise_slide_submissions, exercise_tasks,
        lti::{
            lti_tool_deployments::{self, LtiToolDeploymentScope},
            lti_tool_resource_links, lti_tool_user_ids,
        },
        teacher_grading_decisions::TeacherDecisionType,
        test_helper::*,
        user_exercise_states::{self, ReviewingStage},
    };
    use secrecy::SecretString;
    use sqlx::Connection;

    use super::super::ags::receive_score;
    use super::*;

    pub(in crate::platform) fn score(given: f64, maximum: f64) -> ReceivedScore {
        ReceivedScore {
            user_id: "sub".into(),
            score_given: Some(given),
            score_maximum: Some(maximum),
            activity_progress: ActivityProgress::Completed,
            grading_progress: GradingProgress::FullyGraded,
            timestamp: Utc::now(),
            comment: None,
            submitted_at: None,
        }
    }

    fn no_score() -> ReceivedScore {
        ReceivedScore {
            score_given: None,
            score_maximum: None,
            ..score(0.0, 1.0)
        }
    }

    #[derive(Clone)]
    pub(in crate::platform) struct Fixture {
        tool: Uuid,
        pub(in crate::platform) user: Uuid,
        /// The tool's id for the user.
        sub: SecretString,
        pub(in crate::platform) course: Uuid,
        chapter: Uuid,
        pub(in crate::platform) exercise: Uuid,
        pub(in crate::platform) link: LtiToolResourceLink,
    }

    /// An LTI exercise worth 10 points that the learner has launched.
    pub(in crate::platform) async fn fixture(conn: &mut PgConnection) -> Fixture {
        let mut tx = conn.begin().await.unwrap();
        insert_data!(tx: tx; :user, :org, :course, :instance, :course_module, :chapter, :page, :exercise, slide: _s, :task);
        let conn: &mut PgConnection = tx.as_mut();
        exercises::edit_for_testing(conn, exercise, |it| {
            it.uses_lti_tool = true;
            it.score_maximum = 10;
            it.teacher_reviews_answer_after_locking = false;
        })
        .await
        .unwrap();
        exercise_tasks::edit_for_testing(conn, task, |it| {
            it.exercise_type = exercises::LTI_TOOL_EXERCISE_TYPE.to_string();
        })
        .await
        .unwrap();
        course_instance_enrollments::insert_enrollment_and_set_as_current(
            conn,
            NewCourseInstanceEnrollment {
                user_id: user,
                course_id: course,
                course_instance_id: instance.id,
            },
        )
        .await
        .unwrap();
        let tool = insert_lti_tool_registration(conn).await.id;
        lti_tool_deployments::insert(
            conn,
            PKeyPolicy::Generate,
            tool,
            LtiToolDeploymentScope::Global,
        )
        .await
        .unwrap();
        let link = insert_lti_tool_exercise_link(conn, tool, course, Some(exercise)).await;
        lti_tool_resource_link_users::record(conn, link.id, user)
            .await
            .unwrap();
        let sub = lti_tool_user_ids::sub_for(conn, tool, user)
            .await
            .unwrap()
            .into();
        tx.commit().await.unwrap();
        Fixture {
            tool,
            user,
            sub,
            course,
            chapter,
            exercise,
            link,
        }
    }

    /// Receives the score for the fixture's learner.
    pub(in crate::platform) async fn receive(
        conn: &mut PgConnection,
        f: &Fixture,
        score: &ReceivedScore,
    ) -> ToolScoreOutcome {
        let score = ReceivedScore {
            user_id: f.sub.clone(),
            ..score.clone()
        };
        receive_score(conn, f.tool, f.link.id, &score, Utc::now())
            .await
            .unwrap()
    }

    async fn submissions(conn: &mut PgConnection, exercise_id: Uuid) -> u32 {
        exercise_slide_submissions::exercise_slide_submission_count_with_exercise_id(
            conn,
            exercise_id,
        )
        .await
        .unwrap()
    }

    /// Makes the change, applies the score, and undoes both.
    async fn outcome_after(
        conn: &mut PgConnection,
        f: &Fixture,
        change: LtiToolChange,
        score: &ReceivedScore,
    ) -> ToolScoreOutcome {
        let mut savepoint = conn.begin().await.unwrap();
        change.apply(&mut savepoint).await.unwrap();
        let outcome = outcome_of(&mut savepoint, f, score).await;
        savepoint.rollback().await.unwrap();
        outcome
    }

    /// Applies the score and undoes it.
    async fn outcome_of(
        conn: &mut PgConnection,
        f: &Fixture,
        score: &ReceivedScore,
    ) -> ToolScoreOutcome {
        let mut savepoint = conn.begin().await.unwrap();
        let before = submissions(&mut savepoint, f.exercise).await;
        let outcome = receive(&mut savepoint, f, score).await;
        if matches!(outcome, ToolScoreOutcome::Refused(_)) {
            assert_eq!(submissions(&mut savepoint, f.exercise).await, before);
        }
        savepoint.rollback().await.unwrap();
        outcome
    }

    #[tokio::test]
    async fn scores_replace_each_other_and_can_be_withdrawn() {
        let mut conn = Conn::init().await;
        let mut tx = conn.begin().await;
        let f = fixture(tx.as_mut()).await;
        let conn: &mut PgConnection = tx.as_mut();
        for (score, expected, points_after) in [
            (score(3.0, 4.0), ToolScoreOutcome::Recorded, Some(7.5)),
            (score(3.0, 4.0), ToolScoreOutcome::Unchanged, Some(7.5)),
            (score(0.5, 2.5), ToolScoreOutcome::Recorded, Some(2.0)),
            (score(9.0, 4.0), ToolScoreOutcome::Recorded, Some(10.0)),
            (no_score(), ToolScoreOutcome::Cleared, None),
            (no_score(), ToolScoreOutcome::Unchanged, None),
        ] {
            let score = ReceivedScore {
                timestamp: Utc::now(),
                ..score
            };
            assert_eq!(receive(conn, &f, &score).await, expected);
            assert_eq!(
                exercise_points(conn, f.user, f.exercise).await,
                points_after
            );
        }
    }

    #[tokio::test]
    async fn scores_are_refused_when_the_learner_or_the_tool_may_not() {
        use LtiToolChange::*;
        use ToolScoreRefusal::*;
        let mut conn = Conn::init().await;
        let mut tx = conn.begin().await;
        let f = fixture(tx.as_mut()).await;
        let (user, course, exercise, tool) = (f.user, f.course, f.exercise, f.tool);
        let link = f.link.id;
        for (change, expected) in [
            (DeleteExercise(exercise), NotFound),
            (StopUsingToolInExercise(exercise), NotFound),
            (DeleteLink(link), NotFound),
            (DeleteCourse(course), ToolNotAvailable),
            (DeletePagesOfCourse(course), ToolNotAvailable),
            (WithdrawTool(tool), ToolNotAvailable),
            (DeactivateTool(tool), ToolNotAvailable),
            (DeleteTool(tool), ToolNotAvailable),
            (ForgetLaunches { user, link }, NotLaunched),
            (LeaveCourse { user, course }, NotInCourse),
            (MakeCourseDraft(course), NotOpen),
            (CloseChaptersOfCourse(course), NotOpen),
            (EndChaptersOfCourse(course), DeadlinePassed),
            (EndExercise(exercise), DeadlinePassed),
        ] {
            let outcome = outcome_after(tx.as_mut(), &f, change, &score(1.0, 1.0)).await;
            assert_eq!(outcome, ToolScoreOutcome::Refused(expected), "{change:?}");
        }

        let other_tool = Uuid::new_v4();
        let other = Fixture {
            tool: other_tool,
            ..f.clone()
        };
        let outcome = receive(tx.as_mut(), &other, &score(1.0, 1.0)).await;
        assert_eq!(outcome, ToolScoreOutcome::Refused(NotFound));
    }

    #[tokio::test]
    async fn a_launch_of_another_link_does_not_count() {
        let mut conn = Conn::init().await;
        let mut tx = conn.begin().await;
        let f = fixture(tx.as_mut()).await;
        let conn: &mut PgConnection = tx.as_mut();
        let replacement = lti_tool_resource_links::clone_for_exercise(conn, f.link.id, f.course)
            .await
            .unwrap()
            .unwrap();
        let exercise = exercises::get_by_id(conn, f.exercise).await.unwrap();
        lti_tool_resource_links::attach_exercise(conn, replacement, Some(f.link.id), &exercise)
            .await
            .unwrap();
        let link = lti_tool_resource_links::get_by_id(conn, replacement)
            .await
            .unwrap();
        let other = Fixture { link, ..f.clone() };
        let not_launched = ToolScoreOutcome::Refused(ToolScoreRefusal::NotLaunched);
        let unfinished = ReceivedScore {
            grading_progress: GradingProgress::Pending,
            ..no_score()
        };
        for score in [score(1.0, 1.0), unfinished] {
            let outcome = receive(conn, &other, &score).await;
            assert_eq!(outcome, not_launched);
        }
    }

    #[tokio::test]
    async fn a_learner_of_another_language_version_is_not_in_the_course() {
        let mut conn = Conn::init().await;
        let mut tx = conn.begin().await;
        let f = fixture(tx.as_mut()).await;
        insert_data!(tx: tx; user: _u, org: _o, course: other, instance: other_instance);
        let conn: &mut PgConnection = tx.as_mut();
        make_language_version(conn, f.course, other, "fi").await;
        course_instance_enrollments::insert_enrollment_and_set_as_current(
            conn,
            NewCourseInstanceEnrollment {
                user_id: f.user,
                course_id: other,
                course_instance_id: other_instance.id,
            },
        )
        .await
        .unwrap();
        let outcome = receive(conn, &f, &score(1.0, 1.0)).await;
        assert_eq!(
            outcome,
            ToolScoreOutcome::Refused(ToolScoreRefusal::NotInCourse)
        );
    }

    #[tokio::test]
    async fn only_final_and_sound_scores_count() {
        let mut conn = Conn::init().await;
        let mut tx = conn.begin().await;
        let f = fixture(tx.as_mut()).await;
        let missing_maximum = ReceivedScore {
            score_maximum: None,
            ..score(1.0, 1.0)
        };
        for invalid in [
            score(-1.0, 1.0),
            score(f64::NAN, 1.0),
            score(1.0, 0.0),
            score(1.0, f64::INFINITY),
            missing_maximum,
        ] {
            let outcome = outcome_of(tx.as_mut(), &f, &invalid).await;
            assert_eq!(
                outcome,
                ToolScoreOutcome::Refused(ToolScoreRefusal::InvalidScore)
            );
        }
        for grading_progress in [
            GradingProgress::Pending,
            GradingProgress::PendingManual,
            GradingProgress::Failed,
            GradingProgress::NotReady,
        ] {
            let unfinished = ReceivedScore {
                grading_progress,
                ..score(1.0, 1.0)
            };
            let outcome = outcome_of(tx.as_mut(), &f, &unfinished).await;
            assert_eq!(outcome, ToolScoreOutcome::NotFinal);
        }
        assert_eq!(submissions(tx.as_mut(), f.exercise).await, 0);
    }

    fn attempt(
        activity_progress: ActivityProgress,
        grading_progress: GradingProgress,
    ) -> ReceivedScore {
        ReceivedScore {
            activity_progress,
            grading_progress,
            ..no_score()
        }
    }

    #[tokio::test]
    async fn a_reset_attempt_withdraws_the_points() {
        let mut conn = Conn::init().await;
        let mut tx = conn.begin().await;
        let f = fixture(tx.as_mut()).await;
        let conn: &mut PgConnection = tx.as_mut();
        receive(conn, &f, &score(1.0, 2.0)).await;
        let past_deadline = LtiToolChange::EndExercise(f.exercise);

        for grading_progress in [
            GradingProgress::NotReady,
            GradingProgress::Failed,
            GradingProgress::Pending,
            GradingProgress::PendingManual,
            GradingProgress::FullyGraded,
        ] {
            let reset = attempt(ActivityProgress::Initialized, grading_progress);
            assert_eq!(
                outcome_of(conn, &f, &reset).await,
                ToolScoreOutcome::Cleared,
                "{grading_progress:?}"
            );
            assert_eq!(
                outcome_after(conn, &f, past_deadline, &reset).await,
                ToolScoreOutcome::Refused(ToolScoreRefusal::DeadlinePassed)
            );
        }
        let with_score = ReceivedScore {
            activity_progress: ActivityProgress::Initialized,
            grading_progress: GradingProgress::NotReady,
            ..score(1.0, 1.0)
        };
        for unfinished in [
            attempt(ActivityProgress::Started, GradingProgress::NotReady),
            attempt(ActivityProgress::Submitted, GradingProgress::Pending),
            attempt(ActivityProgress::Completed, GradingProgress::Failed),
            with_score,
        ] {
            let outcome = outcome_of(conn, &f, &unfinished).await;
            assert_eq!(outcome, ToolScoreOutcome::NotFinal, "{unfinished:?}");
        }
    }

    #[tokio::test]
    async fn a_late_score_counts_if_the_work_was_submitted_in_time() {
        use ActivityProgress::{Completed, InProgress, Started, Submitted};
        const PAST: TimeDelta = TimeDelta::minutes(-5);
        const AHEAD: TimeDelta = TimeDelta::days(1);
        let mut conn = Conn::init().await;
        let mut tx = conn.begin().await;
        let f = fixture(tx.as_mut()).await;
        let conn: &mut PgConnection = tx.as_mut();
        // The deadline is five minutes after the start, five minutes ago.
        let start = Utc::now() - TimeDelta::minutes(10);
        let at = |minutes| start + TimeDelta::minutes(minutes);
        let scored = |percent, minutes| ReceivedScore {
            timestamp: at(minutes),
            ..score(percent, 100.0)
        };
        let submitted = |percent, minutes, submitted_at| ReceivedScore {
            submitted_at: Some(submitted_at),
            ..scored(percent, minutes)
        };
        let unfinished = |activity, minutes| ReceivedScore {
            timestamp: at(minutes),
            ..attempt(activity, GradingProgress::PendingManual)
        };
        let last_minute = Utc::now() + TimeDelta::minutes(1);
        let future = ReceivedScore {
            timestamp: last_minute,
            ..submitted(10.0, 0, last_minute)
        };
        let late = ToolScoreOutcome::Refused(ToolScoreRefusal::DeadlinePassed);
        let recorded = ToolScoreOutcome::Recorded;
        let noted = ToolScoreOutcome::NotFinal;
        let not_newer = ToolScoreOutcome::NotNewer;
        for (step, deadline, message, expected) in [
            ("no time", PAST, scored(10.0, 1), &late),
            ("late", PAST, submitted(10.0, 8, at(7)), &late),
            ("after the message", PAST, submitted(10.0, 1, at(2)), &late),
            ("future", PAST, future, &late),
            (
                "no real time",
                PAST,
                submitted(10.0, 1, DateTime::UNIX_EPOCH),
                &late,
            ),
            ("in time", PAST, submitted(20.0, 1, at(1)), &recorded),
            // The time of the message is the tool's, that of its arrival ours.
            ("late message", PAST, unfinished(Submitted, 2), &noted),
            ("its score", PAST, scored(30.0, 3), &late),
            ("goes on", AHEAD, unfinished(InProgress, 3), &noted),
            ("message in time", AHEAD, unfinished(Submitted, 4), &noted),
            ("again", PAST, unfinished(Completed, 5), &noted),
            // Sent before the submission, but arrives after it.
            ("overtaken", PAST, unfinished(InProgress, -60), &not_newer),
            ("its score", PAST, scored(40.0, 6), &recorded),
            ("correction", PAST, scored(50.0, 7), &recorded),
            ("a new attempt", PAST, unfinished(Started, 8), &noted),
            ("submitted late", PAST, unfinished(Submitted, 8), &noted),
            ("its score", PAST, scored(60.0, 9), &late),
        ] {
            exercises::set_deadline(conn, f.exercise, Some(Utc::now() + deadline))
                .await
                .unwrap();
            let outcome = receive(conn, &f, &message).await;
            assert_eq!(outcome, *expected, "{step}");
            if step == "message in time" {
                // As if it had come ten minutes ago, before the deadline of the next steps.
                let launches = lti_tool_resource_link_users::get(conn, f.link.id, f.user)
                    .await
                    .unwrap()
                    .unwrap();
                let submitted_at = launches.submitted_at.unwrap() - TimeDelta::minutes(10);
                lti_tool_resource_link_users::edit_for_testing(conn, launches.id, |it| {
                    it.submitted_at = Some(submitted_at);
                })
                .await
                .unwrap();
            }
        }
        assert_eq!(exercise_points(conn, f.user, f.exercise).await, Some(5.0));
    }

    #[tokio::test]
    async fn a_teachers_points_stay_until_the_exercise_is_reset() {
        let mut conn = Conn::init().await;
        let mut tx = conn.begin().await;
        let f = fixture(tx.as_mut()).await;
        let conn: &mut PgConnection = tx.as_mut();
        receive(conn, &f, &score(1.0, 2.0)).await;
        let exercise = exercises::get_by_id(conn, f.exercise).await.unwrap();
        let state = user_exercise_states::get_users_current_by_exercise(conn, f.user, &exercise)
            .await
            .unwrap();
        teacher_grading_decisions::add_teacher_grading_decision(
            conn,
            state.id,
            TeacherDecisionType::CustomPoints,
            8.0,
            None,
            None,
            false,
        )
        .await
        .unwrap();
        user_exercise_states::recalculate_by_id_and_exercise_id(conn, state.id, f.exercise)
            .await
            .unwrap();

        // Also when the score would have been refused for another reason.
        let reset = attempt(ActivityProgress::Initialized, GradingProgress::NotReady);
        for score in [score(1.0, 1.0), no_score(), reset] {
            let outcome = outcome_of(conn, &f, &score).await;
            assert_eq!(outcome, ToolScoreOutcome::OverriddenByTeacher);
            let past_deadline = LtiToolChange::EndExercise(f.exercise);
            let outcome = outcome_after(conn, &f, past_deadline, &score).await;
            assert_eq!(outcome, ToolScoreOutcome::OverriddenByTeacher);
        }
        let outcome = receive(conn, &f, &score(1.0, 1.0)).await;
        assert_eq!(outcome, ToolScoreOutcome::OverriddenByTeacher);
        assert_eq!(submissions(conn, f.exercise).await, 1);
        let kept = user_exercise_states::get_by_id(conn, state.id)
            .await
            .unwrap();
        assert_eq!(kept.score_given, Some(8.0));
        assert_eq!(kept.reviewing_stage, ReviewingStage::ReviewedAndLocked);

        exercises::reset_exercises_for_selected_users(
            conn,
            &[(f.user, vec![f.exercise])],
            None,
            f.course,
            None,
        )
        .await
        .unwrap();
        let outcome = receive(conn, &f, &score(0.5, 1.0)).await;
        assert_eq!(outcome, ToolScoreOutcome::Recorded);
        assert_eq!(exercise_points(conn, f.user, f.exercise).await, Some(5.0));
    }

    async fn state_id(conn: &mut PgConnection, f: &Fixture) -> Uuid {
        let exercise = exercises::get_by_id(conn, f.exercise).await.unwrap();
        user_exercise_states::get_users_current_by_exercise(conn, f.user, &exercise)
            .await
            .unwrap()
            .id
    }

    /// A decision of 0 points with a justification that the learner sees.
    async fn reject(conn: &mut PgConnection, state_id: Uuid, decision: TeacherDecisionType) {
        teacher_grading_decisions::add_teacher_grading_decision(
            conn,
            state_id,
            decision,
            0.0,
            None,
            Some("Not your own work".to_string()),
            false,
        )
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn a_teachers_justification_stays_visible_after_a_later_score() {
        let mut conn = Conn::init().await;
        let mut tx = conn.begin().await;
        let f = fixture(tx.as_mut()).await;
        let conn: &mut PgConnection = tx.as_mut();
        let start = Utc::now() - TimeDelta::minutes(10);
        let at = |minutes, score| ReceivedScore {
            timestamp: start + TimeDelta::minutes(minutes),
            ..score
        };
        receive(conn, &f, &at(0, score(1.0, 1.0))).await;
        let state = state_id(conn, &f).await;
        reject(conn, state, TeacherDecisionType::ZeroPoints).await;

        for score in [at(1, score(0.5, 1.0)), at(2, no_score())] {
            let outcome = receive(conn, &f, &score).await;
            assert_eq!(outcome, ToolScoreOutcome::OverriddenByTeacher);
            let shown = teacher_grading_decisions::try_to_get_latest_grading_decision_still_addressed_to_student(
                conn,
                f.user,
                f.exercise,
            )
            .await
            .unwrap()
            .expect("the decision is shown");
            assert_eq!(shown.justification.as_deref(), Some("Not your own work"));
        }
    }

    #[tokio::test]
    async fn a_score_that_waited_for_a_reset_is_dropped() {
        let url = recreate_isolated_database("lti_tool_scores").await;
        let mut conn = PgConnection::connect(&url).await.unwrap();
        let mut tx = conn.begin().await.unwrap();
        let f = fixture(tx.as_mut()).await;
        receive(&mut tx, &f, &score(1.0, 1.0)).await;
        tx.commit().await.unwrap();

        let mut resetting = conn.begin().await.unwrap();
        exercises::reset_exercises_for_selected_users(
            &mut resetting,
            &[(f.user, vec![f.exercise])],
            None,
            f.course,
            None,
        )
        .await
        .unwrap();
        let mut other = PgConnection::connect(&url).await.unwrap();
        let resetting_pid = backend_pid(&mut resetting).await;
        let waiting_pid = backend_pid(&mut other).await;
        let mut observer = PgConnection::connect(&url).await.unwrap();
        let mut waiting_tx = other.begin().await.unwrap();
        let waiting = score(1.0, 1.0);
        let outcome = {
            let scoring = receive(&mut waiting_tx, &f, &waiting);
            tokio::pin!(scoring);
            run_until_blocked(&mut observer, &mut scoring, waiting_pid, resetting_pid).await;
            resetting.commit().await.unwrap();
            scoring.await
        };
        assert_eq!(outcome, ToolScoreOutcome::DroppedByReset);
        waiting_tx.commit().await.unwrap();
        let exercise = exercises::get_by_id(&mut other, f.exercise).await.unwrap();
        user_exercise_states::get_users_current_by_exercise(&mut other, f.user, &exercise)
            .await
            .expect_err("the score created a state");

        let mut tx = other.begin().await.unwrap();
        let outcome = receive(&mut tx, &f, &score(0.5, 1.0)).await;
        assert_eq!(outcome, ToolScoreOutcome::Recorded);
        assert_eq!(
            exercise_points(&mut tx, f.user, f.exercise).await,
            Some(5.0)
        );
    }

    #[tokio::test]
    async fn comments_are_cleaned_and_cut() {
        let long = "ä".repeat(MAX_COMMENT_CHARS + 1);
        let cut = format!("{}…", "ä".repeat(MAX_COMMENT_CHARS - 1));
        let longest = "ä".repeat(MAX_COMMENT_CHARS);
        let mut conn = Conn::init().await;
        let mut tx = conn.begin().await;
        let f = fixture(tx.as_mut()).await;
        let conn: &mut PgConnection = tx.as_mut();
        for (sent, stored) in [
            ("Well\u{0} done", Some("Well done")),
            ("\u{1b}[31mOne\u{7}\u{85}\r\n\tTwo", Some("[31mOne\n\tTwo")),
            ("\u{0} \u{1}", None),
            (long.as_str(), Some(cut.as_str())),
            (longest.as_str(), Some(longest.as_str())),
        ] {
            let score = ReceivedScore {
                comment: Some(sent.to_string()),
                ..score(1.0, 1.0)
            };
            let outcome = receive(conn, &f, &score).await;
            assert_eq!(outcome, ToolScoreOutcome::Recorded);
            let feedback = latest_feedback(conn, f.user, f.exercise).await;
            assert_eq!(feedback.as_deref(), stored);

            let later = ReceivedScore {
                timestamp: Utc::now(),
                ..score
            };
            let again = receive(conn, &f, &later).await;
            assert_eq!(again, ToolScoreOutcome::Unchanged);
        }
    }

    /// The route resets first, then records the decision on the state that the reset deleted.
    #[tokio::test]
    async fn the_same_score_counts_again_after_reject_and_reset() {
        let mut conn = Conn::init().await;
        let mut tx = conn.begin().await;
        let f = fixture(tx.as_mut()).await;
        let conn: &mut PgConnection = tx.as_mut();
        let recorded = ToolScoreOutcome::Recorded;
        let outcome = receive(conn, &f, &score(0.5, 1.0)).await;
        assert_eq!(outcome, recorded);
        let rejected = state_id(conn, &f).await;
        exercises::reset_progress_by_course_id_user_ids_and_exercise_ids(
            conn,
            f.course,
            &[f.user],
            &[f.exercise],
            None,
            Some("reset-by-staff".to_string()),
        )
        .await
        .unwrap();
        reject(conn, rejected, TeacherDecisionType::RejectAndReset).await;

        let outcome = receive(conn, &f, &score(0.5, 1.0)).await;
        assert_eq!(outcome, recorded);
        assert_ne!(state_id(conn, &f).await, rejected);
    }

    #[tokio::test]
    async fn a_locked_chapter_or_exercise_takes_no_scores() {
        let mut conn = Conn::init().await;
        let mut tx = conn.begin().await;
        let f = fixture(tx.as_mut()).await;
        let conn: &mut PgConnection = tx.as_mut();
        let user = f.user;
        let locked = ToolScoreOutcome::Refused(ToolScoreRefusal::Locked);

        receive(conn, &f, &score(0.5, 1.0)).await;
        let mut savepoint = conn.begin().await.unwrap();
        user_exercise_states::update_reviewing_stage(
            &mut savepoint,
            user,
            CourseOrExamId::Course(f.course),
            f.exercise,
            ReviewingStage::NotAnsweredAndLocked,
        )
        .await
        .unwrap();
        let outcome = outcome_of(&mut savepoint, &f, &score(1.0, 1.0)).await;
        savepoint.rollback().await.unwrap();
        assert_eq!(outcome, locked);

        courses::edit_for_testing(conn, f.course, |it| it.chapter_locking_enabled = true)
            .await
            .unwrap();
        user_chapter_locking_statuses::unlock_chapter(conn, user, f.chapter, f.course)
            .await
            .unwrap();
        let outcome = outcome_of(conn, &f, &score(1.0, 1.0)).await;
        assert_eq!(outcome, ToolScoreOutcome::Recorded);
        user_chapter_locking_statuses::complete_and_lock_chapter(conn, user, f.chapter, f.course)
            .await
            .unwrap();
        for score in [score(1.0, 1.0), no_score()] {
            let outcome = outcome_of(conn, &f, &score).await;
            assert_eq!(outcome, locked);
        }
    }
}
