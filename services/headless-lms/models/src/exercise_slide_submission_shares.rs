use std::collections::HashSet;

use crate::{exercise_tasks::CourseMaterialExerciseTask, exercises::Exercise, prelude::*};

/// A shareable link to an exercise-slide submission or to an ungraded answer snapshot; exactly one
/// of the two ids is set. The `id` is the unguessable token used in the shareable URL; a viewer
/// resolves the token back to what it points at.
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, sqlx::FromRow, utoipa::ToSchema)]
pub struct ExerciseSlideSubmissionShare {
    pub id: Uuid,
    pub exercise_slide_submission_id: Option<Uuid>,
    pub exercise_answer_snapshot_id: Option<Uuid>,
    pub created_by: Uuid,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
    /// Whether the sharer had full points on the exercise when the link was created, which decides
    /// who besides course staff may open it.
    pub shared_answer_passed: bool,
}

/// What a share-link holder is shown: the shared answer, without the model solution or anything
/// that identifies the student.
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, utoipa::ToSchema)]
pub struct SharedSubmissionInfo {
    pub exercise: Exercise,
    pub tasks: Vec<CourseMaterialExerciseTask>,
    pub created_at: DateTime<Utc>,
    /// `false` for a paste or backup snapshot, which is stored but never graded.
    pub is_graded: bool,
    /// The course material page the exercise is on; `None` for an exam exercise.
    pub exercise_page_url: Option<String>,
}

/// Creates a share link to a graded submission; [`insert_for_snapshot`] shares a snapshot.
pub async fn insert(
    conn: &mut PgConnection,
    exercise_slide_submission_id: Uuid,
    created_by: Uuid,
    shared_answer_passed: bool,
) -> ModelResult<ExerciseSlideSubmissionShare> {
    // clock_timestamp(), not now(): the rate limit is checked after the transaction waited on a
    // lock, and a transaction-start time would age the new share by that wait.
    let row = sqlx::query_as!(
        ExerciseSlideSubmissionShare,
        r#"
INSERT INTO exercise_slide_submission_shares (
    exercise_slide_submission_id,
    created_by,
    shared_answer_passed,
    created_at
  )
VALUES ($1, $2, $3, clock_timestamp())
RETURNING *
        "#,
        exercise_slide_submission_id,
        created_by,
        shared_answer_passed,
    )
    .fetch_one(conn)
    .await?;
    Ok(row)
}

/// Creates a share link to an ungraded snapshot; [`insert`] shares a submission.
pub async fn insert_for_snapshot(
    conn: &mut PgConnection,
    exercise_answer_snapshot_id: Uuid,
    created_by: Uuid,
    shared_answer_passed: bool,
) -> ModelResult<ExerciseSlideSubmissionShare> {
    // clock_timestamp(), not now(): see `insert`.
    let row = sqlx::query_as!(
        ExerciseSlideSubmissionShare,
        r#"
INSERT INTO exercise_slide_submission_shares (
    exercise_answer_snapshot_id,
    created_by,
    shared_answer_passed,
    created_at
  )
VALUES ($1, $2, $3, clock_timestamp())
RETURNING *
        "#,
        exercise_answer_snapshot_id,
        created_by,
        shared_answer_passed,
    )
    .fetch_one(conn)
    .await?;
    Ok(row)
}

pub async fn get_by_id(
    conn: &mut PgConnection,
    id: Uuid,
) -> ModelResult<ExerciseSlideSubmissionShare> {
    let row = sqlx::query_as!(
        ExerciseSlideSubmissionShare,
        r#"
SELECT s.*
FROM exercise_slide_submission_shares AS s
  JOIN users AS u ON u.id = s.created_by
WHERE s.id = $1
  AND s.deleted_at IS NULL
  AND u.deleted_at IS NULL
        "#,
        id,
    )
    .fetch_one(conn)
    .await?;
    Ok(row)
}

