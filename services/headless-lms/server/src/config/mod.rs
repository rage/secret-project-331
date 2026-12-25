//! Functionality for configuring the server
pub mod database_pool;
pub mod open_university_config;
pub mod program_config;

use crate::{
    OAuthClient,
    config::{database_pool::DatabasePoolConfig, program_config::ProgramConfig},
    controllers::lti::{
        platform::{SERVICE_PREFIXES, TOKEN_PATH},
        tool::{launch::LAUNCH_PATH, login::LOGIN_PATH},
    },
    domain::{
        answer_proof::{AnswerProofSettings, AnswerProofs, ServicePolicyOverride},
        models_requests::JwtKey,
        rate_limit_middleware_builder::{RateLimit, RateLimitConfig},
        request_span_middleware::RequestSpan,
    },
    mock_suotar::store::MockSuotarStore,
};
use actix_http::{StatusCode, body::MessageBody};
use actix_web::{
    HttpResponse,
    error::InternalError,
    web::{self, Data, PayloadConfig, ServiceConfig},
};
use anyhow::Context;
use headless_lms_base::config::{ApplicationConfiguration, key_secret_from_env};
use headless_lms_credit_registration::is_waiting_item;
use headless_lms_lti::keys::{JwksClient, LtiSigner};
use headless_lms_lti::state::LtiStateStore;
use headless_lms_models::sisu_api_calls::PgSisuCallLog;
use headless_lms_models::suotar_api_calls::PgSuotarCallAudit;
use headless_lms_utils::{
    cache::Cache, file_store::FileStore, icu4x::Icu4xBlob, ip_to_country::IpToCountryMapper,
    safe_fetch::AllowedTargets, services::sisu::kori::KoriClient, services::suotar::SuotarClient,
    services::tmc::TmcClient,
};
use oauth2::{AuthUrl, ClientId, ClientSecret, TokenUrl, basic::BasicClient};
use secrecy::{ExposeSecret, SecretString};
use sqlx::PgPool;
use std::{
    collections::HashMap,
    env,
    sync::{Arc, OnceLock},
};
use url::Url;

static SERVER_RUNTIME_CONFIG: OnceLock<ServerRuntimeConfig> = OnceLock::new();

const DEFAULT_ALTCHA_COST: u32 = 1_000;
const TEST_MODE_ALTCHA_COST: u32 = 1;

#[derive(Clone)]
pub struct FileStoreRuntimeConfig {
    pub use_google_cloud_storage: bool,
    pub google_cloud_storage_bucket_name: Option<String>,
}

impl FileStoreRuntimeConfig {
    /// Loads the file store configuration from environment variables.
    pub fn try_from_env() -> anyhow::Result<Self> {
        let use_google_cloud_storage =
            ProgramConfig::bool_flag("FILE_STORE_USE_GOOGLE_CLOUD_STORAGE");
        let google_cloud_storage_bucket_name = if use_google_cloud_storage {
            Some(
                env::var("GOOGLE_CLOUD_STORAGE_BUCKET_NAME")
                    .context("GOOGLE_CLOUD_STORAGE_BUCKET_NAME must be defined when FILE_STORE_USE_GOOGLE_CLOUD_STORAGE is enabled")?,
            )
        } else {
            None
        };
        Ok(Self {
            use_google_cloud_storage,
            google_cloud_storage_bucket_name,
        })
    }
}

#[derive(Clone)]
pub struct ServerRuntimeConfig {
    /// Database connection URL — contains credentials, so kept secret.
    pub database_url: SecretString,
    pub oauth_application_id: String,
    pub oauth_secret: SecretString,
    pub icu4x_postcard_path: String,
    pub app_conf: ApplicationConfiguration,
    /// Redis connection URL — may contain credentials, so kept secret.
    pub redis_url: SecretString,
    /// The mock Suotar's own Redis database, off the cache's index 1 so a flush cannot reach it.
    pub mock_suotar_redis_db_index: i64,
    pub private_cookie_key: SecretString,
    /// Signs the proof-of-work challenges of [`crate::domain::proof_of_work`].
    pub altcha_hmac_secret: SecretString,
    /// Keys the inbox hashes of [`crate::domain::mail_budget`].
    pub form_context_secret: SecretString,
    /// PBKDF2 iterations per key the browser derives when solving a form's challenge. Answer
    /// challenges use their own fixed cost, see [`crate::domain::answer_proof::difficulty`].
    pub altcha_cost: u32,
    pub answer_proof_settings: AnswerProofSettings,
    pub test_mode: bool,
    pub allow_no_https_for_development: bool,
    pub host: String,
    pub port: String,
    pub file_store: FileStoreRuntimeConfig,
    pub tmc_server_secret_for_communicating_to_secret_project: SecretString,
    pub ratelimit_protection_safe_api_key: SecretString,
    pub pod_namespace: String,
    /// Git commit of the running image; `GIT_COMMIT` is set by the production image build, see
    /// `Dockerfile.production.slim.dockerfile`. "unknown" elsewhere.
    pub build_commit: String,
}

