//! Per-transaction overrides of the connection's Postgres `statement_timeout`.

use std::time::Duration;

use sqlx::{Connection, Transaction};

use crate::prelude::*;

/// Begins a transaction whose statements run under `timeout` instead of the pool's statement
/// timeout, for a known-slow report or export. `None` lets them run without limit.
pub async fn begin_with_statement_timeout(
    conn: &mut PgConnection,
    timeout: Option<Duration>,
) -> ModelResult<Transaction<'_, Postgres>> {
    let mut tx = conn.begin().await?;
    let timeout_ms = timeout.map_or(0, |timeout| timeout.as_millis()).to_string();
    sqlx::query!(
        "SELECT set_config('statement_timeout', $1, true)",
        timeout_ms
    )
    .fetch_one(&mut *tx)
    .await?;
    Ok(tx)
}
