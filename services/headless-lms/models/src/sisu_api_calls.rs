//! One row per call to Sisu's public Kori API, for the System tab and the daily cap.

use async_trait::async_trait;
use headless_lms_utils::services::sisu::kori::{KoriCall, SisuCallLog};
use utoipa::ToSchema;

pub use headless_lms_utils::services::sisu::kori::{KoriEndpoint, SisuCaller};

use crate::prelude::*;
use chrono::NaiveDate;

/// How long call rows are kept.
pub const RETENTION_DAYS: i64 = 90;

/// Background calls allowed per Helsinki day; past it the `sisu-catalog` phase stops fetching
/// until the next day.
pub const DAILY_BACKGROUND_CAP: i64 = 2_000;

#[derive(Debug, Clone)]
pub struct NewSisuApiCall {
    pub endpoint: KoriEndpoint,
    pub caller: SisuCaller,
    pub http_status: Option<i32>,
    pub duration_ms: i32,
    pub succeeded: bool,
    pub error_message: Option<String>,
    pub started_at: DateTime<Utc>,
}

impl From<KoriCall> for NewSisuApiCall {
    fn from(call: KoriCall) -> Self {
        Self {
            endpoint: call.endpoint,
            caller: call.caller,
            http_status: call.http_status.map(i32::from),
            duration_ms: call.duration.as_millis().try_into().unwrap_or(i32::MAX),
            succeeded: call.succeeded,
            error_message: call.error_message,
            started_at: call.started_at,
        }
    }
}

pub async fn insert(conn: &mut PgConnection, new: &NewSisuApiCall) -> ModelResult<()> {
    sqlx::query!(
        r#"
INSERT INTO sisu_api_calls (
    endpoint,
    caller,
    http_status,
    duration_ms,
    succeeded,
    error_message,
    started_at
  )
VALUES ($1, $2, $3, $4, $5, $6, $7)
        "#,
        new.endpoint as KoriEndpoint,
        new.caller as SisuCaller,
        new.http_status,
        new.duration_ms,
        new.succeeded,
        new.error_message,
        new.started_at,
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// Writes each Kori call through its own pool connection, so the row survives whatever the
/// caller's transaction does.
pub struct PgSisuCallLog {
    pool: PgPool,
}

impl PgSisuCallLog {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl SisuCallLog for PgSisuCallLog {
    async fn record(&self, call: KoriCall) {
        let new = NewSisuApiCall::from(call);
        let result = match self.pool.acquire().await {
            Ok(mut conn) => insert(&mut conn, &new).await,
            Err(error) => Err(error.into()),
        };
        if let Err(error) = result {
            error!("Could not insert a sisu_api_calls row: {error}");
        }
    }
}

/// Background calls started since the beginning of today in Helsinki.
pub async fn count_background_calls_today(conn: &mut PgConnection) -> ModelResult<i64> {
    let count = sqlx::query_scalar!(
        r#"
SELECT COUNT(*) AS "count!"
FROM sisu_api_calls
WHERE caller = 'background'
  AND started_at >= date_trunc('day', now() AT TIME ZONE 'Europe/Helsinki') AT TIME ZONE 'Europe/Helsinki'
  AND deleted_at IS NULL
        "#,
    )
    .fetch_one(conn)
    .await?;
    Ok(count)
}

/// One caller's calls on one Helsinki day.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct SisuDailyCalls {
    pub day: NaiveDate,
    pub caller: SisuCaller,
    pub call_count: i64,
    pub failed_count: i64,
}

/// Calls per Helsinki day and caller, for the last `days` days, oldest first.
pub async fn get_daily_calls(
    conn: &mut PgConnection,
    days: i32,
) -> ModelResult<Vec<SisuDailyCalls>> {
    let res = sqlx::query_as!(
        SisuDailyCalls,
        r#"
SELECT (started_at AT TIME ZONE 'Europe/Helsinki')::date AS "day!",
  caller AS "caller!: SisuCaller",
  COUNT(*) AS "call_count!",
  COUNT(*) FILTER (WHERE NOT succeeded) AS "failed_count!"
FROM sisu_api_calls
WHERE started_at >= now() - make_interval(days => $1)
  AND deleted_at IS NULL
GROUP BY 1, 2
ORDER BY 1, 2
        "#,
        days,
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

pub async fn delete_older_than(
    conn: &mut PgConnection,
    cutoff: DateTime<Utc>,
    limit: i64,
) -> ModelResult<u64> {
    let res = sqlx::query!(
        r#"
DELETE FROM sisu_api_calls
WHERE id IN (
    SELECT id
    FROM sisu_api_calls
    WHERE started_at < $1
    ORDER BY started_at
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

/// Today in Helsinki, the day the cap counts by.
pub async fn helsinki_today(conn: &mut PgConnection) -> ModelResult<NaiveDate> {
    let today = sqlx::query_scalar!(
        r#"
SELECT (now() AT TIME ZONE 'Europe/Helsinki')::date AS "today!"
        "#,
    )
    .fetch_one(conn)
    .await?;
    Ok(today)
}
