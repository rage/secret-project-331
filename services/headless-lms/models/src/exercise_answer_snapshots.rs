//! Ungraded copies of a student's answer to one exercise slide: a paste to share, or a backup kept
//! before local changes are discarded.
//!
//! Deliberately a table of their own rather than a kind of `exercise_slide_submissions` row: every
//! query that grades, counts tries, awards points, picks peer reviews or computes completion reads
//! that table, and none of them has to remember to skip snapshots. Each task's answer is stored the
//! way a submitted one is, so any answer an exercise service produces can be snapshotted.

use std::collections::HashMap;

use crate::{
    error::missing_model_error,
    exercise_service_info::ExerciseServiceInfoApi,
    exercise_task_submissions::{AnswerFile, AnswerKind, ExerciseTaskSubmission, answer_columns},
    exercise_tasks::{CourseMaterialExerciseTask, ExerciseTask},
    library::grading::SubmittedAnswer,
    prelude::*,
};
use futures::future::BoxFuture;
use url::Url;

/// Why a snapshot was stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[sqlx(
    type_name = "exercise_answer_snapshot_purpose",
    rename_all = "snake_case"
)]
#[serde(rename_all = "snake_case")]
pub enum SnapshotPurpose {
    Paste,
    Backup,
}

/// A stored, ungraded copy of a student's answer to one slide.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExerciseAnswerSnapshot {
    pub id: Uuid,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
    pub user_id: Uuid,
    pub course_id: Uuid,
    pub exercise_id: Uuid,
    pub exercise_slide_id: Uuid,
    pub purpose: SnapshotPurpose,
}

/// What [`insert`] records, apart from the task answers.
pub struct NewExerciseAnswerSnapshot {
    pub user_id: Uuid,
    pub course_id: Uuid,
    pub exercise_id: Uuid,
    pub exercise_slide_id: Uuid,
    pub purpose: SnapshotPurpose,
}

/// One task's answer in a snapshot.
#[derive(Debug, Clone, PartialEq)]
pub struct SnapshotTaskAnswer {
    pub exercise_task_id: Uuid,
    pub answer: SubmittedAnswer,
}

/// One task answer of a snapshot as stored.
#[derive(Debug, Clone, PartialEq)]
pub struct SnapshotTaskRow {
    pub id: Uuid,
    pub exercise_task_id: Uuid,
    pub answer_kind: AnswerKind,
    pub data_json: Option<serde_json::Value>,
}

/// One file of a snapshot, joined with the `file_uploads` row it points at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SnapshotFile {
    pub exercise_task_id: Uuid,
    pub file_upload_id: Uuid,
    pub name: String,
    pub mime: String,
    pub size_bytes: Option<i64>,
    pub order_number: i32,
}

/// Records a snapshot and its task answers.
///
/// The caller must already hold the named uploads' row locks in the same transaction (see
/// `exercise_answer_uploads::lock_for_exercise_and_user`), or the reaper may retire them first.
/// The task ids are not checked against the slide; the caller does that.
pub async fn insert(
    conn: &mut PgConnection,
    snapshot: NewExerciseAnswerSnapshot,
    task_answers: &[SnapshotTaskAnswer],
) -> ModelResult<ExerciseAnswerSnapshot> {
    let mut tx = conn.begin().await?;
    // clock_timestamp(), not now(): see `exercise_slide_submission_shares::insert`.
    let res = sqlx::query_as!(
        ExerciseAnswerSnapshot,
        r#"
INSERT INTO exercise_answer_snapshots (
    user_id,
    course_id,
    exercise_id,
    exercise_slide_id,
    purpose,
    created_at
  )
VALUES ($1, $2, $3, $4, $5, clock_timestamp())
RETURNING *
"#,
        snapshot.user_id,
        snapshot.course_id,
        snapshot.exercise_id,
        snapshot.exercise_slide_id,
        snapshot.purpose as SnapshotPurpose,
    )
    .fetch_one(&mut *tx)
    .await?;
    for task_answer in task_answers {
        let columns = answer_columns(&task_answer.answer)?;
        let task_row_id = sqlx::query_scalar!(
            r#"
INSERT INTO exercise_answer_snapshot_tasks (
    exercise_answer_snapshot_id,
    exercise_task_id,
    answer_kind,
    data_json
  )
VALUES ($1, $2, $3, $4)
RETURNING id
"#,
            res.id,
            task_answer.exercise_task_id,
            columns.answer_kind as AnswerKind,
            columns.data_json,
        )
        .fetch_one(&mut *tx)
        .await?;
        if let Some(file_upload_ids) = columns.file_upload_ids {
            sqlx::query!(
                "
INSERT INTO exercise_answer_snapshot_files (
    exercise_answer_snapshot_task_id,
    file_upload_id,
    order_number
  )
SELECT $1,
  file_upload_id,
  (ordinality - 1)::integer
FROM UNNEST($2::uuid []) WITH ORDINALITY AS t(file_upload_id, ordinality)
",
                task_row_id,
                file_upload_ids
            )
            .execute(&mut *tx)
            .await?;
        }
    }
    tx.commit().await?;
    Ok(res)
}

