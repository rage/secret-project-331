//! Storing ungraded snapshots of a student's answer to a slide: pastes, which back a share link, and
//! backups. Any answer an exercise service produces can be snapshotted, whatever its shape.

use std::collections::HashSet;
use std::time::Duration;

use crate::domain::answer_proof::{AnswerProofs, VerifiedProof};
use crate::domain::authorization::{AuthorizationToken, authorize_access_to_course_exercise};
use crate::domain::exercise_services::{answer_uploads, submission_sharing};
use crate::prelude::*;
use chrono::{DateTime, Utc};
use exercise_services_api::AnswerChallengeKind;
use headless_lms_models::errors::MessageKey;
use models::exercise_answer_snapshots::{
    ExerciseAnswerSnapshot, NewExerciseAnswerSnapshot, SnapshotPurpose, SnapshotTaskAnswer,
};
use models::exercise_slide_submission_shares::ExerciseSlideSubmissionShare;
use models::library::grading::{StudentExerciseTaskSubmission, SubmittedAnswer};

/// How many backups of one exercise a user keeps; storing another deletes the oldest. Pastes are
/// not counted, since each one backs a link the user has handed out.
pub const MAX_BACKUPS_PER_USER_AND_EXERCISE: i64 = 20;

/// Live pastes of one exercise a user may hold. Never trimmed, since each backs a handed-out link;
/// further pastes are refused until the user removes links.
pub const MAX_PASTES_PER_USER_AND_EXERCISE: i64 = 200;

/// Pastes a user may store of one exercise per window. Backups need none: they are capped by
/// [`MAX_BACKUPS_PER_USER_AND_EXERCISE`].
const PASTE_LIMITS: &[RateWindow] = &[
    RateWindow {
        length: Duration::from_secs(60),
        max: 3,
    },
    RateWindow {
        length: Duration::from_secs(60 * 60),
        max: 20,
    },
];

/// At most `max` events per sliding `length`.
#[derive(Debug, Clone, Copy)]
pub struct RateWindow {
    pub length: Duration,
    pub max: usize,
}

/// How long until one more event fits every window, in whole seconds (rounded up, as `Retry-After`
/// counts seconds), or `None` when it fits now. `event_times` are past events, oldest first,
/// reaching back at least [`longest_window`].
pub fn retry_after(
    event_times: &[DateTime<Utc>],
    now: DateTime<Utc>,
    windows: &[RateWindow],
) -> Option<Duration> {
    windows
        .iter()
        .filter_map(|window| {
            let length = chrono::Duration::from_std(window.length).ok()?;
            let in_window: Vec<_> = event_times
                .iter()
                .filter(|time| **time > now - length)
                .collect();
            if in_window.len() < window.max {
                return None;
            }
            // The window has room again once the event that fills it from the oldest end expires.
            let freeing = in_window[in_window.len() - window.max];
            let wait = (*freeing + length - now).to_std().ok()?;
            Some(Duration::from_secs(
                wait.as_secs() + u64::from(wait.subsec_nanos() > 0),
            ))
        })
        .max()
}

/// The longest of `windows`, which is how far back [`retry_after`] needs event times.
pub fn longest_window(windows: &[RateWindow]) -> chrono::Duration {
    windows
        .iter()
        .filter_map(|window| chrono::Duration::from_std(window.length).ok())
        .max()
        .unwrap_or_else(chrono::Duration::zero)
}

/// Whose snapshot it is and of what. The caller has established that the user may make it.
#[derive(Debug, Clone, Copy)]
pub struct SnapshotOwner {
    pub user_id: Uuid,
    pub course_id: Uuid,
    pub exercise_id: Uuid,
}

/// A slide's answer, validated by [`verify_slide_answer`].
pub struct VerifiedSlideAnswer {
    exercise_slide_id: Uuid,
    task_answers: Vec<SnapshotTaskAnswer>,
}

