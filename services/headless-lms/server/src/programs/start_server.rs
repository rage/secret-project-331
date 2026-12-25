use crate::{
    config::{self, ServerConfigBuilder, ServerRuntimeConfig, set_server_runtime_config},
    domain::request_span_middleware::redacted_path,
    setup_tracing,
};
use actix_session::{
    SessionMiddleware,
    config::{CookieContentSecurity, PersistentSession, SessionLifecycle, TtlExtensionPolicy},
    storage::CookieSessionStore,
};
use actix_web::{
    App, HttpServer,
    cookie::{Key, SameSite},
    dev::ServiceRequest,
    middleware::{DefaultHeaders, Logger},
};
use listenfd::ListenFd;
use secrecy::ExposeSecret;
use std::time::Duration;

/// The entrypoint to the server.
pub async fn main() -> anyhow::Result<()> {
    setup_tracing()?;

    let runtime_config = ServerRuntimeConfig::try_from_env()?;
    let private_cookie_key = runtime_config.private_cookie_key.clone();
    let test_mode = runtime_config.test_mode;
    let allow_no_https_for_development = runtime_config.allow_no_https_for_development;
    let host = runtime_config.host.clone();
    let port = runtime_config.port.clone();
    set_server_runtime_config(runtime_config.clone())?;

    if test_mode {
        info!("***********************************");
        info!("*  Starting backend in test mode  *");
        info!("***********************************");
    }
    let server_config = ServerConfigBuilder::from_runtime_config(&runtime_config)
        .await
        .expect("Failed to create server config builder from runtime config")
        .build()
        .await
        .expect("Failed to create server config");
    if let Ok(mut conn) = server_config.db_pool.acquire().await {
        crate::domain::oauth::native_client_check::warn_about_native_editor_client(&mut conn).await;
    }
    // In the server process rather than a worker deployment of its own, because the syncs upload
    // archives that this process serves, and a local file store is not shared between pods. On a
    // thread of its own because cloning and archiving a repository block.
    {
        let pool = server_config.db_pool.as_ref().clone();
        let file_store = std::sync::Arc::clone(&server_config.file_store);
        let app_conf = server_config.app_conf.as_ref().clone();
        let jwt_key = server_config.jwt_key.clone().into_inner();
        std::thread::Builder::new()
            .name("exercise-repository-sync".to_string())
            .spawn(move || {
                let runtime = match tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    Ok(runtime) => runtime,
                    Err(err) => {
                        error!("Could not start the exercise repository sync worker: {err:#}");
                        return;
                    }
                };
                if let Err(err) =
                    runtime.block_on(crate::domain::exercise_repositories::run_sync_worker(
                        pool, file_store, app_conf, jwt_key,
                    ))
                {
                    error!("The exercise repository sync worker stopped: {err:#}");
                }
            })?;
    }
    let mut server = HttpServer::new(move || {
        let server_config = server_config.clone();
        App::new()
            .configure(move |config| config::configure(config, server_config))
            .wrap(
                SessionMiddleware::builder(
                    CookieSessionStore::default(),
                    Key::from(private_cookie_key.expose_secret().as_bytes()),
                )
                .cookie_name("session".to_string())
                .cookie_secure(!allow_no_https_for_development)
                .cookie_same_site(SameSite::Strict) // Default api can only be accessed from the main website. Public api will be less strict on this.
                .cookie_http_only(true) // Cookie is inaccessible from javascript for security
                .cookie_path("/api".to_string()) // browser won't send the cookie unless this path exists in the request url
                .cookie_content_security(CookieContentSecurity::Private)
                .session_lifecycle(SessionLifecycle::PersistentSession(
                    PersistentSession::default()
                        .session_ttl(actix_web::cookie::time::Duration::days(100))
                        .session_ttl_extension_policy(TtlExtensionPolicy::OnEveryRequest),
                ))
                .build(),
            )
            .wrap(DefaultHeaders::new().add(("X-Content-Type-Options", "nosniff")))
            .wrap(
                Logger::new(
                    "Completed %{request_line}xi %s %b bytes - %D ms, request_id=%{request-id}o",
                )
                .custom_request_replace("request_line", redacted_request_line),
            )
    })
    // Must outlive ingress-nginx's 60 s upstream keepalive, or nginx reuses a connection we are
    // closing and answers the (unretried) POST with a 502.
    .keep_alive(Duration::from_secs(75));

    // this will enable us to keep application running during recompile: systemfd --no-pid -s http::5000 -- cargo watch -x run
    let mut listenfd = ListenFd::from_env();
    server = match listenfd.take_tcp_listener(0)? {
        Some(listener) => server.listen(listener)?,
        None => {
            let bind_address = format!("{}:{}", host, port);
            info!("Binding to address: {}", bind_address);
            server.bind(bind_address)?
        }
    };

    info!("Starting server.");
    server.run().await?;

    Ok(())
}

/// The request line for the access log with query values dropped (names kept): student numbers
/// travel in search query parameters.
fn redacted_request_line(req: &ServiceRequest) -> String {
    let mut path = redacted_path(req.path());
    let query = req.query_string();
    if !query.is_empty() {
        path.push('?');
        for (i, pair) in query.split('&').enumerate() {
            if i > 0 {
                path.push('&');
            }
            path.push_str(pair.split('=').next().unwrap_or_default());
        }
    }
    format!("{} {} {:?}", req.method(), path, req.version())
}

#[cfg(test)]
mod tests {
    use actix_web::test::TestRequest;

    use super::*;

    fn line(uri: &str) -> String {
        redacted_request_line(&TestRequest::get().uri(uri).to_srv_request())
    }

    #[test]
    fn drops_the_registration_token() {
        assert_eq!(
            line("/api/v0/lti/tool/register?token=s3cr3t"),
            "GET /api/v0/lti/tool/register?token HTTP/1.1"
        );
    }

    #[test]
    fn drops_the_value_of_every_parameter() {
        assert_eq!(
            line("/search?a=one&b=two&a=three"),
            "GET /search?a&b&a HTTP/1.1"
        );
    }

    #[test]
    fn drops_values_with_encoded_or_literal_separators() {
        for value in [
            "one%26two%3Dthree%3F",
            "https%3A%2F%2Fmoodle.example%2F%3Fid%3D1",
            "abc==",
            "one=two=three",
            "https://moodle.example/path?id=1",
        ] {
            assert_eq!(
                line(&format!("/register?token={value}&next=x")),
                "GET /register?token&next HTTP/1.1",
                "{value}"
            );
        }
    }

    #[test]
    fn keeps_a_parameter_without_a_value_as_a_name() {
        assert_eq!(
            line("/search?flag&empty=&=nameless"),
            "GET /search?flag&empty& HTTP/1.1"
        );
    }

    #[test]
    fn leaves_out_an_empty_query() {
        assert_eq!(line("/search?"), "GET /search HTTP/1.1");
    }

    #[test]
    fn keeps_a_path_without_a_query() {
        assert_eq!(
            line("/api/v0/lti/tool/register"),
            "GET /api/v0/lti/tool/register HTTP/1.1"
        );
    }
}
