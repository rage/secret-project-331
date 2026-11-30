use std::path::Path;

use anyhow::Context;
use chrono::Duration;
use headless_lms_utils::file_store::{FileStore, GenericPayload};
use sqlx::{Acquire, Postgres};

use crate::prelude::*;

/// Records a stored object under a fresh id. `size_bytes` is the byte count measured while
/// receiving it; `None` where the upload path does not count bytes.
pub async fn insert(
    conn: &mut PgConnection,
    name: &str,
    path: &str,
    mime: &str,
    uploader: Option<Uuid>,
    size_bytes: Option<i64>,
) -> ModelResult<Uuid> {
    let id = Uuid::new_v4();
    insert_with_id(conn, id, name, path, mime, uploader, size_bytes).await?;
    Ok(id)
}

/// An upload for [`store_and_insert`] to store and record.
#[derive(Debug, Clone, Copy)]
pub struct NewUpload<'a> {
    /// Where in the file store the contents go.
    pub path: &'a Path,
    /// The file name the uploader gave.
    pub name: &'a str,
    pub mime: &'a str,
    pub uploader: Option<Uuid>,
    /// See [`insert`].
    pub size_bytes: Option<i64>,
}

/// Stores an upload at its path, then records it like [`insert`] on a connection taken from `db`
/// only then, so none is held during the upload. Deletes the stored file again if the row can't be
/// written.
pub async fn store_and_insert<'c>(
    db: impl Acquire<'c, Database = Postgres>,
    file_store: &dyn FileStore,
    upload: NewUpload<'_>,
    contents: GenericPayload,
) -> ModelResult<Uuid> {
    let NewUpload {
        path,
        name,
        mime,
        uploader,
        size_bytes,
    } = upload;
    let path_string = path.to_str().context("the upload path isn't valid UTF-8")?;
    file_store.upload_stream(path, contents, mime).await?;
    let inserted = async {
        let mut conn = db.acquire().await?;
        insert(&mut conn, name, path_string, mime, uploader, size_bytes).await
    }
    .await;
    if inserted.is_err() && file_store.delete(path).await.is_err() {
        warn!("Couldn't delete an uploaded file whose row wasn't written: {path_string}");
    }
    inserted
}

/// What [`store_and_insert_once`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoreOnceOutcome {
    Stored(Uuid),
    /// A row has had the path, even one deleted since.
    PathUsed,
    /// Another call is storing at the path now.
    PathBusy,
}

/// Like [`store_and_insert`], but only if no row has ever had the upload's path. Holds `conn` for
/// the whole upload.
pub async fn store_and_insert_once(
    conn: &mut PgConnection,
    file_store: &dyn FileStore,
    upload: NewUpload<'_>,
    contents: GenericPayload,
) -> ModelResult<StoreOnceOutcome> {
    let path_string = upload
        .path
        .to_str()
        .context("the upload path isn't valid UTF-8")?;
    let mut tx = Acquire::begin(conn).await?;
    let is_locked = sqlx::query_scalar!(
        r#"SELECT pg_try_advisory_xact_lock(hashtextextended('file_uploads.path:' || $1, 0)) AS "locked!""#,
        path_string
    )
    .fetch_one(&mut *tx)
    .await?;
    if !is_locked {
        return Ok(StoreOnceOutcome::PathBusy);
    }
    let is_used = sqlx::query_scalar!(
        r#"SELECT EXISTS(SELECT 1 FROM file_uploads WHERE path = $1) AS "used!""#,
        path_string
    )
    .fetch_one(&mut *tx)
    .await?;
    if is_used {
        return Ok(StoreOnceOutcome::PathUsed);
    }
    // Unlike store_and_insert, a failed insert or commit leaves the file: the commit may have gone
    // through, and once the session's lock is gone a retry may have stored its own file there.
    file_store
        .upload_stream(upload.path, contents, upload.mime)
        .await?;
    let id = insert(
        &mut tx,
        upload.name,
        path_string,
        upload.mime,
        upload.uploader,
        upload.size_bytes,
    )
    .await?;
    tx.commit().await?;
    Ok(StoreOnceOutcome::Stored(id))
}

/// Records a stored object under an id the caller has already chosen.
///
/// For paths that contain the id: the object reaches the store before this row exists, so a path
/// built from the row's own id has to be settled first. Everything else wants [`insert`].
pub async fn insert_with_id(
    conn: &mut PgConnection,
    id: Uuid,
    name: &str,
    path: &str,
    mime: &str,
    uploader: Option<Uuid>,
    size_bytes: Option<i64>,
) -> ModelResult<()> {
    sqlx::query!(
        r#"
INSERT INTO file_uploads(id, path, name, mime, uploaded_by_user, size_bytes)
VALUES ($1, $2, $3, $4, $5, $6)
"#,
        id,
        path,
        name,
        mime,
        uploader,
        size_bytes
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// A stored file's name and object-store path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileUploadRef {
    pub id: Uuid,
    pub name: String,
    pub path: String,
}

/// The named files, in unspecified order and omitting deleted ones. Callers that need a
/// particular order must impose it themselves.
pub async fn get_many(conn: &mut PgConnection, ids: &[Uuid]) -> ModelResult<Vec<FileUploadRef>> {
    let res = sqlx::query_as!(
        FileUploadRef,
        "
SELECT id,
  name,
  path
FROM file_uploads
WHERE id = ANY($1)
  AND deleted_at IS NULL
",
        ids
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

pub struct StoredFileDetails {
    pub name: String,
    pub mime: String,
}

/// The original file name and MIME type of the upload stored at `path`.
pub async fn get_details_by_path(
    conn: &mut PgConnection,
    path: &str,
) -> ModelResult<StoredFileDetails> {
    let res = sqlx::query_as!(
        StoredFileDetails,
        r#"
SELECT name,
  mime
FROM file_uploads
WHERE path = $1
  AND deleted_at IS NULL
"#,
        path,
    )
    .fetch_one(conn)
    .await?;
    Ok(res)
}

pub async fn delete_and_fetch_path(conn: &mut PgConnection, id: Uuid) -> ModelResult<String> {
    let res = sqlx::query!(
        "
UPDATE file_uploads
SET deleted_at = now()
WHERE id = $1
AND deleted_at IS NULL
RETURNING *
",
        id
    )
    .fetch_one(conn)
    .await?;
    Ok(res.path)
}

/// Moves an upload's creation time `age` into the past, to bring it within a retention window.
///
/// Shifts the row rather than the clock because the retention filters compare against Postgres
/// `now()`, which no Rust-side clock reaches.
pub async fn backdate(conn: &mut PgConnection, id: Uuid, age: Duration) -> ModelResult<()> {
    sqlx::query!(
        "UPDATE file_uploads SET created_at = now() - $2::interval WHERE id = $1",
        id,
        age as Duration
    )
    .execute(conn)
    .await?;
    Ok(())
}