impl VerifiedSlideAnswer {
    fn named_upload_ids(&self) -> Vec<Uuid> {
        self.task_answers
            .iter()
            .flat_map(|task_answer| match &task_answer.answer {
                SubmittedAnswer::File {
                    file_upload_ids, ..
                } => file_upload_ids.clone(),
                SubmittedAnswer::Json { .. } => vec![],
            })
            .collect()
    }
}

/// Rejects a course exercise the user may not paste from, share or upload a snapshot's files for:
/// an exam exercise, one whose material or chapter is not open to them, or one of a course they
/// never enrolled on. Returns the exercise's course.
pub async fn authorize_snapshotting(
    conn: &mut PgConnection,
    user_id: Uuid,
    exercise: &models::exercises::Exercise,
) -> Result<(AuthorizationToken, Uuid), ControllerError> {
    let Some(course_id) = exercise.course_id else {
        return Err(controller_err!(
            NotFound,
            "Exam answers cannot be pasted or shared".to_string()
        ));
    };
    let token =
        authorize_access_to_course_exercise(conn, Some(user_id), course_id, exercise.chapter_id)
            .await?;
    verify_was_enrolled(conn, user_id, course_id).await?;
    Ok((token, course_id))
}

/// Rejects a user who never enrolled on the exercise's course. Unlike the client API's
/// `verify_enrolled`, passes a user whose enrollment was removed, who may still keep ungraded
/// snapshots of their own work.
pub async fn verify_was_enrolled(
    conn: &mut PgConnection,
    user_id: Uuid,
    course_id: Uuid,
) -> Result<(), ControllerError> {
    if models::user_course_settings::get_user_course_settings_by_course_id(conn, user_id, course_id)
        .await?
        .is_some()
    {
        return Ok(());
    }
    Err(not_enrolled_error())
}

/// The refusal both enrollment checks report, with the `not_enrolled` key clients branch on.
pub fn not_enrolled_error() -> ControllerError {
    controller_err!(
        BadRequest,
        "User is not enrolled to this exercise's course".to_string()
    )
    .with_message_key(MessageKey::NotEnrolled)
}

/// Checks a slide's answer the way a submit checks it, apart from upload ownership, which
/// [`create_paste`] and [`store_backup`] check under the reaper's lock.
///
/// The slide must belong to the exercise, every task to the slide, at most once each. Each task's
/// answer must be a valid JSON or file answer, and no upload may be named twice.
pub async fn verify_slide_answer(
    conn: &mut PgConnection,
    exercise_id: Uuid,
    exercise_slide_id: Uuid,
    task_submissions: &[StudentExerciseTaskSubmission],
) -> Result<VerifiedSlideAnswer, ControllerError> {
    let slide = models::exercise_slides::get_exercise_slide(conn, exercise_slide_id).await?;
    if slide.exercise_id != exercise_id {
        return Err(controller_err!(
            BadRequest,
            "The exercise slide does not belong to this exercise".to_string()
        ));
    }
    if task_submissions.is_empty() {
        return Err(controller_err!(
            BadRequest,
            "The answer names no exercise tasks".to_string()
        ));
    }
    let slide_task_ids: HashSet<Uuid> =
        models::exercise_tasks::get_exercise_tasks_by_exercise_slide_id::<Vec<_>>(
            conn,
            &exercise_slide_id,
        )
        .await?
        .into_iter()
        .map(|task| task.id)
        .collect();
    let mut answered = HashSet::with_capacity(task_submissions.len());
    let mut task_answers = Vec::with_capacity(task_submissions.len());
    for task_submission in task_submissions {
        if !slide_task_ids.contains(&task_submission.exercise_task_id) {
            return Err(controller_err!(
                BadRequest,
                "An exercise task does not belong to the exercise slide".to_string()
            ));
        }
        if !answered.insert(task_submission.exercise_task_id) {
            return Err(controller_err!(
                BadRequest,
                "An exercise task is answered more than once".to_string()
            ));
        }
        let answer = task_submission.to_submitted_answer()?;
        if let SubmittedAnswer::File {
            file_upload_ids, ..
        } = &answer
        {
            answer_uploads::verify_answer_names_uploads(file_upload_ids)?;
        }
        task_answers.push(SnapshotTaskAnswer {
            exercise_task_id: task_submission.exercise_task_id,
            answer,
        });
    }
    let answer = VerifiedSlideAnswer {
        exercise_slide_id,
        task_answers,
    };
    answer_uploads::verify_uploads_are_distinct(&answer.named_upload_ids())?;
    Ok(answer)
}

