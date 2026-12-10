//! Postgres session-level advisory locks.

use crate::prelude::*;

/// Waits for and takes the advisory lock named `key` in the connection's database.
///
/// The lock is held until the connection closes; locks with the same key in other databases do
/// not conflict.
pub async fn lock_for_session(conn: &mut PgConnection, key: &str) -> ModelResult<()> {
    sqlx::query!(
        r#"SELECT 1 AS "locked!" FROM (SELECT pg_advisory_lock(hashtext($1))) AS acquired"#,
        key
    )
    .fetch_one(conn)
    .await?;
    Ok(())
}