impl ServerRuntimeConfig {
    /// Loads runtime configuration from environment variables.
    pub fn try_from_env() -> anyhow::Result<Self> {
        let app_conf = ApplicationConfiguration::try_from_env()?;
        let test_mode = app_conf.test_mode;
        let allow_no_https_for_development =
            ProgramConfig::bool_flag("ALLOW_NO_HTTPS_FOR_DEVELOPMENT");
        if allow_no_https_for_development
            && !headless_lms_base::config::is_local_development_base_url(&app_conf.base_url)
        {
            anyhow::bail!(
                "ALLOW_NO_HTTPS_FOR_DEVELOPMENT drops the session cookie's Secure flag, so it is only allowed when BASE_URL is a local development host"
            );
        }
        let file_store = FileStoreRuntimeConfig::try_from_env()?;
        let ratelimit_protection_safe_api_key = match env::var("RATELIMIT_PROTECTION_SAFE_API_KEY")
        {
            Ok(value) => value,
            Err(_) if cfg!(debug_assertions) || test_mode => "mock-api-key".to_string(),
            Err(_) => {
                anyhow::bail!("RATELIMIT_PROTECTION_SAFE_API_KEY must be defined in production")
            }
        };

        Ok(Self {
            database_url: SecretString::new(
                env::var("DATABASE_URL")
                    .context("DATABASE_URL must be defined")?
                    .into(),
            ),
            oauth_application_id: env::var("OAUTH_APPLICATION_ID")
                .context("OAUTH_APPLICATION_ID must be defined")?,
            oauth_secret: SecretString::new(
                env::var("OAUTH_SECRET")
                    .context("OAUTH_SECRET must be defined")?
                    .into(),
            ),
            icu4x_postcard_path: env::var("ICU4X_POSTCARD_PATH")
                .context("ICU4X_POSTCARD_PATH must be defined")?,
            redis_url: SecretString::new(
                env::var("REDIS_URL")
                    .context("REDIS_URL must be defined")?
                    .into(),
            ),
            mock_suotar_redis_db_index: env::var("MOCK_SUOTAR_REDIS_DB_INDEX")
                .ok()
                .and_then(|value| value.trim().parse().ok())
                .unwrap_or(2),
            private_cookie_key: SecretString::new(
                env::var("PRIVATE_COOKIE_KEY")
                    .context("PRIVATE_COOKIE_KEY must be defined")?
                    .into(),
            ),
            altcha_hmac_secret: key_secret_from_env("ALTCHA_HMAC_SECRET")?,
            form_context_secret: form_context_secret_from_env()?,
            answer_proof_settings: answer_proof_settings_from_env()?,
            altcha_cost: match env::var("ALTCHA_COST") {
                Ok(value) => value
                    .trim()
                    .parse::<u32>()
                    .ok()
                    .filter(|cost| *cost > 0)
                    .context("ALTCHA_COST must be a positive integer")?,
                Err(_) if test_mode => TEST_MODE_ALTCHA_COST,
                Err(_) => DEFAULT_ALTCHA_COST,
            },
            allow_no_https_for_development,
            host: env::var("HOST").unwrap_or_else(|_| "0.0.0.0".to_string()),
            port: env::var("PORT").unwrap_or_else(|_| "3001".to_string()),
            file_store,
            tmc_server_secret_for_communicating_to_secret_project: SecretString::new(
                env::var("TMC_SERVER_SECRET_FOR_COMMUNICATING_TO_SECRET_PROJECT")
                    .context(
                        "TMC_SERVER_SECRET_FOR_COMMUNICATING_TO_SECRET_PROJECT must be defined",
                    )?
                    .into(),
            ),
            ratelimit_protection_safe_api_key: SecretString::new(
                ratelimit_protection_safe_api_key.into(),
            ),
            pod_namespace: env::var("POD_NAMESPACE").unwrap_or_else(|_| "default".to_string()),
            build_commit: env::var("GIT_COMMIT")
                .ok()
                .map(|commit| commit.trim().to_string())
                .filter(|commit| !commit.is_empty())
                .unwrap_or_else(|| "unknown".to_string()),
            app_conf,
            test_mode,
        })
    }
}