/// A live share of an answer to an exercise, as listed to the course's staff.
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, utoipa::ToSchema)]
pub struct ExerciseAnswerShare {
    /// The token the shared view takes.
    pub share_id: Uuid,
    /// The student whose answer it is.
    pub user_id: Uuid,
    pub created_at: DateTime<Utc>,
    /// `false` for a paste, which is never graded.
    pub is_graded: bool,
}

/// The live shares of answers to the exercise, pastes and shared submissions alike, newest first.
pub async fn list_for_exercise(
    conn: &mut PgConnection,
    exercise_id: Uuid,
) -> ModelResult<Vec<ExerciseAnswerShare>> {
    let rows = sqlx::query_as!(
        ExerciseAnswerShare,
        r#"
SELECT s.id AS share_id,
  s.created_by AS user_id,
  s.created_at,
  (s.exercise_slide_submission_id IS NOT NULL) AS "is_graded!"
FROM exercise_slide_submission_shares AS s
  LEFT JOIN exercise_slide_submissions AS ess ON ess.id = s.exercise_slide_submission_id
  LEFT JOIN exercise_answer_snapshots AS eas ON eas.id = s.exercise_answer_snapshot_id
WHERE s.deleted_at IS NULL
  AND (
    ess.exercise_id = $1
    OR eas.exercise_id = $1
  )
ORDER BY s.created_at DESC,
  s.id DESC
        "#,
        exercise_id,
    )
    .fetch_all(conn)
    .await?;
    Ok(rows)
}

/// A live share the user has minted, as listed to them so they can withdraw it.
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, utoipa::ToSchema)]
pub struct OwnSubmissionShare {
    /// The token the shared view takes.
    pub share_id: Uuid,
    pub created_at: DateTime<Utc>,
    pub exercise_id: Uuid,
    pub exercise_name: String,
    pub course_name: Option<String>,
    /// `false` for a paste, which is never graded.
    pub is_graded: bool,
}

/// The shares the user has minted, newest first, so they can be reviewed and withdrawn.
pub async fn list_by_creator(
    conn: &mut PgConnection,
    created_by: Uuid,
) -> ModelResult<Vec<OwnSubmissionShare>> {
    let rows = sqlx::query_as!(
        OwnSubmissionShare,
        r#"
SELECT s.id AS share_id,
  s.created_at,
  e.id AS exercise_id,
  e.name AS exercise_name,
  c.name AS "course_name?",
  (s.exercise_slide_submission_id IS NOT NULL) AS "is_graded!"
FROM exercise_slide_submission_shares AS s
  LEFT JOIN exercise_slide_submissions AS ess ON ess.id = s.exercise_slide_submission_id
  LEFT JOIN exercise_answer_snapshots AS eas ON eas.id = s.exercise_answer_snapshot_id
  JOIN exercises AS e ON e.id = COALESCE(ess.exercise_id, eas.exercise_id)
  LEFT JOIN courses AS c ON c.id = e.course_id
WHERE s.created_by = $1
  AND s.deleted_at IS NULL
  AND ess.deleted_at IS NULL
  AND eas.deleted_at IS NULL
ORDER BY s.created_at DESC,
  s.id DESC
        "#,
        created_by,
    )
    .fetch_all(conn)
    .await?;
    Ok(rows)
}

/// When the user minted each share since `since`, oldest first. Revoked shares are included, so
/// that revoking one does not hand its rate-limit slot back.
pub async fn creation_times_since(
    conn: &mut PgConnection,
    created_by: Uuid,
    since: DateTime<Utc>,
) -> ModelResult<Vec<DateTime<Utc>>> {
    let rows = sqlx::query_scalar!(
        r#"
SELECT created_at
FROM exercise_slide_submission_shares
WHERE created_by = $1
  AND created_at >= $2
ORDER BY created_at
        "#,
        created_by,
        since,
    )
    .fetch_all(conn)
    .await?;
    Ok(rows)
}

