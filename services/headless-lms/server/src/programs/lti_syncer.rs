//! Sends scores to the platforms that launched the learners.

use std::sync::Arc;
use std::time::Duration;

use headless_lms_base::config::ApplicationConfiguration;
use headless_lms_lti::delivery::syncer::{self, ScoreSyncer};
use headless_lms_lti::keys::LtiSigner;
use headless_lms_utils::cache::Cache;
use headless_lms_utils::periodic_worker::{PeriodicWorkerConfig, run_periodic_worker};

use crate::config::{database_pool::DatabasePoolConfig, program_config::ProgramConfig};
use crate::setup_tracing;

const PASS_INTERVAL: Duration = Duration::from_secs(5);

/// Sends scores until the process is stopped. Waits without doing anything with LTI disabled.
pub async fn main() -> anyhow::Result<()> {
    ProgramConfig::ensure_default_rust_log_for_workers();
    setup_tracing()?;
    let app_conf = ApplicationConfiguration::try_from_env()?;
    let config = app_conf.lti_configuration;
    if !config.enabled {
        info!("LTI is not enabled, so there are no scores to send.");
        // Exiting would make Kubernetes restart the pod over and over.
        std::future::pending::<()>().await;
    }
    let signer = Arc::new(LtiSigner::from_config(&config)?);
    let cache = Cache::new(&ProgramConfig::required("REDIS_URL")?)?;
    let pool = DatabasePoolConfig::WORKER
        .connect(&ProgramConfig::database_url_with_default())
        .await?;
    let syncer = ScoreSyncer::new(pool, cache, signer, &config)
        .with_first_pause(syncer::first_pause(app_conf.test_mode));

    info!("Starting the LTI score syncer.");
    let worker = PeriodicWorkerConfig {
        tick_interval: PASS_INTERVAL,
        still_running: None,
        delay_missed_ticks: true,
    };
    run_periodic_worker(worker, async || {
        match syncer.run_once(None).await {
            Ok(summary) if summary.is_empty() => {}
            Ok(summary) => info!(?summary, "Sent LTI scores."),
            // The scores stay due for the next pass.
            Err(err) => error!("Sending LTI scores failed: {err}"),
        }
        Ok(())
    })
    .await
}
