//! Per-transaction overrides of the connection's Postgres `statement_timeout`.

use std::time::Duration;

use sqlx::Transaction;

use crate::prelude::*;

/// Replaces the connection's statement timeout until `tx` ends, for a known-slow report or export
/// that would otherwise hit the pool's limit. `None` lets its statements run without limit.
pub async fn set_for_transaction(
    tx: &mut Transaction<'_, Postgres>,
    timeout: Option<Duration>,
) -> ModelResult<()> {
    let timeout_ms = timeout.map_or(0, |timeout| timeout.as_millis()).to_string();
    sqlx::query!(
        "SELECT set_config('statement_timeout', $1, true)",
        timeout_ms
    )
    .fetch_one(&mut **tx)
    .await?;
    Ok(())
}
