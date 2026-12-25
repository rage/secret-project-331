//! What the server knows about its sessions, for tests that need one of them to wait for another.

use crate::prelude::*;

/// The id of the connection's session.
pub async fn get_own_pid(conn: &mut PgConnection) -> ModelResult<i32> {
    let res = sqlx::query_scalar!(r#"SELECT pg_backend_pid() AS "pid!""#)
        .fetch_one(conn)
        .await?;
    Ok(res)
}

/// Whether the session `waiter` waits for a lock that the session `holder` has.
pub async fn is_blocked_by(conn: &mut PgConnection, waiter: i32, holder: i32) -> ModelResult<bool> {
    let res = sqlx::query_scalar!(
        r#"SELECT $1 = ANY (pg_blocking_pids($2)) AS "is_blocked!""#,
        holder,
        waiter
    )
    .fetch_one(conn)
    .await?;
    Ok(res)
}

/// How many sessions of the connection's database wait for a lock.
pub async fn count_waiting_for_a_lock(conn: &mut PgConnection) -> ModelResult<i64> {
    let res = sqlx::query_scalar!(
        r#"
SELECT COUNT(*) AS "count!"
FROM pg_stat_activity
WHERE datname = current_database()
  AND wait_event_type = 'Lock'
        "#
    )
    .fetch_one(conn)
    .await?;
    Ok(res)
}