/// Reads the answer proof-of-work switches: `ANSWER_PROOF_RAMPING_DISABLED`, the kill switch, and
/// `ANSWER_PROOF_SERVICE_OVERRIDES`, a JSON object of [`ServicePolicyOverride`]s by service slug,
/// e.g. `{"tmc": {"answer_windows": {"15m": {"free": 15, "full": 25, "refuse_at": 50, "lock_seconds": 1800}}}}`.
fn answer_proof_settings_from_env() -> anyhow::Result<AnswerProofSettings> {
    let service_overrides = match env::var("ANSWER_PROOF_SERVICE_OVERRIDES") {
        Ok(value) if !value.trim().is_empty() => parse_service_overrides(&value)?,
        _ => HashMap::new(),
    };
    Ok(AnswerProofSettings {
        is_ramping_disabled: ProgramConfig::bool_flag("ANSWER_PROOF_RAMPING_DISABLED"),
        service_overrides,
    })
}

/// `ANSWER_PROOF_SERVICE_OVERRIDES`, refused whole if any override is invalid.
fn parse_service_overrides(value: &str) -> anyhow::Result<HashMap<String, ServicePolicyOverride>> {
    let overrides = serde_json::from_str::<HashMap<String, ServicePolicyOverride>>(value).context(
        "ANSWER_PROOF_SERVICE_OVERRIDES must be a JSON object of overrides by service slug",
    )?;
    for (slug, service_override) in &overrides {
        if let Err(problem) = service_override.validate() {
            anyhow::bail!("ANSWER_PROOF_SERVICE_OVERRIDES: {slug}: {problem}");
        }
    }
    Ok(overrides)
}

/// Reads `FORM_CONTEXT_SECRET`, for programs that run without [`ServerRuntimeConfig`]; elsewhere
/// use [`ServerRuntimeConfig::form_context_secret`].
pub fn form_context_secret_from_env() -> anyhow::Result<SecretString> {
    key_secret_from_env("FORM_CONTEXT_SECRET")
}

/// The raw `EMAIL_ADDRESS_DAILY_MAIL_BUDGET`, if set. Outside [`ServerRuntimeConfig`] like
/// [`form_context_secret_from_env`], for the same programs.
pub fn email_address_daily_mail_budget_from_env() -> Option<String> {
    env::var("EMAIL_ADDRESS_DAILY_MAIL_BUDGET").ok()
}

/// Sets global runtime configuration for request-path consumers.
pub fn set_server_runtime_config(config: ServerRuntimeConfig) -> anyhow::Result<()> {
    SERVER_RUNTIME_CONFIG.set(config).map_err(|_| {
        anyhow::anyhow!(
            "SERVER_RUNTIME_CONFIG was already initialized in set_server_runtime_config"
        )
    })
}

/// Returns global runtime configuration loaded during startup.
pub fn server_runtime_config() -> &'static ServerRuntimeConfig {
    SERVER_RUNTIME_CONFIG
        .get()
        .expect("SERVER_RUNTIME_CONFIG has not been initialized; call set_server_runtime_config before request handling")
}

pub struct ServerConfigBuilder {
    pub database_url: SecretString,
    pub oauth_application_id: String,
    pub oauth_secret: SecretString,
    pub auth_url: Url,
    pub token_url: Url,
    pub icu4x_postcard_path: String,
    pub file_store: Arc<dyn FileStore + Send + Sync>,
    pub app_conf: ApplicationConfiguration,
    pub redis_url: SecretString,
    pub mock_suotar_redis_db_index: i64,
    pub tmc_client: TmcClient,
    /// Signs answer challenges, as it signs the forms' ones.
    pub altcha_hmac_secret: SecretString,
    pub answer_proof_settings: AnswerProofSettings,
}