/// Checks the snapshot's proof of work before its transaction; see [`AnswerProofs::verify`].
async fn verify_proof(
    conn: &mut PgConnection,
    owner: SnapshotOwner,
    answer: &VerifiedSlideAnswer,
    proofs: &AnswerProofs,
    proof_header: Option<&str>,
    kind: AnswerChallengeKind,
) -> Result<VerifiedProof, ControllerError> {
    // Only course exercises are snapshotted, so never an exam's.
    proofs
        .verify(
            conn,
            owner.user_id,
            owner.exercise_id,
            false,
            kind,
            proof_header,
            &answer.named_upload_ids(),
        )
        .await
}

/// Inserts the snapshot after locking and re-checking its uploads, and spends its proof.
async fn insert_snapshot(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    owner: SnapshotOwner,
    answer: VerifiedSlideAnswer,
    purpose: SnapshotPurpose,
    proof: &VerifiedProof,
) -> Result<ExerciseAnswerSnapshot, ControllerError> {
    let upload_ids = answer.named_upload_ids();
    if !upload_ids.is_empty() {
        answer_uploads::lock_and_verify_uploads_are_usable(
            tx,
            owner.exercise_id,
            owner.user_id,
            &upload_ids,
        )
        .await?;
    }
    proof.spend(tx, &upload_ids).await?;
    Ok(models::exercise_answer_snapshots::insert(
        tx,
        NewExerciseAnswerSnapshot {
            user_id: owner.user_id,
            course_id: owner.course_id,
            exercise_id: owner.exercise_id,
            exercise_slide_id: answer.exercise_slide_id,
            purpose,
        },
        &answer.task_answers,
    )
    .await?)
}

/// Stores a backup, then trims the user's backups of the exercise to
/// [`MAX_BACKUPS_PER_USER_AND_EXERCISE`]. `proof_header` must carry a solved backup challenge.
///
/// No deadline, try limit or chapter lock applies, because a snapshot is never graded.
pub async fn store_backup(
    conn: &mut PgConnection,
    owner: SnapshotOwner,
    answer: VerifiedSlideAnswer,
    proofs: &AnswerProofs,
    proof_header: Option<&str>,
) -> Result<ExerciseAnswerSnapshot, ControllerError> {
    let proof = verify_proof(
        conn,
        owner,
        &answer,
        proofs,
        proof_header,
        AnswerChallengeKind::Backup,
    )
    .await?;
    let mut tx = conn.begin().await?;
    let snapshot = insert_snapshot(&mut tx, owner, answer, SnapshotPurpose::Backup, &proof).await?;
    models::exercise_answer_snapshots::delete_backups_beyond(
        &mut tx,
        owner.user_id,
        owner.exercise_id,
        MAX_BACKUPS_PER_USER_AND_EXERCISE,
    )
    .await?;
    tx.commit().await?;
    proof.record(proofs).await;
    Ok(snapshot)
}

