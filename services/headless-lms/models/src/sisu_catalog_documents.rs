//! Kori documents as fetched: the long-lived cache behind the Sisu catalog checks, course
//! descriptions and chatbot contacts. Kori is public, so everything is stored unredacted.

use utoipa::ToSchema;

use crate::prelude::*;
use chrono::TimeDelta;

/// How long a stored document is kept after it was fetched. Anything still in use is refreshed long
/// before then.
pub const RETENTION_DAYS: i64 = 90;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, sqlx::Type, ToSchema)]
#[sqlx(type_name = "sisu_document_kind", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum SisuDocumentKind {
    /// One version of a course unit.
    CourseUnit,
    AssessmentItem,
    CourseUnitRealisation,
    OpenUniversityProduct,
    Person,
    Organisation,
}

/// How long a read-through caller trusts a stored copy before fetching it again.
pub const READ_THROUGH_MAX_AGE: TimeDelta = TimeDelta::days(7);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct StoredSisuDocument {
    pub kind: SisuDocumentKind,
    pub sisu_id: String,
    /// `None`: Sisu said it has no such document.
    pub document: Option<serde_json::Value>,
    pub fetched_at: DateTime<Utc>,
    /// See `sisu_catalog_documents.linked_ids`.
    pub linked_ids: Option<Vec<String>>,
    pub linked_ids_fetched_at: Option<DateTime<Utc>>,
}

impl StoredSisuDocument {
    pub fn is_younger_than(&self, age: TimeDelta, now: DateTime<Utc>) -> bool {
        now - self.fetched_at < age
    }
}

pub async fn get(
    conn: &mut PgConnection,
    kind: SisuDocumentKind,
    sisu_id: &str,
) -> ModelResult<Option<StoredSisuDocument>> {
    let res = sqlx::query_as!(
        StoredSisuDocument,
        r#"
SELECT kind AS "kind: SisuDocumentKind",
  sisu_id,
  document,
  fetched_at,
  linked_ids,
  linked_ids_fetched_at
FROM sisu_catalog_documents
WHERE kind = $1
  AND sisu_id = $2
  AND deleted_at IS NULL
        "#,
        kind as SisuDocumentKind,
        sisu_id,
    )
    .fetch_optional(conn)
    .await?;
    Ok(res)
}

pub async fn get_many(
    conn: &mut PgConnection,
    kind: SisuDocumentKind,
    sisu_ids: &[String],
) -> ModelResult<Vec<StoredSisuDocument>> {
    let res = sqlx::query_as!(
        StoredSisuDocument,
        r#"
SELECT kind AS "kind: SisuDocumentKind",
  sisu_id,
  document,
  fetched_at,
  linked_ids,
  linked_ids_fetched_at
FROM sisu_catalog_documents
WHERE kind = $1
  AND sisu_id = ANY($2)
  AND deleted_at IS NULL
ORDER BY sisu_id
        "#,
        kind as SisuDocumentKind,
        sisu_ids,
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

/// Stores documents as fetched, replacing older copies; `None` records that Sisu has no such id.
/// Keeps each row's `linked_ids`, which have their own fetch time.
pub async fn upsert_many(
    conn: &mut PgConnection,
    kind: SisuDocumentKind,
    documents: &[(&str, Option<&serde_json::Value>)],
    fetched_at: DateTime<Utc>,
) -> ModelResult<()> {
    if documents.is_empty() {
        return Ok(());
    }
    let ids: Vec<String> = documents.iter().map(|(id, _)| id.to_string()).collect();
    let bodies: Vec<serde_json::Value> = documents
        .iter()
        .map(|(_, document)| document.cloned().unwrap_or(serde_json::Value::Null))
        .collect();
    sqlx::query!(
        r#"
INSERT INTO sisu_catalog_documents (kind, sisu_id, document, fetched_at)
SELECT $1,
  input.sisu_id,
  NULLIF(input.document, 'null'::jsonb),
  $4
FROM UNNEST($2::text [], $3::jsonb []) AS input(sisu_id, document) ON CONFLICT (kind, sisu_id, deleted_at) DO
UPDATE
SET document = EXCLUDED.document,
  fetched_at = EXCLUDED.fetched_at
        "#,
        kind as SisuDocumentKind,
        &ids,
        &bodies,
        fetched_at,
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// Records the ids a list endpoint returned for a stored document, e.g. an assessment item's
/// realisations.
pub async fn set_linked_ids(
    conn: &mut PgConnection,
    kind: SisuDocumentKind,
    sisu_id: &str,
    linked_ids: &[String],
    fetched_at: DateTime<Utc>,
) -> ModelResult<()> {
    sqlx::query!(
        r#"
UPDATE sisu_catalog_documents
SET linked_ids = $3,
  linked_ids_fetched_at = $4
WHERE kind = $1
  AND sisu_id = $2
  AND deleted_at IS NULL
        "#,
        kind as SisuDocumentKind,
        sisu_id,
        linked_ids,
        fetched_at,
    )
    .execute(conn)
    .await?;
    Ok(())
}

pub async fn delete_older_than(
    conn: &mut PgConnection,
    cutoff: DateTime<Utc>,
    limit: i64,
) -> ModelResult<u64> {
    let res = sqlx::query!(
        r#"
DELETE FROM sisu_catalog_documents
WHERE id IN (
    SELECT id
    FROM sisu_catalog_documents
    WHERE fetched_at < $1
    ORDER BY fetched_at
    LIMIT $2
  )
        "#,
        cutoff,
        limit,
    )
    .execute(conn)
    .await?;
    Ok(res.rows_affected())
}
