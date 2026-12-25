#![allow(clippy::unwrap_used)]

pub mod builder;
pub mod certificate_fonts_data;
pub mod seed_application_task_llms;
pub mod seed_certificate_fonts;
pub mod seed_course_designer_plans;
pub mod seed_courses;
pub mod seed_exercise_services;
pub mod seed_file_storage;
pub mod seed_generic_emails;
pub mod seed_global_chatbots;
pub mod seed_helpers;
pub mod seed_lti;
pub mod seed_oauth_clients;
pub mod seed_organizations;
pub mod seed_playground_examples;
pub mod seed_roles;
mod seed_user_research_consents;
pub mod seed_users;
pub mod seed_verified_browsers;

use std::{env, process::Command, sync::Arc, time::Duration};

use crate::{
    config::program_config::ProgramConfig,
    domain::models_requests::JwtKey,
    programs::seed::{
        seed_application_task_llms::seed_application_task_llms,
        seed_oauth_clients::seed_oauth_clients,
    },
    setup_tracing,
};

use futures::try_join;

use headless_lms_base::config::{
    ApplicationConfiguration, is_local_development_base_url, key_secret_from_env,
};
use headless_lms_utils::futures::run_parallelly;
use sqlx::{Pool, Postgres, migrate::MigrateDatabase, postgres::PgPoolOptions};
use tracing::info;

pub async fn main() -> anyhow::Result<()> {
    let base_url = ProgramConfig::required("BASE_URL")?;
    ensure_local_development(&base_url)?;
    let db_pool = setup_seed_environment().await?;
    let app_config = ApplicationConfiguration::mock_conf()?;
    let jwt_password = key_secret_from_env("JWT_PASSWORD")?;
    let jwt_key = Arc::new(JwtKey::new(&jwt_password).expect("Failed to create JwtKey"));

    // Initialize the global spec fetcher before any seeding
    seed_helpers::init_seed_spec_fetcher(base_url.clone(), Arc::clone(&jwt_key))
        .expect("Failed to initialize seed spec fetcher");

    // Run parallelly to improve performance.
    let (_, seed_users_result, _, seed_llms_result) = try_join!(
        run_parallelly(seed_exercise_services::seed_exercise_services(
            db_pool.clone()
        )),
        run_parallelly(seed_users::seed_users(db_pool.clone())),
        run_parallelly(seed_playground_examples::seed_playground_examples(
            db_pool.clone()
        )),
        run_parallelly(seed_application_task_llms(db_pool.clone()))
    )?;

    // Not run parallely because waits another future that is not send.
    let seed_file_storage_result = seed_file_storage::seed_file_storage().await?;

    let (uh_cs_organization_result, uh_mathstat_organization_id, _no_users_organization_id) = try_join!(
        run_parallelly(seed_organizations::uh_cs::seed_organization_uh_cs(
            db_pool.clone(),
            app_config.clone(),
            seed_users_result,
            base_url.clone(),
            Arc::clone(&jwt_key),
            seed_file_storage_result.clone()
        )),
        run_parallelly(
            seed_organizations::uh_mathstat::seed_organization_uh_mathstat(
                db_pool.clone(),
                app_config.clone(),
                seed_users_result,
                seed_llms_result,
                base_url.clone(),
                Arc::clone(&jwt_key),
                seed_file_storage_result.clone()
            )
        ),
        run_parallelly(seed_organizations::no_users::seed_organization_no_users(
            db_pool.clone()
        ))
    )?;

    // Sequential rather than in the group above: it shares the default study registry registrar with
    // the graded course, and get-or-create is not atomic.
    seed_organizations::credit_registration::seed_organization_credit_registration(
        db_pool.clone(),
        &app_config,
        seed_users_result,
        base_url.clone(),
        Arc::clone(&jwt_key),
        seed_file_storage_result.clone(),
    )
    .await?;

    try_join!(
        run_parallelly(seed_roles::seed_roles(
            db_pool.clone(),
            seed_users_result,
            uh_cs_organization_result
        )),
        run_parallelly(seed_user_research_consents::seed_user_research_consents(
            db_pool.clone(),
            seed_users_result
        )),
        run_parallelly(seed_certificate_fonts::seed_certificate_fonts(
            db_pool.clone()
        )),
        run_parallelly(seed_generic_emails::seed_generic_emails(
            db_pool.clone(),
            seed_users_result
        )),
        run_parallelly(seed_oauth_clients(db_pool.clone())),
        run_parallelly(seed_course_designer_plans::seed_course_designer_plans(
            db_pool.clone(),
            app_config.clone(),
            seed_users_result,
            // Not uh-cs: its course list is screenshot-tested.
            uh_mathstat_organization_id
        )),
        run_parallelly(
            seed_courses::seed_language_versions::seed_language_version_sets(
                db_pool.clone(),
                app_config.clone()
            )
        )
    )?;
    seed_lti::seed_lti(
        db_pool.clone(),
        app_config,
        seed_users_result,
        base_url,
        jwt_key,
    )
    .await?;
    seed_global_chatbots::seed_global_chatbots(db_pool.clone()).await?;
    seed_verified_browsers::seed_verified_browsers(db_pool.clone()).await?;
    Ok(())
}

/// The seed creates accounts and trusts keys that are public in the repository, and can drop the
/// database.
fn ensure_local_development(base_url: &str) -> anyhow::Result<()> {
    if !is_local_development_base_url(base_url) {
        anyhow::bail!(
            "The seed is only for local development and tests, so it runs only when BASE_URL is a local development host, not {base_url}"
        );
    }
    Ok(())
}

async fn setup_seed_environment() -> anyhow::Result<Pool<Postgres>> {
    ProgramConfig::ensure_default_rust_log("info,sqlx=warn,headless_lms_models=info");
    setup_tracing()?;

    let clean = env::args().any(|a| a == "clean");

    let db_url = ProgramConfig::required("DATABASE_URL")?;
    let cpu_count = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(2);

    let max_conns: u32 = std::cmp::max(2, cpu_count as u32);

    let min_conns: u32 = std::cmp::max(1, (cpu_count / 2) as u32);

    let db_pool = PgPoolOptions::new()
        .max_connections(max_conns)
        .min_connections(min_conns)
        // Since this is the seed, it should be fine to wait for a long time for connections
        .acquire_timeout(Duration::from_secs(10 * 60))
        .connect(&db_url)
        .await?;

    if clean {
        info!("cleaning");
        // hardcoded for now
        let status = Command::new("dropdb")
            .args(["-U", "headless-lms"])
            .args(["-h", "localhost"])
            .args(["-p", "54328"])
            .arg("--force")
            .arg("-e")
            .arg("headless_lms_dev")
            .status()?;
        assert!(status.success());
        let db_url = ProgramConfig::required("DATABASE_URL")?;
        Postgres::create_database(&db_url).await?;
    }

    if clean {
        let mut conn = db_pool.acquire().await?;
        info!("running migrations");
        sqlx::migrate!("../migrations").run(&mut conn).await?;
    }
    Ok(db_pool)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_seed_runs_only_in_local_development() {
        // BASE_URL in kubernetes/dev and kubernetes/test.
        assert!(ensure_local_development("http://project-331.local").is_ok());
        for url in [
            "https://courses.mooc.fi",
            "https://project-331.local.example.com",
            "",
        ] {
            let error = ensure_local_development(url).unwrap_err().to_string();
            assert!(error.contains("BASE_URL"), "{error}");
        }
    }
}
