//! LTI fixtures. All but the platforms, which every exam and course can use, are inside an
//! organization of their own.

pub mod entry;
pub mod grades;
pub mod platform;
pub mod services;

use std::sync::Arc;

use headless_lms_base::config::ApplicationConfiguration;
use headless_lms_models::{PKeyPolicy, organizations};
use sqlx::{Pool, Postgres};
use tracing::info;
use uuid::{Uuid, uuid};

use crate::{domain::models_requests::JwtKey, programs::seed::seed_users::SeedUsersResult};

pub const LTI_ORGANIZATION_ID: Uuid = uuid!("171a0000-0000-4a5e-9e6e-c0de00000000");

/// What all LTI fixtures are built from.
pub struct LtiSeedContext {
    pub db_pool: Pool<Postgres>,
    pub app_config: ApplicationConfiguration,
    pub organization_id: Uuid,
    pub users: SeedUsersResult,
    pub base_url: String,
    pub jwt_key: Arc<JwtKey>,
}

/// Runs the LTI seeds in order.
pub async fn seed_lti(
    db_pool: Pool<Postgres>,
    app_config: ApplicationConfiguration,
    users: SeedUsersResult,
    base_url: String,
    jwt_key: Arc<JwtKey>,
) -> anyhow::Result<()> {
    info!("inserting organization lti");
    let mut conn = db_pool.acquire().await?;
    let organization_id = organizations::insert(
        &mut conn,
        PKeyPolicy::Fixed(LTI_ORGANIZATION_ID),
        "LTI fixtures",
        "lti",
        Some("Exams and courses the LTI system tests own. Not meant for humans to study."),
        false,
    )
    .await?;
    drop(conn);

    let context = LtiSeedContext {
        db_pool,
        app_config,
        organization_id,
        users,
        base_url,
        jwt_key,
    };
    // The mock platform's registrations come first; entry's publications refer to them.
    grades::seed(&context).await?;
    entry::seed(&context).await?;
    platform::seed(&context).await?;
    services::seed(&context).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use actix_web::{App, HttpServer, web};
    use headless_lms_models::exercise_services::{
        ExerciseServiceNewOrUpdate, insert_exercise_service,
    };
    use headless_lms_models::test_helper::{init_app_conf, recreate_isolated_database};
    use serde_json::json;
    use sqlx::PgPool;

    use super::*;
    use crate::programs::seed::{seed_helpers::init_seed_spec_fetcher, seed_users::seed_users};

    /// Answers every request for a spec with an empty one. Returns the URL of its service info.
    fn start_exercise_service_stub() -> String {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/service-info", listener.local_addr().unwrap());
        let server = HttpServer::new(|| {
            App::new()
                .route(
                    "/service-info",
                    web::get().to(|| async {
                        web::Json(json!({
                            "service_name": "Stub",
                            "user_interface_iframe_path": "/iframe",
                            "grade_endpoint_path": "/grade",
                            "public_spec_endpoint_path": "/spec",
                            "model_solution_spec_endpoint_path": "/spec",
                        }))
                    }),
                )
                .route("/spec", web::post().to(|| async { web::Json(json!({})) }))
        })
        .workers(1)
        .disable_signals()
        .listen(listener)
        .unwrap()
        .run();
        actix_web::rt::spawn(server);
        url
    }

    /// So that a mistake in the seed shows before the system tests.
    #[actix_web::test]
    async fn all_lti_fixtures_can_be_seeded_together() {
        let url = recreate_isolated_database("lti_seed").await;
        let db_pool = PgPool::connect(&url).await.unwrap();
        let service_info_url = start_exercise_service_stub();
        // The types of the seeded exercises.
        for slug in ["quizzes", "example-exercise"] {
            insert_exercise_service(
                &mut db_pool.acquire().await.unwrap(),
                &ExerciseServiceNewOrUpdate {
                    name: slug.to_string(),
                    slug: slug.to_string(),
                    public_url: service_info_url.clone(),
                    internal_url: Some(service_info_url.clone()),
                    max_reprocessing_submissions_at_once: 5,
                    is_global_admin_only: false,
                    is_experimental: false,
                },
            )
            .await
            .unwrap();
        }
        let users = seed_users(db_pool.clone()).await.unwrap();
        let base_url = "http://project-331.local".to_string();
        let jwt_key = Arc::new(JwtKey::test_key());
        // Fails only if another test has done it.
        let _ = init_seed_spec_fetcher(base_url.clone(), jwt_key.clone());
        seed_lti(db_pool, init_app_conf().unwrap(), users, base_url, jwt_key)
            .await
            .unwrap();
    }
}
