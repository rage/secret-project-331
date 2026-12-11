//! Sharing a student's graded submissions and paste snapshots via unguessable-token links.
//!
//! A share is a capability on an answer that already exists, not a copy of it. A paste is a share
//! of an ungraded paste snapshot, so pasting never uses a try.

use std::time::Duration;

use crate::domain::exercise_services::answer_snapshots::{RateWindow, longest_window, retry_after};
use crate::prelude::*;
use chrono::Utc;
use headless_lms_models::errors::MessageKey;
use models::exercise_slide_submission_shares::ExerciseSlideSubmissionShare;

/// Share links a user may create per window, over all exercises and including pastes.
const SHARE_LIMITS: &[RateWindow] = &[
    RateWindow {
        length: Duration::from_secs(60),
        max: 10,
    },
    RateWindow {
        length: Duration::from_secs(60 * 60),
        max: 60,
    },
];

/// What a share links to.
#[derive(Debug, Clone, Copy)]
pub enum ShareTarget {
    Submission(Uuid),
    Snapshot(Uuid),
}

/// Mints a new share link; the returned `id` is the unguessable token in the shareable URL.
///
/// Not idempotent: minting twice creates two independent, individually revocable shares. Callers
/// must have verified that the target belongs to `created_by`, and pass whether that user had
/// passed the exercise, which decides who may open the link. Refused with 429
/// `share_rate_limited` past the per-user rate.
pub async fn mint_share(
    conn: &mut PgConnection,
    target: ShareTarget,
    created_by: Uuid,
    shared_answer_passed: bool,
) -> Result<ExerciseSlideSubmissionShare, ControllerError> {
    let mut tx = conn.begin().await?;
    models::exercise_slide_submission_shares::lock_shares_of_user(&mut tx, created_by).await?;
    let now = Utc::now();
    let recent = models::exercise_slide_submission_shares::creation_times_since(
        &mut tx,
        created_by,
        now - longest_window(SHARE_LIMITS),
    )
    .await?;
    if let Some(wait) = retry_after(&recent, now, SHARE_LIMITS) {
        return Err(controller_err!(
            TooManyRequests(Some(wait)),
            "Too many share links created recently; try again later.".to_string()
        )
        .with_message_key(MessageKey::ShareRateLimited));
    }
    let share = match target {
        ShareTarget::Submission(id) => {
            models::exercise_slide_submission_shares::insert(
                &mut tx,
                id,
                created_by,
                shared_answer_passed,
            )
            .await?
        }
        ShareTarget::Snapshot(id) => {
            models::exercise_slide_submission_shares::insert_for_snapshot(
                &mut tx,
                id,
                created_by,
                shared_answer_passed,
            )
            .await?
        }
    };
    tx.commit().await?;
    Ok(share)
}

/// Shares one of the user's graded submissions of a course exercise, recording whether the user
/// had passed the exercise.
///
/// The caller has established that the user may view the exercise. 404 for a submission that is
/// not the user's, belongs to another exercise, or was made in an exam.
pub async fn share_submission(
    conn: &mut PgConnection,
    exercise_slide_submission_id: Uuid,
    exercise_id: Option<Uuid>,
    user_id: Uuid,
) -> Result<ExerciseSlideSubmissionShare, ControllerError> {
    let submission =
        models::exercise_slide_submissions::get_by_id(conn, exercise_slide_submission_id).await?;
    if submission.user_id != user_id
        || submission.deleted_at.is_some()
        || submission.course_id.is_none()
        || exercise_id.is_some_and(|id| id != submission.exercise_id)
    {
        return Err(controller_err!(
            NotFound,
            "No such submission of yours".to_string()
        ));
    }
    let passed = has_passed(conn, user_id, submission.exercise_id).await?;
    mint_share(
        conn,
        ShareTarget::Submission(submission.id),
        user_id,
        passed,
    )
    .await
}

/// Whether the user has full points on the course exercise. Always `false` for an exam exercise.
pub async fn has_passed(
    conn: &mut PgConnection,
    user_id: Uuid,
    exercise_id: Uuid,
) -> ModelResult<bool> {
    let exercise = models::exercises::get_by_id(conn, exercise_id).await?;
    let Some(course_id) = exercise.course_id else {
        return Ok(false);
    };
    let score_given = models::user_exercise_states::get_user_exercise_state_if_exists(
        conn,
        user_id,
        exercise.id,
        models::CourseOrExamId::Course(course_id),
    )
    .await?
    .and_then(|state| state.score_given);
    Ok(score_given
        .is_some_and(|score| models::exercises::is_full_points(score, exercise.score_maximum)))
}

/// The URL a share's token is opened at.
pub fn shared_submission_url(app_conf: &ApplicationConfiguration, share_id: Uuid) -> String {
    format!(
        "{}/shared-submissions/{}",
        app_conf.base_url.trim_end_matches('/'),
        share_id
    )
}