impl ServerConfigBuilder {
    pub async fn from_runtime_config(runtime_config: &ServerRuntimeConfig) -> anyhow::Result<Self> {
        Ok(Self {
            database_url: runtime_config.database_url.clone(),
            oauth_application_id: runtime_config.oauth_application_id.clone(),
            oauth_secret: runtime_config.oauth_secret.clone(),
            auth_url: "https://tmc.mooc.fi/oauth/authorize"
                .parse()
                .context("Failed to parse auth_url")?,
            token_url: "https://tmc.mooc.fi/oauth/token"
                .parse()
                .context("Failed to parse token url")?,
            icu4x_postcard_path: runtime_config.icu4x_postcard_path.clone(),
            file_store: crate::setup_file_store(
                &runtime_config.file_store,
                &runtime_config.app_conf.base_url,
            )
            .await,
            app_conf: runtime_config.app_conf.clone(),
            redis_url: runtime_config.redis_url.clone(),
            mock_suotar_redis_db_index: runtime_config.mock_suotar_redis_db_index,
            tmc_client: TmcClient::new(
                runtime_config.app_conf.tmc_admin_access_token.clone(),
                runtime_config.ratelimit_protection_safe_api_key.clone(),
            )?,
            altcha_hmac_secret: runtime_config.altcha_hmac_secret.clone(),
            answer_proof_settings: runtime_config.answer_proof_settings.clone(),
        })
    }

    pub async fn build(self) -> anyhow::Result<ServerConfig> {
        let json_config = web::JsonConfig::default().limit(2_097_152).error_handler(
            |err, _req| -> actix_web::Error {
                info!("Bad request: {}", &err);
                let body = format!("{{\"title\": \"Bad Request\", \"message\": \"{}\"}}", err);
                // create custom error response
                let response = HttpResponse::with_body(StatusCode::BAD_REQUEST, body.boxed());
                InternalError::from_response(err, response).into()
            },
        );
        let json_config = Data::new(json_config);

        let payload_config = PayloadConfig::default().limit(2_097_152);
        let payload_config = Data::new(payload_config);

        let db_pool = DatabasePoolConfig::WEB_SERVER
            .connect(self.database_url.expose_secret())
            .await?;
        crate::domain::internal_error_reporting::init_error_reporting(db_pool.clone());
        let db_pool = Data::new(db_pool);

        let oauth_client: OAuthClient = BasicClient::new(ClientId::new(self.oauth_application_id))
            .set_client_secret(ClientSecret::new(
                self.oauth_secret.expose_secret().to_string(),
            ))
            .set_auth_uri(AuthUrl::from_url(self.auth_url.clone()))
            .set_token_uri(TokenUrl::from_url(self.token_url.clone()));
        let oauth_client = Data::new(oauth_client);

        let icu4x_blob = Icu4xBlob::new(&self.icu4x_postcard_path)?;
        let icu4x_blob = Data::new(icu4x_blob);

        let app_conf = Data::new(self.app_conf);

        let ip_to_country_mapper = IpToCountryMapper::new(&app_conf)?;
        let ip_to_country_mapper = Data::new(ip_to_country_mapper);

        let cache = Cache::new(self.redis_url.expose_secret())?;
        let answer_proofs = Data::new(AnswerProofs::new(
            self.altcha_hmac_secret,
            cache.clone(),
            self.answer_proof_settings,
            app_conf.test_mode,
        ));
        let lti_state_store = Data::new(LtiStateStore::new(cache.clone()));
        let cache = Data::new(cache);

        // Only the mock's own routes need this, and they exist only under the same flag.
        let mock_suotar_store = if app_conf.test_suotar {
            warn!(
                "MOCK SUOTAR ENABLED - credit registrations are simulated and are NOT recorded in Sisu"
            );
            Some(Data::new(MockSuotarStore::new(
                self.redis_url.expose_secret(),
                self.mock_suotar_redis_db_index,
            )?))
        } else {
            None
        };

        let jwt_key = Data::new(JwtKey::new(&app_conf.jwt_password)?);

        let mcp_endpoint = Data::new(crate::domain::mcp_endpoint::build_mcp_endpoint(
            db_pool.as_ref().clone(),
            &app_conf,
            jwt_key.clone().into_inner(),
            self.file_store.clone(),
        ));

        let tmc_client = Data::new(self.tmc_client);

        let kori_client = Data::new(KoriClient::new(
            &app_conf.base_url,
            Arc::new(PgSisuCallLog::new(db_pool.as_ref().clone())),
        ));

        // Built here rather than in `from_runtime_config` because auditing every call needs the pool.
        let suotar_client = Data::new(SuotarClient::new(
            &app_conf.suotar_configuration,
            Arc::new(PgSuotarCallAudit::new(
                db_pool.as_ref().clone(),
                is_waiting_item,
            )),
        ));

        let lti_signer = if app_conf.lti_configuration.enabled {
            let signer = LtiSigner::from_config(&app_conf.lti_configuration)?;
            Some(Data::new(signer))
        } else {
            None
        };
        let lti_jwks_client = Data::new(JwksClient::new(
            cache.as_ref().clone(),
            AllowedTargets::for_lti(&app_conf.lti_configuration),
        ));

        let config = ServerConfig {
            json_config,
            db_pool,
            oauth_client,
            icu4x_blob,
            ip_to_country_mapper,
            file_store: self.file_store,
            app_conf,
            jwt_key,
            cache,
            lti_state_store,
            answer_proofs,
            payload_config,
            tmc_client,
            kori_client,
            suotar_client,
            mock_suotar_store,
            mcp_endpoint,
            lti_signer,
            lti_jwks_client,
        };
        Ok(config)
    }
}