/// The live snapshot with this id, or `None` when there is none, so a caller can fall back to
/// treating the id as a submission id.
pub async fn try_get_by_id(
    conn: &mut PgConnection,
    id: Uuid,
) -> ModelResult<Option<ExerciseAnswerSnapshot>> {
    let res = sqlx::query_as!(
        ExerciseAnswerSnapshot,
        r#"
SELECT *
FROM exercise_answer_snapshots
WHERE id = $1
  AND deleted_at IS NULL
"#,
        id
    )
    .fetch_optional(conn)
    .await?;
    Ok(res)
}

/// The live snapshot with this id; `RecordNotFound` when there is none.
pub async fn get_by_id(conn: &mut PgConnection, id: Uuid) -> ModelResult<ExerciseAnswerSnapshot> {
    try_get_by_id(conn, id)
        .await?
        .ok_or_else(missing_model_error(
            ModelErrorType::RecordNotFound,
            "Snapshot not found",
        ))
}

/// The user's live snapshots of an exercise, newest first.
pub async fn get_by_user_and_exercise(
    conn: &mut PgConnection,
    user_id: Uuid,
    exercise_id: Uuid,
) -> ModelResult<Vec<ExerciseAnswerSnapshot>> {
    let res = sqlx::query_as!(
        ExerciseAnswerSnapshot,
        r#"
SELECT *
FROM exercise_answer_snapshots
WHERE user_id = $1
  AND exercise_id = $2
  AND deleted_at IS NULL
ORDER BY created_at DESC,
  id DESC
"#,
        user_id,
        exercise_id
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

/// The snapshot's task answers in the slide's task order; [`get_files`] has their files.
pub async fn get_task_rows(
    conn: &mut PgConnection,
    snapshot_id: Uuid,
) -> ModelResult<Vec<SnapshotTaskRow>> {
    let res = sqlx::query_as!(
        SnapshotTaskRow,
        r#"
SELECT st.id,
  st.exercise_task_id,
  st.answer_kind,
  st.data_json
FROM exercise_answer_snapshot_tasks AS st
  JOIN exercise_tasks AS et ON et.id = st.exercise_task_id
WHERE st.exercise_answer_snapshot_id = $1
  AND st.deleted_at IS NULL
ORDER BY et.order_number,
  st.id
"#,
        snapshot_id
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

/// The snapshot's files, task by task in the slide's task order and each task's files in the order
/// they were named. A reaped file is omitted.
pub async fn get_files(
    conn: &mut PgConnection,
    snapshot_id: Uuid,
) -> ModelResult<Vec<SnapshotFile>> {
    let res = sqlx::query_as!(
        SnapshotFile,
        "
SELECT st.exercise_task_id,
  sf.file_upload_id,
  fu.name,
  fu.mime,
  fu.size_bytes,
  sf.order_number
FROM exercise_answer_snapshot_tasks AS st
  JOIN exercise_tasks AS et ON et.id = st.exercise_task_id
  JOIN exercise_answer_snapshot_files AS sf ON sf.exercise_answer_snapshot_task_id = st.id
  JOIN file_uploads AS fu ON fu.id = sf.file_upload_id
WHERE st.exercise_answer_snapshot_id = $1
  AND st.deleted_at IS NULL
  AND sf.deleted_at IS NULL
  AND fu.deleted_at IS NULL
ORDER BY et.order_number,
  st.id,
  sf.order_number
",
        snapshot_id
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

/// How many pastes of the exercise the user keeps a live link to; removing a paste's links frees
/// its place under the cap.
pub async fn count_pastes(
    conn: &mut PgConnection,
    user_id: Uuid,
    exercise_id: Uuid,
) -> ModelResult<i64> {
    let count = sqlx::query_scalar!(
        r#"
SELECT COUNT(*) AS "count!"
FROM exercise_answer_snapshots
WHERE user_id = $1
  AND exercise_id = $2
  AND purpose = 'paste'
  AND deleted_at IS NULL
  AND EXISTS (
    SELECT 1
    FROM exercise_slide_submission_shares AS s
    WHERE s.exercise_answer_snapshot_id = exercise_answer_snapshots.id
      AND s.deleted_at IS NULL
  )
"#,
        user_id,
        exercise_id
    )
    .fetch_one(conn)
    .await?;
    Ok(count)
}

/// When the user stored each paste of the exercise since `since`, oldest first. Deleted pastes are
/// included, so that deleting one does not hand its rate-limit slot back.
pub async fn paste_times_since(
    conn: &mut PgConnection,
    user_id: Uuid,
    exercise_id: Uuid,
    since: DateTime<Utc>,
) -> ModelResult<Vec<DateTime<Utc>>> {
    let res = sqlx::query_scalar!(
        "
SELECT created_at
FROM exercise_answer_snapshots
WHERE user_id = $1
  AND exercise_id = $2
  AND purpose = 'paste'
  AND created_at >= $3
ORDER BY created_at
",
        user_id,
        exercise_id,
        since
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

/// Serializes the user's pastes of the exercise until the transaction ends, so that a count read
/// under it stays true until the insert.
pub async fn lock_pastes_of_user_and_exercise(
    conn: &mut PgConnection,
    user_id: Uuid,
    exercise_id: Uuid,
) -> ModelResult<()> {
    sqlx::query!(
        "SELECT pg_advisory_xact_lock(hashtextextended('exercise_answer_snapshots:paste:' || $1::uuid::text || ':' || $2::uuid::text, 0))",
        user_id,
        exercise_id
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// Soft-deletes snapshots with their task answers and files. The deleted snapshots' uploads become
/// reapable.
async fn delete_with_answers(conn: &mut PgConnection, snapshot_ids: &[Uuid]) -> ModelResult<()> {
    let task_row_ids = sqlx::query_scalar!(
        "
UPDATE exercise_answer_snapshot_tasks
SET deleted_at = now()
WHERE exercise_answer_snapshot_id = ANY($1)
  AND deleted_at IS NULL
RETURNING id
",
        snapshot_ids
    )
    .fetch_all(&mut *conn)
    .await?;
    sqlx::query!(
        "
UPDATE exercise_answer_snapshot_files
SET deleted_at = now()
WHERE exercise_answer_snapshot_task_id = ANY($1)
  AND deleted_at IS NULL
",
        &task_row_ids
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!(
        "
UPDATE exercise_answer_snapshots
SET deleted_at = now()
WHERE id = ANY($1)
  AND deleted_at IS NULL
",
        snapshot_ids
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// Deletes the user's backups of the exercise beyond the newest `keep`, and returns how many were
/// deleted. Pastes are never pruned.
pub async fn delete_backups_beyond(
    conn: &mut PgConnection,
    user_id: Uuid,
    exercise_id: Uuid,
    keep: i64,
) -> ModelResult<u64> {
    let mut tx = conn.begin().await?;
    let pruned = sqlx::query_scalar!(
        "
SELECT id
FROM exercise_answer_snapshots
WHERE user_id = $1
  AND exercise_id = $2
  AND purpose = 'backup'
  AND deleted_at IS NULL
ORDER BY created_at DESC,
  id DESC
OFFSET $3
",
        user_id,
        exercise_id,
        keep
    )
    .fetch_all(&mut *tx)
    .await?;
    delete_with_answers(&mut tx, &pruned).await?;
    tx.commit().await?;
    Ok(pruned.len() as u64)
}

/// For a teacher's reset: deletes the user's snapshots in the course, or of only `exercise_ids`,
/// and revokes their share links. The reset deletes the submissions, which ends their links; a
/// snapshot must not outlive them.
pub async fn delete_for_reset(
    conn: &mut PgConnection,
    user_id: Uuid,
    course_id: Uuid,
    exercise_ids: Option<&[Uuid]>,
) -> ModelResult<()> {
    let mut tx = conn.begin().await?;
    let snapshot_ids = sqlx::query_scalar!(
        r#"
SELECT id
FROM exercise_answer_snapshots
WHERE user_id = $1
  AND course_id = $2
  AND (
    $3::uuid [] IS NULL
    OR exercise_id = ANY($3)
  )
  AND deleted_at IS NULL
"#,
        user_id,
        course_id,
        exercise_ids as Option<&[Uuid]>,
    )
    .fetch_all(&mut *tx)
    .await?;
    sqlx::query!(
        "
UPDATE exercise_slide_submission_shares
SET deleted_at = now()
WHERE exercise_answer_snapshot_id = ANY($1)
  AND deleted_at IS NULL
",
        &snapshot_ids
    )
    .execute(&mut *tx)
    .await?;
    delete_with_answers(&mut tx, &snapshot_ids).await?;
    tx.commit().await?;
    Ok(())
}

/// The snapshot as the tasks a share-link viewer renders: each task's answer in the place a graded
/// submission's would be, with no grading and no model solution.
pub async fn get_shared_view_tasks(
    conn: &mut PgConnection,
    snapshot: &ExerciseAnswerSnapshot,
    fetch_service_info: impl Fn(Url) -> BoxFuture<'static, ModelResult<ExerciseServiceInfoApi>>,
    file_store: &dyn FileStore,
    app_conf: &ApplicationConfiguration,
) -> ModelResult<Vec<CourseMaterialExerciseTask>> {
    let task_rows = get_task_rows(conn, snapshot.id).await?;
    let mut files_by_task: HashMap<Uuid, Vec<AnswerFile>> = HashMap::new();
    for file in get_files(conn, snapshot.id).await? {
        files_by_task
            .entry(file.exercise_task_id)
            .or_default()
            .push(AnswerFile {
                id: file.file_upload_id,
                name: file.name,
                mime: file.mime,
                size_bytes: file.size_bytes,
                order_number: file.order_number,
                url: file_store.get_claimed_download_url(file.file_upload_id, app_conf)?,
                download_url: crate::exercise_task_submissions::answer_file_download_url(
                    &app_conf.base_url,
                    file.file_upload_id,
                ),
            });
    }
    let tasks: HashMap<Uuid, ExerciseTask> =
        crate::exercise_tasks::get_exercise_tasks_by_exercise_slide_id_including_deleted::<
            Vec<ExerciseTask>,
        >(conn, &snapshot.exercise_slide_id)
        .await?
        .into_iter()
        .map(|task| (task.id, task))
        .collect();
    // Only the answered tasks: another task's unreachable service must not break the view.
    let mut slugs: Vec<String> = task_rows
        .iter()
        .filter_map(|row| tasks.get(&row.exercise_task_id))
        .map(|t| t.exercise_type.clone())
        .collect();
    slugs.sort();
    slugs.dedup();
    let services = crate::exercise_service_info::get_selected_exercise_services_by_type(
        conn,
        &slugs,
        fetch_service_info,
    )
    .await?;

    task_rows
        .into_iter()
        .map(|row| {
            let task = tasks
                .get(&row.exercise_task_id)
                .ok_or_else(missing_model_error(
                    ModelErrorType::NotFound,
                    "Exercise task not found",
                ))?;
            let (exercise_service, service_info) =
                services
                    .get(&task.exercise_type)
                    .ok_or_else(missing_model_error(
                        ModelErrorType::InvalidRequest,
                        "Exercise service not found",
                    ))?;
            let exercise_iframe_url = crate::exercise_services::get_exercise_iframe_url(
                exercise_service,
                &service_info.user_interface_iframe_path,
            )?;
            Ok(CourseMaterialExerciseTask {
                id: task.id,
                exercise_service_slug: task.exercise_type.clone(),
                exercise_slide_id: task.exercise_slide_id,
                exercise_iframe_url: Some(exercise_iframe_url.to_string()),
                prepares_answers: service_info.prepares_answers,
                pseudonumous_user_id: None,
                assignment: task.assignment.clone(),
                public_spec: task.public_spec.clone(),
                model_solution_spec: None,
                previous_submission: Some(ExerciseTaskSubmission {
                    id: row.id,
                    created_at: snapshot.created_at,
                    updated_at: snapshot.updated_at,
                    deleted_at: None,
                    // The exercise service protocol has no notion of a snapshot; it only needs an id.
                    exercise_slide_submission_id: snapshot.id,
                    exercise_task_id: row.exercise_task_id,
                    exercise_slide_id: snapshot.exercise_slide_id,
                    answer_kind: row.answer_kind,
                    data_json: row.data_json,
                    data_files: files_by_task.remove(&row.exercise_task_id),
                    exercise_task_grading_id: None,
                    metadata: None,
                }),
                previous_submission_grading: None,
                order_number: task.order_number,
                deleted_at: task.deleted_at,
            })
        })
        .collect()
}

/// Moves a snapshot's creation time `age` into the past, which decides which backups
/// [`delete_backups_beyond`] keeps and which pastes count toward the rate limit.
///
/// Nothing in production backdates a snapshot; this exists for tests, and is not `#[cfg(test)]`
/// because `bin/sqlx-prepare` caches only the library's queries.
pub async fn backdate(
    conn: &mut PgConnection,
    snapshot_id: Uuid,
    age: chrono::Duration,
) -> ModelResult<()> {
    sqlx::query!(
        "
UPDATE exercise_answer_snapshots
SET created_at = now() - $2::interval
WHERE id = $1
  AND deleted_at IS NULL
",
        snapshot_id,
        age as chrono::Duration
    )
    .execute(conn)
    .await?;
    Ok(())
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::test_helper::*;

    async fn insert_upload(tx: &mut PgConnection, exercise_id: Uuid, user_id: Uuid) -> Uuid {
        let file_upload_id = crate::file_uploads::insert(
            tx,
            "snapshot.tar.zst",
            &format!("snapshot-{}", Uuid::new_v4()),
            "application/zstd",
            Some(user_id),
            Some(4),
        )
        .await
        .unwrap();
        crate::exercise_answer_uploads::insert_many(
            tx,
            exercise_id,
            user_id,
            &[file_upload_id],
            crate::exercise_answer_uploads::AnswerUploadOrigin::NativeClient,
        )
        .await
        .unwrap();
        file_upload_id
    }

    fn file_answer(exercise_task_id: Uuid, file_upload_ids: Vec<Uuid>) -> SnapshotTaskAnswer {
        SnapshotTaskAnswer {
            exercise_task_id,
            answer: SubmittedAnswer::File {
                file_upload_ids,
                metadata: None,
            },
        }
    }

    fn json_answer(exercise_task_id: Uuid, data: serde_json::Value) -> SnapshotTaskAnswer {
        SnapshotTaskAnswer {
            exercise_task_id,
            answer: SubmittedAnswer::Json { data },
        }
    }

    async fn insert_snapshot(
        tx: &mut PgConnection,
        ids: (Uuid, Uuid, Uuid, Uuid),
        purpose: SnapshotPurpose,
        task_answers: &[SnapshotTaskAnswer],
    ) -> ExerciseAnswerSnapshot {
        let (user_id, course_id, exercise_id, exercise_slide_id) = ids;
        insert(
            tx,
            NewExerciseAnswerSnapshot {
                user_id,
                course_id,
                exercise_id,
                exercise_slide_id,
                purpose,
            },
            task_answers,
        )
        .await
        .unwrap()
    }

    #[tokio::test]
    async fn backups_beyond_the_cap_are_deleted_oldest_first_and_pastes_are_kept() {
        insert_data!(:tx, user:user_id, :org, course:course_id, instance:_instance, course_module:_cm, chapter:_chapter, page:_page, exercise:exercise_id, slide:slide_id, task:task_id);
        let ids = (user_id, course_id, exercise_id, slide_id);
        let empty = || vec![json_answer(task_id, serde_json::json!({}))];
        let paste = insert_snapshot(tx.as_mut(), ids, SnapshotPurpose::Paste, &empty()).await;
        let oldest_upload = insert_upload(tx.as_mut(), exercise_id, user_id).await;
        let oldest = insert_snapshot(
            tx.as_mut(),
            ids,
            SnapshotPurpose::Backup,
            &[file_answer(task_id, vec![oldest_upload])],
        )
        .await;
        // Snapshots inserted in one transaction share its now(), so make this one older.
        backdate(tx.as_mut(), oldest.id, chrono::Duration::hours(1))
            .await
            .unwrap();
        let mut newer = vec![];
        for _ in 0..2 {
            newer.push(
                insert_snapshot(tx.as_mut(), ids, SnapshotPurpose::Backup, &empty())
                    .await
                    .id,
            );
        }

        assert_eq!(
            delete_backups_beyond(tx.as_mut(), user_id, exercise_id, 2)
                .await
                .unwrap(),
            1
        );

        let remaining: Vec<Uuid> = get_by_user_and_exercise(tx.as_mut(), user_id, exercise_id)
            .await
            .unwrap()
            .into_iter()
            .map(|snapshot| snapshot.id)
            .collect();
        assert!(!remaining.contains(&oldest.id));
        assert!(remaining.contains(&paste.id));
        assert!(newer.iter().all(|id| remaining.contains(id)));
        assert!(
            get_files(tx.as_mut(), oldest.id).await.unwrap().is_empty(),
            "a deleted backup's files must no longer hold their uploads"
        );
        tx.rollback().await;
    }

    #[tokio::test]
    async fn a_snapshot_keeps_every_tasks_answer_whatever_its_kind() {
        insert_data!(:tx, user:user_id, :org, course:course_id, instance:_instance, course_module:_cm, chapter:_chapter, page:_page, exercise:exercise_id, slide:slide_id, task:file_task);
        let json_task = crate::exercise_tasks::insert(
            tx.as_mut(),
            PKeyPolicy::Generate,
            crate::exercise_tasks::NewExerciseTask {
                exercise_slide_id: slide_id,
                exercise_type: "quizzes".to_string(),
                assignment: vec![],
                public_spec: None,
                private_spec: None,
                model_solution_spec: None,
                order_number: 1,
            },
        )
        .await
        .unwrap();
        let upload = insert_upload(tx.as_mut(), exercise_id, user_id).await;
        let snapshot = insert_snapshot(
            tx.as_mut(),
            (user_id, course_id, exercise_id, slide_id),
            SnapshotPurpose::Paste,
            &[
                json_answer(json_task, serde_json::json!({ "choice": 2 })),
                file_answer(file_task, vec![upload]),
            ],
        )
        .await;

        let rows = get_task_rows(tx.as_mut(), snapshot.id).await.unwrap();
        assert_eq!(
            rows.iter()
                .map(|row| (row.exercise_task_id, row.answer_kind, row.data_json.clone()))
                .collect::<Vec<_>>(),
            vec![
                (file_task, AnswerKind::File, None),
                (
                    json_task,
                    AnswerKind::Json,
                    Some(serde_json::json!({ "choice": 2 }))
                ),
            ]
        );
        let files = get_files(tx.as_mut(), snapshot.id).await.unwrap();
        assert_eq!(files.len(), 1);
        assert_eq!(
            (files[0].exercise_task_id, files[0].file_upload_id),
            (file_task, upload)
        );
        tx.rollback().await;
    }

    #[tokio::test]
    async fn a_reset_deletes_the_snapshots_and_ends_their_links() {
        insert_data!(:tx, user:user_id, :org, course:course_id, instance:_instance, course_module:_cm, chapter:_chapter, page:_page, exercise:exercise_id, slide:slide_id, task:task_id);
        let upload = insert_upload(tx.as_mut(), exercise_id, user_id).await;
        let snapshot = insert_snapshot(
            tx.as_mut(),
            (user_id, course_id, exercise_id, slide_id),
            SnapshotPurpose::Paste,
            &[file_answer(task_id, vec![upload])],
        )
        .await;
        let share = crate::exercise_slide_submission_shares::insert_for_snapshot(
            tx.as_mut(),
            snapshot.id,
            user_id,
            false,
        )
        .await
        .unwrap();

        delete_for_reset(tx.as_mut(), user_id, course_id, Some(&[exercise_id]))
            .await
            .unwrap();

        assert!(
            try_get_by_id(tx.as_mut(), snapshot.id)
                .await
                .unwrap()
                .is_none()
        );
        assert!(
            get_files(tx.as_mut(), snapshot.id)
                .await
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            count_pastes(tx.as_mut(), user_id, exercise_id)
                .await
                .unwrap(),
            0
        );
        assert!(
            crate::exercise_slide_submission_shares::get_by_id(tx.as_mut(), share.id)
                .await
                .is_err()
        );
        tx.rollback().await;
    }
}
