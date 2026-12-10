//! Connection pool sizing and timeouts, overridable per deployment.

use anyhow::Context;
use sqlx::{
    PgPool,
    postgres::{PgConnectOptions, PgPoolOptions},
};
use std::{env, str::FromStr, time::Duration};

/// Sizing and timeouts of a process's database connection pool.
///
/// [`Self::connect`] lets the environment override each field through `DATABASE_MAX_CONNECTIONS`,
/// `DATABASE_MIN_CONNECTIONS`, `DATABASE_ACQUIRE_TIMEOUT_SECS` and
/// `DATABASE_STATEMENT_TIMEOUT_SECS`, where a statement timeout of 0 disables it. Every deployment
/// loads the shared secrets, so set these in one deployment's env, not there. To let one transaction
/// outlive the statement timeout, see [`headless_lms_models::statement_timeout::begin_with_statement_timeout`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DatabasePoolConfig {
    pub max_connections: u32,
    /// Connections kept open while idle.
    pub min_connections: u32,
    /// How long to wait for a free connection before failing. Always finite: sqlx caps its
    /// reconnect backoff at a fraction of this, so a huge value leaves the pool asleep long after
    /// an outage ends.
    pub acquire_timeout: Duration,
    /// Postgres `statement_timeout` of every connection. `None` lets statements run without limit.
    pub statement_timeout: Option<Duration>,
}

impl DatabasePoolConfig {
    /// Defaults for the web server, where a stuck query should fail its request rather than hold a
    /// connection and the database's CPU.
    pub const WEB_SERVER: Self = Self {
        max_connections: 15,
        min_connections: 2,
        acquire_timeout: Duration::from_secs(15),
        statement_timeout: Some(Duration::from_secs(30)),
    };

    /// Defaults for workers and batch programs, whose queries may legitimately run long.
    pub const WORKER: Self = Self {
        max_connections: 10,
        min_connections: 0,
        acquire_timeout: Duration::from_secs(30),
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
            acquire_timeout: match env_u32("DATABASE_ACQUIRE_TIMEOUT_SECS")? {
                Some(0) => anyhow::bail!("DATABASE_ACQUIRE_TIMEOUT_SECS must be at least 1"),
                Some(secs) => Duration::from_secs(secs.into()),
                None => self.acquire_timeout,
            },
            statement_timeout: match env_u32("DATABASE_STATEMENT_TIMEOUT_SECS")? {
                Some(0) => None,
                Some(secs) => Some(Duration::from_secs(secs.into())),
                None => self.statement_timeout,
            },
        })
    }

    /// Opens a pool to `database_url` with these defaults and the environment's overrides. Errors
    /// on an override that is not a non-negative integer, or on an acquire timeout of 0.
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
            .acquire_timeout(config.acquire_timeout)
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