#[derive(Clone)]
pub struct ServerConfig {
    pub payload_config: Data<PayloadConfig>,
    pub json_config: Data<web::JsonConfig>,
    pub db_pool: Data<PgPool>,
    pub oauth_client: Data<OAuthClient>,
    pub icu4x_blob: Data<Icu4xBlob>,
    pub ip_to_country_mapper: Data<IpToCountryMapper>,
    pub file_store: Arc<dyn FileStore + Send + Sync>,
    pub app_conf: Data<ApplicationConfiguration>,
    pub cache: Data<Cache>,
    pub lti_state_store: Data<LtiStateStore>,
    pub answer_proofs: Data<AnswerProofs>,
    pub jwt_key: Data<JwtKey>,
    pub tmc_client: Data<TmcClient>,
    pub kori_client: Data<KoriClient>,
    pub suotar_client: Data<SuotarClient>,
    pub mock_suotar_store: Option<Data<MockSuotarStore>>,
    pub mcp_endpoint: Data<headless_lms_mcp::http::McpEndpoint>,
    /// `None` unless LTI is enabled.
    pub lti_signer: Option<Data<LtiSigner>>,
    pub lti_jwks_client: Data<JwksClient>,
}

/// The limiter around all of `/api/v0`. The exempt routes have limits of their own.
fn api_rate_limit(limits: RateLimitConfig) -> RateLimit {
    RateLimit::new(limits)
        .bypassable()
        .exempting(&[LOGIN_PATH, LAUNCH_PATH, TOKEN_PATH])
        .exempting_under(SERVICE_PREFIXES)
}

/// Common configuration that is used by both production and testing.
pub fn configure(config: &mut ServiceConfig, server_config: ServerConfig) {
    let ServerConfig {
        json_config,
        db_pool,
        oauth_client,
        icu4x_blob,
        ip_to_country_mapper,
        file_store,
        app_conf,
        jwt_key,
        cache,
        lti_state_store,
        answer_proofs,
        payload_config,
        tmc_client,
        kori_client,
        suotar_client,
        mock_suotar_store,
        mcp_endpoint,
        lti_signer,
        lti_jwks_client,
    } = server_config;
    let api_rate_limit_config = RateLimit::global_api_rate_limit_config(app_conf.test_mode);
    // turns file_store from `dyn FileStore + Send + Sync` to `dyn FileStore` to match controllers
    // Not using Data::new for file_store to avoid double wrapping it in a arc
    let file_store = Data::from(file_store as Arc<dyn FileStore>);
    if let Some(mock_suotar_store) = mock_suotar_store {
        config.app_data(mock_suotar_store);
    }
    if let Some(lti_signer) = lti_signer {
        config.app_data(lti_signer);
    }
    config
        .app_data(payload_config)
        .app_data(json_config)
        .app_data(db_pool)
        .app_data(oauth_client)
        .app_data(icu4x_blob)
        .app_data(ip_to_country_mapper)
        .app_data(file_store)
        .app_data(app_conf.clone())
        .app_data(jwt_key)
        .app_data(cache)
        .app_data(lti_state_store)
        .app_data(answer_proofs)
        .app_data(tmc_client)
        .app_data(kori_client)
        .app_data(suotar_client)
        .app_data(mcp_endpoint)
        .app_data(lti_jwks_client)
        .service(web::scope("/.well-known").configure(crate::controllers::well_known::_add_routes))
        .service(
            web::scope("/api/v0")
                .wrap(api_rate_limit(api_rate_limit_config))
                .wrap(RequestSpan)
                .configure(|c| crate::controllers::configure_controllers(c, app_conf)),
        );
}

