//! Connection pool sizing and timeouts, overridable per deployment.

use anyhow::Context;
use sqlx::{
    PgPool,
    postgres::{PgConnectOptions, PgPoolOptions},
};
use std::{env, str::FromStr, time::Duration};

/// sqlx adds the acquire timeout to `Instant::now()`, so waiting without limit still needs a
/// finite duration.
const UNLIMITED_ACQUIRE_TIMEOUT: Duration = Duration::from_secs(365 * 24 * 60 * 60);

/// Sizing and timeouts of a process's database connection pool.
///
/// [`Self::connect`] lets the environment override each field through `DATABASE_MAX_CONNECTIONS`,
/// `DATABASE_MIN_CONNECTIONS`, `DATABASE_ACQUIRE_TIMEOUT_SECS` and
/// `DATABASE_STATEMENT_TIMEOUT_SECS`, where a timeout of 0 disables it. To let one transaction
/// outlive the statement timeout, see [`headless_lms_models::statement_timeout::set_for_transaction`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DatabasePoolConfig {
    pub max_connections: u32,
    /// Connections kept open while idle.
    pub min_connections: u32,
    /// How long to wait for a free connection before failing. `None` waits without limit.
    pub acquire_timeout: Option<Duration>,
    /// Postgres `statement_timeout` of every connection. `None` lets statements run without limit.
    pub statement_timeout: Option<Duration>,
}

impl DatabasePoolConfig {
    /// Defaults for the web server, where a stuck query should fail its request rather than hold a
    /// connection and the database's CPU.
    pub const WEB_SERVER: Self = Self {
        max_connections: 15,
        min_connections: 2,
        acquire_timeout: Some(Duration::from_secs(15)),
        statement_timeout: Some(Duration::from_secs(30)),
    };

    /// Defaults for workers and batch programs, whose queries may legitimately run long.
    pub const WORKER: Self = Self {
        max_connections: 10,
        min_connections: 0,
        acquire_timeout: Some(Duration::from_secs(30)),
        statement_timeout: None,
    };

    /// These defaults with a different connection limit, for a process that needs more or fewer.
    pub const fn with_max_connections(self, max_connections: u32) -> Self {
        Self {
            max_connections,
            ..self
        }
    }

    fn with_env_overrides(self) -> anyhow::Result<Self> {
        Ok(Self {
            max_connections: env_u32("DATABASE_MAX_CONNECTIONS")?.unwrap_or(self.max_connections),
            min_connections: env_u32("DATABASE_MIN_CONNECTIONS")?.unwrap_or(self.min_connections),
            acquire_timeout: env_timeout("DATABASE_ACQUIRE_TIMEOUT_SECS")?
                .unwrap_or(self.acquire_timeout),
            statement_timeout: env_timeout("DATABASE_STATEMENT_TIMEOUT_SECS")?
                .unwrap_or(self.statement_timeout),
        })
    }

    /// Opens a pool to `database_url` with these defaults and the environment's overrides. Errors
    /// on an override that is not a non-negative integer.
    pub async fn connect(self, database_url: &str) -> anyhow::Result<PgPool> {
        let config = self.with_env_overrides()?;
        let mut connect_options = PgConnectOptions::from_str(database_url)?;
        if let Some(statement_timeout) = config.statement_timeout {
            connect_options = connect_options.options([(
                "statement_timeout",
                statement_timeout.as_millis().to_string(),
            )]);
        }
        let pool = PgPoolOptions::new()
            .max_connections(config.max_connections)
            .min_connections(config.min_connections)
            .acquire_timeout(config.acquire_timeout.unwrap_or(UNLIMITED_ACQUIRE_TIMEOUT))
            .connect_with(connect_options)
            .await?;
        Ok(pool)
    }
}

fn env_u32(key: &str) -> anyhow::Result<Option<u32>> {
    match env::var(key) {
        Ok(value) if !value.trim().is_empty() => value
            .trim()
            .parse()
            .map(Some)
            .with_context(|| format!("{key} must be a non-negative integer")),
        _ => Ok(None),
    }
}

/// `Some(None)` when the variable is 0, which disables the timeout.
fn env_timeout(key: &str) -> anyhow::Result<Option<Option<Duration>>> {
    Ok(env_u32(key)?.map(|secs| (secs > 0).then(|| Duration::from_secs(secs.into()))))
}