/// Stores a paste and its share link in one transaction, so a failure leaves no paste without a
/// link. `proof_header` must carry a solved answer challenge.
///
/// Refused with 429: `paste_limit_reached` at [`MAX_PASTES_PER_USER_AND_EXERCISE`] live pastes of
/// the exercise, `paste_rate_limited` past the per-exercise rate, `share_rate_limited` past the
/// per-user share rate. No deadline, try limit or chapter lock applies: a paste is never graded.
pub async fn create_paste(
    conn: &mut PgConnection,
    owner: SnapshotOwner,
    answer: VerifiedSlideAnswer,
    proofs: &AnswerProofs,
    proof_header: Option<&str>,
) -> Result<ExerciseSlideSubmissionShare, ControllerError> {
    let proof = verify_proof(
        conn,
        owner,
        &answer,
        proofs,
        proof_header,
        AnswerChallengeKind::Answer,
    )
    .await?;
    let mut tx = conn.begin().await?;
    models::exercise_answer_snapshots::lock_pastes_of_user_and_exercise(
        &mut tx,
        owner.user_id,
        owner.exercise_id,
    )
    .await?;
    if models::exercise_answer_snapshots::count_pastes(&mut tx, owner.user_id, owner.exercise_id)
        .await?
        >= MAX_PASTES_PER_USER_AND_EXERCISE
    {
        return Err(controller_err!(
            TooManyRequests(None),
            "You have stored the maximum number of pastes of this exercise.".to_string()
        )
        .with_message_key(MessageKey::PasteLimitReached));
    }
    let now = Utc::now();
    let recent = models::exercise_answer_snapshots::paste_times_since(
        &mut tx,
        owner.user_id,
        owner.exercise_id,
        now - longest_window(PASTE_LIMITS),
    )
    .await?;
    if let Some(wait) = retry_after(&recent, now, PASTE_LIMITS) {
        return Err(controller_err!(
            TooManyRequests(Some(wait)),
            "Too many pastes of this exercise; try again later.".to_string()
        )
        .with_message_key(MessageKey::PasteRateLimited));
    }
    let passed = submission_sharing::has_passed(&mut tx, owner.user_id, owner.exercise_id).await?;
    let snapshot = insert_snapshot(&mut tx, owner, answer, SnapshotPurpose::Paste, &proof).await?;
    let share = submission_sharing::mint_share(
        &mut tx,
        submission_sharing::ShareTarget::Snapshot(snapshot.id),
        owner.user_id,
        passed,
    )
    .await?;
    tx.commit().await?;
    proof.record(proofs).await;
    Ok(share)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(seconds_ago: i64, now: DateTime<Utc>) -> DateTime<Utc> {
        now - chrono::Duration::seconds(seconds_ago)
    }

    #[test]
    fn an_event_that_fits_every_window_needs_no_wait() {
        let now = Utc::now();
        assert_eq!(retry_after(&[], now, PASTE_LIMITS), None);
        assert_eq!(
            retry_after(&[at(50, now), at(10, now)], now, PASTE_LIMITS),
            None
        );
    }

    #[test]
    fn a_full_window_waits_until_its_oldest_event_expires() {
        let now = Utc::now();
        let wait = retry_after(&[at(50, now), at(20, now), at(10, now)], now, PASTE_LIMITS)
            .expect("the minute is full");
        assert_eq!(wait.as_secs(), 10);
    }

    #[test]
    fn the_longest_wait_of_the_full_windows_wins() {
        let now = Utc::now();
        let mut hour: Vec<_> = (0..20).map(|i| at(3000 - i * 100, now)).collect();
        hour.sort();
        let wait = retry_after(&hour, now, PASTE_LIMITS).expect("the hour is full");
        assert_eq!(wait.as_secs(), 600);
    }

    #[test]
    fn a_wait_with_a_fraction_of_a_second_rounds_up() {
        let now = Utc::now();
        let oldest = now - chrono::Duration::milliseconds(50_200);
        let wait = retry_after(&[oldest, at(20, now), at(10, now)], now, PASTE_LIMITS)
            .expect("the minute is full");
        assert_eq!(wait, Duration::from_secs(10));
    }
}