#[cfg(test)]
mod answer_proof_settings_tests {
    use super::*;

    #[test]
    fn an_override_cost_outside_the_declarable_range_is_refused() {
        assert!(parse_service_overrides(r#"{"tmc": {"submission_cost": -1}}"#).is_err());
        assert!(parse_service_overrides(r#"{"tmc": {"submission_cost": 17}}"#).is_err());
        let overrides = parse_service_overrides(
            r#"{"tmc": {"submission_cost": 8}, "quizzes": {"answer_windows": {"1m": {"free": 40, "full": 60, "refuse_at": 120, "lock_seconds": 300}}}}"#,
        )
        .unwrap();
        assert_eq!(overrides["tmc"].submission_cost, Some(8.0));
        assert_eq!(overrides["quizzes"].submission_cost, None);
    }

    #[test]
    fn an_override_window_out_of_order_or_unknown_is_refused() {
        assert!(
            parse_service_overrides(
                r#"{"tmc": {"answer_windows": {"1m": {"free": 4, "full": 2, "refuse_at": 8, "lock_seconds": 0}}}}"#
            )
            .is_err()
        );
        assert!(
            parse_service_overrides(
                r#"{"tmc": {"answer_windows": {"2m": {"free": 1, "full": 2, "refuse_at": 3, "lock_seconds": 0}}}}"#
            )
            .is_err()
        );
        assert!(
            parse_service_overrides(r#"{"tmc": {"free_answers_per_10_minutes": 40}}"#).is_err()
        );
    }
}

#[cfg(test)]
mod rate_limit_tests {
    use actix_web::{App, test};

    use super::*;

    #[actix_web::test]
    async fn only_lti_calls_from_other_servers_skip_the_global_limit() {
        let limits = RateLimitConfig {
            per_minute: Some(1),
            ..Default::default()
        };
        let app = test::init_service(
            App::new().service(
                web::scope("/api/v0")
                    .wrap(api_rate_limit(limits))
                    .default_service(web::to(HttpResponse::Ok)),
            ),
        )
        .await;
        let status = async |path: &str| {
            let request = test::TestRequest::get()
                .uri(&format!("/api/v0{path}"))
                .insert_header(("x-forwarded-for", "1.2.3.4"))
                .to_request();
            test::call_service(&app, request).await.status()
        };
        let id = uuid::Uuid::new_v4();

        assert_eq!(status("/main-frontend/lti").await, StatusCode::OK);
        for path in [
            "/lti/tool/login".to_string(),
            "/lti/tool/launch".to_string(),
            "/lti/platform/token".to_string(),
            format!("/lti/platform/ags/courses/{id}/lineitems?limit=10"),
            format!("/lti/platform/ags/lineitems/{id}/scores"),
        ] {
            assert_eq!(status(&path).await, StatusCode::OK, "{path}");
        }
        for path in [
            "/main-frontend/lti".to_string(),
            format!("/main-frontend/courses/{id}"),
            "/lti/platform/token/more".to_string(),
            "/lti/platform/ags".to_string(),
            "/lti/platform/agsx/1".to_string(),
            "/lti/platform/auth".to_string(),
            format!("/lti/platform/launch/{id}"),
            "/lti/platform/deep-link".to_string(),
            "/lti/platform/jwks.json".to_string(),
        ] {
            let status = status(&path).await;
            assert_eq!(status, StatusCode::TOO_MANY_REQUESTS, "{path}");
        }
    }
}