/// Serializes the user's share minting until the transaction ends, so that a count read under it
/// stays true until the insert.
pub async fn lock_shares_of_user(conn: &mut PgConnection, created_by: Uuid) -> ModelResult<()> {
    sqlx::query!(
        "SELECT pg_advisory_xact_lock(hashtextextended('exercise_slide_submission_shares:' || $1::uuid::text, 0))",
        created_by,
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// Which of `submission_or_snapshot_ids` the user has a live share of.
pub async fn shared_among(
    conn: &mut PgConnection,
    created_by: Uuid,
    submission_or_snapshot_ids: &[Uuid],
) -> ModelResult<HashSet<Uuid>> {
    let rows = sqlx::query!(
        r#"
SELECT exercise_slide_submission_id,
  exercise_answer_snapshot_id
FROM exercise_slide_submission_shares
WHERE created_by = $1
  AND (
    exercise_slide_submission_id = ANY($2)
    OR exercise_answer_snapshot_id = ANY($2)
  )
  AND deleted_at IS NULL
        "#,
        created_by,
        submission_or_snapshot_ids,
    )
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .filter_map(|row| {
            row.exercise_slide_submission_id
                .or(row.exercise_answer_snapshot_id)
        })
        .collect())
}

/// Withdraws a share, which [`get_by_id`] then stops resolving. Scoped to the creator, so the
/// unguessable token is not itself authority to revoke — only to view.
///
/// `false` means there was no live share with that id belonging to this user.
pub async fn revoke(conn: &mut PgConnection, id: Uuid, created_by: Uuid) -> ModelResult<bool> {
    let revoked = sqlx::query_scalar!(
        r#"
UPDATE exercise_slide_submission_shares
SET deleted_at = now()
WHERE id = $1
  AND created_by = $2
  AND deleted_at IS NULL
RETURNING id
        "#,
        id,
        created_by,
    )
    .fetch_optional(conn)
    .await?;
    Ok(revoked.is_some())
}

/// Withdraws every live share of one submission or snapshot at once — the operation a user actually
/// wants after sharing the same answer more than once.
pub async fn revoke_all_for_submission_or_snapshot(
    conn: &mut PgConnection,
    submission_or_snapshot_id: Uuid,
    created_by: Uuid,
) -> ModelResult<u64> {
    let revoked = sqlx::query!(
        r#"
UPDATE exercise_slide_submission_shares
SET deleted_at = now()
WHERE (
    exercise_slide_submission_id = $1
    OR exercise_answer_snapshot_id = $1
  )
  AND created_by = $2
  AND deleted_at IS NULL
        "#,
        submission_or_snapshot_id,
        created_by,
    )
    .execute(conn)
    .await?
    .rows_affected();
    Ok(revoked)
}

/// Moves a share's creation time `age` into the past, out of the share rate limit's windows.
///
/// Nothing in production backdates a share; this exists for tests, and is not `#[cfg(test)]`
/// because `bin/sqlx-prepare` caches only the library's queries.
pub async fn backdate(conn: &mut PgConnection, id: Uuid, age: chrono::Duration) -> ModelResult<()> {
    sqlx::query!(
        "
UPDATE exercise_slide_submission_shares
SET created_at = now() - $2::interval
WHERE id = $1
",
        id,
        age as chrono::Duration
    )
    .execute(conn)
    .await?;
    Ok(())
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::exercise_slide_submissions::{
        NewExerciseSlideSubmission, insert_exercise_slide_submission,
    };
    use crate::exercise_task_gradings::UserPointsUpdateStrategy;
    use crate::test_helper::*;

    async fn insert_submission(
        tx: &mut PgConnection,
        course_id: Uuid,
        user_id: Uuid,
        exercise_id: Uuid,
        exercise_slide_id: Uuid,
    ) -> Uuid {
        insert_exercise_slide_submission(
            tx,
            NewExerciseSlideSubmission {
                exercise_slide_id,
                course_id: Some(course_id),
                exam_id: None,
                user_id,
                exercise_id,
                user_points_update_strategy:
                    UserPointsUpdateStrategy::CanAddPointsAndCanRemovePoints,
            },
        )
        .await
        .unwrap()
        .id
    }

    /// A share link is forwardable and permanent unless its creator can withdraw it, which is the
    /// whole point of the soft-delete column.
    #[tokio::test]
    async fn a_creator_can_revoke_a_share_and_it_stops_resolving() {
        insert_data!(:tx, user:user_id, :org, course:course_id, instance:_instance, course_module:_cm, chapter:_chapter, page:_page, exercise:exercise_id, slide:slide_id, task:_task);
        let submission_id =
            insert_submission(tx.as_mut(), course_id, user_id, exercise_id, slide_id).await;
        let share = insert(tx.as_mut(), submission_id, user_id, false)
            .await
            .unwrap();

        assert_eq!(get_by_id(tx.as_mut(), share.id).await.unwrap().id, share.id);
        assert_eq!(
            list_by_creator(tx.as_mut(), user_id)
                .await
                .unwrap()
                .iter()
                .map(|s| s.share_id)
                .collect::<Vec<_>>(),
            vec![share.id]
        );

        assert!(revoke(tx.as_mut(), share.id, user_id).await.unwrap());
        assert!(
            get_by_id(tx.as_mut(), share.id).await.is_err(),
            "a revoked share must no longer resolve"
        );
        assert!(
            list_by_creator(tx.as_mut(), user_id)
                .await
                .unwrap()
                .is_empty()
        );
        assert!(
            !revoke(tx.as_mut(), share.id, user_id).await.unwrap(),
            "revoking twice must be a no-op, not a second success"
        );
        tx.rollback().await;
    }

    #[tokio::test]
    async fn deleting_the_account_ends_its_share_links() {
        insert_data!(:tx, user:user_id, :org, course:course_id, instance:_instance, course_module:_cm, chapter:_chapter, page:_page, exercise:exercise_id, slide:slide_id, task:_task);
        let submission_id =
            insert_submission(tx.as_mut(), course_id, user_id, exercise_id, slide_id).await;
        let share = insert(tx.as_mut(), submission_id, user_id, false)
            .await
            .unwrap();

        crate::users::delete_user(tx.as_mut(), user_id)
            .await
            .unwrap();
        assert!(get_by_id(tx.as_mut(), share.id).await.is_err());
        tx.rollback().await;
    }

    /// Deleting the exercise leaves its links open, so the sharer must still be able to remove them.
    #[tokio::test]
    async fn links_to_a_deleted_exercise_stay_listed_for_removal() {
        insert_data!(:tx, user:user_id, :org, course:course_id, instance:_instance, course_module:_cm, chapter:_chapter, page:page_id, exercise:exercise_id, slide:slide_id, task:_task);
        let submission_id =
            insert_submission(tx.as_mut(), course_id, user_id, exercise_id, slide_id).await;
        let share = insert(tx.as_mut(), submission_id, user_id, false)
            .await
            .unwrap();

        crate::exercises::delete_exercises_by_page_id(tx.as_mut(), page_id)
            .await
            .unwrap();
        assert_eq!(get_by_id(tx.as_mut(), share.id).await.unwrap().id, share.id);
        assert_eq!(
            list_by_creator(tx.as_mut(), user_id)
                .await
                .unwrap()
                .iter()
                .map(|s| s.share_id)
                .collect::<Vec<_>>(),
            vec![share.id]
        );
        tx.rollback().await;
    }

    /// Holding the token is authority to view, not to withdraw.
    #[tokio::test]
    async fn another_user_cannot_revoke_someone_elses_share() {
        insert_data!(:tx, user:user_id, :org, course:course_id, instance:_instance, course_module:_cm, chapter:_chapter, page:_page, exercise:exercise_id, slide:slide_id, task:_task);
        let other_user = crate::users::insert(
            tx.as_mut(),
            PKeyPolicy::Generate,
            "share-thief@example.com",
            None,
            None,
        )
        .await
        .unwrap();
        let submission_id =
            insert_submission(tx.as_mut(), course_id, user_id, exercise_id, slide_id).await;
        let share = insert(tx.as_mut(), submission_id, user_id, false)
            .await
            .unwrap();

        assert!(!revoke(tx.as_mut(), share.id, other_user).await.unwrap());
        assert_eq!(get_by_id(tx.as_mut(), share.id).await.unwrap().id, share.id);
        tx.rollback().await;
    }

    /// Sharing is not idempotent, so withdrawing one link would otherwise leave the others live.
    #[tokio::test]
    async fn revoking_by_submission_withdraws_every_share_of_it() {
        insert_data!(:tx, user:user_id, :org, course:course_id, instance:_instance, course_module:_cm, chapter:_chapter, page:_page, exercise:exercise_id, slide:slide_id, task:_task);
        let submission_id =
            insert_submission(tx.as_mut(), course_id, user_id, exercise_id, slide_id).await;
        let other_submission =
            insert_submission(tx.as_mut(), course_id, user_id, exercise_id, slide_id).await;
        let first = insert(tx.as_mut(), submission_id, user_id, false)
            .await
            .unwrap();
        let second = insert(tx.as_mut(), submission_id, user_id, false)
            .await
            .unwrap();
        let unrelated = insert(tx.as_mut(), other_submission, user_id, false)
            .await
            .unwrap();

        assert_eq!(
            revoke_all_for_submission_or_snapshot(tx.as_mut(), submission_id, user_id)
                .await
                .unwrap(),
            2
        );
        assert!(get_by_id(tx.as_mut(), first.id).await.is_err());
        assert!(get_by_id(tx.as_mut(), second.id).await.is_err());
        assert_eq!(
            get_by_id(tx.as_mut(), unrelated.id).await.unwrap().id,
            unrelated.id,
            "another submission's share must be untouched"
        );
        tx.rollback().await;
    }

    /// A reset ends the links to the reset submissions, so it must end the links to snapshots too.
    #[tokio::test]
    async fn teacher_resets_revoke_snapshot_shares() {
        insert_data!(:tx, user:user_id, :org, course:course_id, instance:_instance, course_module:_cm, chapter:_chapter, page:_page, exercise:exercise_id, slide:slide_id, task:task_id);
        let share_snapshot = async |tx: &mut PgConnection| {
            let snapshot = crate::exercise_answer_snapshots::insert(
                tx,
                crate::exercise_answer_snapshots::NewExerciseAnswerSnapshot {
                    user_id,
                    course_id,
                    exercise_id,
                    exercise_slide_id: slide_id,
                    purpose: crate::exercise_answer_snapshots::SnapshotPurpose::Paste,
                },
                &[crate::exercise_answer_snapshots::SnapshotTaskAnswer {
                    exercise_task_id: task_id,
                    answer: crate::library::grading::SubmittedAnswer::Json {
                        data: serde_json::json!({}),
                    },
                }],
            )
            .await
            .unwrap();
            insert_for_snapshot(tx, snapshot.id, user_id, false)
                .await
                .unwrap()
        };

        let share = share_snapshot(tx.as_mut()).await;
        crate::exercises::reset_exercises_for_selected_users(
            tx.as_mut(),
            &[(user_id, vec![exercise_id])],
            None,
            course_id,
            None,
        )
        .await
        .unwrap();
        assert!(get_by_id(tx.as_mut(), share.id).await.is_err());

        let share = share_snapshot(tx.as_mut()).await;
        crate::course_instances::reset_progress_on_course_instance_for_user(
            tx.as_mut(),
            user_id,
            course_id,
        )
        .await
        .unwrap();
        assert!(get_by_id(tx.as_mut(), share.id).await.is_err());
        assert_eq!(
            crate::exercise_answer_snapshots::count_pastes(tx.as_mut(), user_id, exercise_id)
                .await
                .unwrap(),
            0,
            "a reset must delete the pastes, not only end their links"
        );
        tx.rollback().await;
    }
}
