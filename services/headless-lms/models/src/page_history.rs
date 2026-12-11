use std::collections::HashMap;

use serde_json::Value;
use utoipa::ToSchema;

use crate::{
    entity_history::HistoryAuthor,
    pages::{CmsPageExercise, CmsPageExerciseSlide, CmsPageExerciseTask},
    peer_or_self_review_configs::CmsPeerOrSelfReviewConfig,
    peer_or_self_review_questions::CmsPeerOrSelfReviewQuestion,
    prelude::*,
};

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone, Copy, Type, ToSchema)]
#[sqlx(type_name = "history_change_reason", rename_all = "kebab-case")]
pub enum HistoryChangeReason {
    PageSaved,
    HistoryRestored,
    PageDeleted,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]

pub struct PageHistory {
    pub id: Uuid,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
    pub title: String,
    pub content: Value,
    pub history_change_reason: HistoryChangeReason,
    pub restored_from_id: Option<Uuid>,
    pub author_user_id: Uuid,
    pub page_id: Uuid,
    /// The agent client the change was made through; `None` for the web UI.
    pub agent_client_name: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone)]

pub struct PageHistoryContent {
    pub content: serde_json::Value,
    pub exercises: Vec<CmsPageExercise>,
    pub exercise_slides: Vec<CmsPageExerciseSlide>,
    pub exercise_tasks: Vec<CmsPageExerciseTask>,
    pub peer_or_self_review_configs: Vec<CmsPeerOrSelfReviewConfig>,
    pub peer_or_self_review_questions: Vec<CmsPeerOrSelfReviewQuestion>,
}

// Batch refactor pushed past the limit
#[allow(clippy::too_many_arguments)]
pub async fn insert(
    conn: &mut PgConnection,
    pkey_policy: PKeyPolicy<Uuid>,
    page_id: Uuid,
    title: &str,
    content: &PageHistoryContent,
    history_change_reason: HistoryChangeReason,
    author: HistoryAuthor,
    restored_from_id: Option<Uuid>,
) -> ModelResult<Uuid> {
    let res = sqlx::query!(
        "
INSERT INTO page_history (
    id,
    page_id,
    title,
    content,
    history_change_reason,
    author_user_id,
    restored_from_id,
    agent_call_id
  )
VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
RETURNING id
        ",
        pkey_policy.into_uuid(),
        page_id,
        title,
        serde_json::to_value(content)?,
        history_change_reason as HistoryChangeReason,
        author.user_id,
        restored_from_id,
        author.agent_call_id,
    )
    .fetch_one(&mut *conn)
    .await?;
    // A restore has to be able to bring back the private specs in this snapshot, so the files they
    // name must stay out of the abandoned-upload reaper's reach for as long as the snapshot exists.
    // Only the private ones: a restore re-derives the other two from them.
    let spec_files: Vec<Uuid> = content
        .exercise_tasks
        .iter()
        .flat_map(|task| task.private_spec_files.iter().copied())
        .collect();
    crate::page_history_spec_files::insert_many(conn, res.id, &spec_files).await?;
    Ok(res.id)
}

pub struct PageHistoryData {
    pub content: PageHistoryContent,
    pub title: String,
    pub exam_id: Option<Uuid>,
}

pub async fn get_history_data(conn: &mut PgConnection, id: Uuid) -> ModelResult<PageHistoryData> {
    let record = sqlx::query!(
        "
SELECT page_history.content,
  page_history.title,
  pages.exam_id
FROM page_history
  JOIN pages ON pages.id = page_history.page_id
WHERE page_history.id = $1
  AND pages.deleted_at IS NULL
  AND page_history.deleted_at IS NULL
        ",
        id,
    )
    .fetch_one(conn)
    .await?;
    Ok(PageHistoryData {
        content: serde_json::from_value(record.content)?,
        title: record.title,
        exam_id: record.exam_id,
    })
}

pub async fn get_by_id(conn: &mut PgConnection, id: Uuid) -> ModelResult<PageHistory> {
    let res = sqlx::query_as!(
        PageHistory,
        r#"
SELECT h.id AS "id!",
  h.created_at AS "created_at!",
  h.updated_at AS "updated_at!",
  h.deleted_at,
  h.title AS "title!",
  h.content AS "content!",
  h.history_change_reason AS "history_change_reason!",
  h.restored_from_id,
  h.author_user_id AS "author_user_id!",
  h.page_id AS "page_id!",
  c.client_name AS "agent_client_name?"
FROM page_history h
  LEFT JOIN agent_changeset_calls c ON c.id = h.agent_call_id
WHERE h.id = $1
  AND h.deleted_at IS NULL
        "#,
        id
    )
    .fetch_one(conn)
    .await?;
    Ok(res)
}

pub async fn history(
    conn: &mut PgConnection,
    page_id: Uuid,
    pagination: Pagination,
) -> ModelResult<Vec<PageHistory>> {
    let res = sqlx::query_as!(
        PageHistory,
        r#"
SELECT h.id AS "id!",
  h.created_at AS "created_at!",
  h.updated_at AS "updated_at!",
  h.deleted_at,
  h.title AS "title!",
  h.content AS "content!",
  h.history_change_reason AS "history_change_reason!",
  h.restored_from_id,
  h.author_user_id AS "author_user_id!",
  h.page_id AS "page_id!",
  c.client_name AS "agent_client_name?"
FROM page_history h
  LEFT JOIN agent_changeset_calls c ON c.id = h.agent_call_id
WHERE h.page_id = $1
  AND h.deleted_at IS NULL
ORDER BY h.created_at DESC,
  h.id
LIMIT $2 OFFSET $3
"#,
        page_id,
        pagination.limit(),
        pagination.offset()
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

pub async fn history_count(conn: &mut PgConnection, page_id: Uuid) -> ModelResult<i64> {
    let res = sqlx::query!(
        "
SELECT COUNT(*) AS count
FROM page_history
WHERE page_id = $1
AND deleted_at IS NULL
",
        page_id
    )
    .fetch_one(conn)
    .await?;
    Ok(res.count.unwrap_or_default())
}

/// Latest non-deleted `page_history` row id per page for pages in the given courses.
pub async fn get_latest_page_history_ids_by_course_ids(
    conn: &mut PgConnection,
    course_ids: &[Uuid],
) -> ModelResult<HashMap<Uuid, Uuid>> {
    let rows = sqlx::query!(
        r#"
SELECT ph.id,
  p.id AS page_id
FROM pages p
  CROSS JOIN LATERAL (
    SELECT latest.id
    FROM page_history latest
    WHERE latest.page_id = p.id
      AND latest.deleted_at IS NULL
    ORDER BY latest.created_at DESC,
      latest.id DESC
    LIMIT 1
  ) ph
WHERE p.course_id = ANY($1)
"#,
        course_ids
    )
    .fetch_all(conn)
    .await?;

    Ok(rows.into_iter().map(|row| (row.page_id, row.id)).collect())
}
