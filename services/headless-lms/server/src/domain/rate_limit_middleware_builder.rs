use crate::config::server_runtime_config;
use crate::domain::authentication::{constant_time_eq_str, session_user_id};
use actix_session::SessionExt;
use actix_web::{
    Error, HttpMessage, HttpRequest, HttpResponse,
    body::{EitherBody, MessageBody},
    dev::{Service, ServiceRequest, ServiceResponse, Transform},
    http::{StatusCode, header},
};
use futures_util::future::{LocalBoxFuture, Ready, ready};
use governor::{
    Quota, RateLimiter,
    clock::{Clock, DefaultClock},
    state::keyed::DefaultKeyedStateStore,
};
use headless_lms_models::library::oauth::bearer::TokenSubject;
use secrecy::ExposeSecret;
#[cfg(test)]
use secrecy::SecretString;
use std::{
    net::{IpAddr, SocketAddr},
    num::NonZeroU32,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    task::{Context, Poll},
    time::Duration,
};

#[derive(Clone, Debug, Default)]
pub struct RateLimitConfig {
    pub per_second: Option<u64>,
    pub per_minute: Option<u64>,
    pub per_hour: Option<u64>,
    pub per_day: Option<u64>,
    pub per_month: Option<u64>,
}

/// Whose requests share one quota.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RateLimitKey {
    /// [`request_client_ip`], falling back to the peer address when the forwarded entry is not an
    /// address.
    #[default]
    ClientIp,
    /// The user of the request's access token, else the signed-in user, falling back to the client
    /// IP for anonymous requests. For endpoints that act on the caller's own data, where users
    /// behind one NAT address must not share a quota.
    User,
    /// The grant of the request's access token. Must sit inside the middleware that authenticates
    /// the token and puts its [`TokenSubject`] in the request extensions; falls back to the client
    /// IP without one.
    Grant,
}

/// Request header whose value, when equal to `RATELIMIT_PROTECTION_SAFE_API_KEY`, skips a
/// [`RateLimit::bypassable`] limiter. tmc-server sends it, and we send it to tmc-server.
pub const RATELIMIT_PROTECTION_SAFE_API_KEY_HEADER: &str = "RATELIMIT-PROTECTION-SAFE-API-KEY";

/// Which key, if any, lets a request skip the limiter.
#[derive(Clone)]
enum Bypass {
    Off,
    RuntimeConfigKey,
    #[cfg(test)]
    Key(SecretString),
}

type Key = String;
type Limiter = RateLimiter<Key, DefaultKeyedStateStore<Key>, DefaultClock>;

/// The quotas of one [`RateLimitConfig`], kept per key. [`RateLimit`] keys them by request; use
/// this directly only where the key is known after the request is read, such as a user resolved
/// from a token in the body.
pub struct EndpointLimiters {
    month: Option<Limiter>,
    day: Option<Limiter>,
    hour: Option<Limiter>,
    minute: Option<Limiter>,
    second: Option<Limiter>,
    calls: AtomicU64,
}

impl EndpointLimiters {
    /// A zero or over-`u32` quota in `cfg` is off.
    pub fn from_config(cfg: &RateLimitConfig) -> Self {
        Self {
            month: cfg.per_month.and_then(|n| {
                build_custom_period_limiter(n, Duration::from_secs(30 * 24 * 60 * 60))
            }),
            day: cfg
                .per_day
                .and_then(|n| build_custom_period_limiter(n, Duration::from_secs(24 * 60 * 60))),
            hour: cfg.per_hour.and_then(|n| build_limiter(n, Quota::per_hour)),
            minute: cfg
                .per_minute
                .and_then(|n| build_limiter(n, Quota::per_minute)),
            second: cfg
                .per_second
                .and_then(|n| build_limiter(n, Quota::per_second)),
            calls: AtomicU64::new(0),
        }
    }

    /// Counts a request by `key` against every quota. `Err` holds how long until all of them allow
    /// it again, for `Retry-After`.
    pub fn check_key(&self, key: String) -> Result<(), Duration> {
        const RETAIN_EVERY: u64 = 1024;
        const SHRINK_EVERY: u64 = 65_536;

        let n = self.calls.fetch_add(1, Ordering::Relaxed) + 1;
        if n.is_multiple_of(RETAIN_EVERY) {
            for limiter in self.iter() {
                limiter.retain_recent();
            }
            if n.is_multiple_of(SHRINK_EVERY) {
                for limiter in self.iter() {
                    limiter.shrink_to_fit();
                }
            }
        }

        let now = DefaultClock::default().now();
        let mut retry_after: Option<Duration> = None;
        for limiter in self.iter() {
            if let Err(negative) = limiter.check_key(&key) {
                let wait = negative.wait_time_from(now);
                retry_after = Some(retry_after.map_or(wait, |cur| cur.max(wait)));
            }
        }
        retry_after.map_or(Ok(()), Err)
    }

    fn iter(&self) -> impl Iterator<Item = &Limiter> {
        self.month
            .iter()
            .chain(self.day.iter())
            .chain(self.hour.iter())
            .chain(self.minute.iter())
            .chain(self.second.iter())
    }

    fn is_empty(&self) -> bool {
        self.second.is_none()
            && self.minute.is_none()
            && self.hour.is_none()
            && self.day.is_none()
            && self.month.is_none()
    }
}

fn build_limiter<F>(n: u64, quota_fn: F) -> Option<Limiter>
where
    F: FnOnce(NonZeroU32) -> Quota,
{
    let n32 = NonZeroU32::new(u32::try_from(n).ok()?)?;
    Some(RateLimiter::keyed(quota_fn(n32)))
}

fn build_custom_period_limiter(n: u64, period: Duration) -> Option<Limiter> {
    let n32 = NonZeroU32::new(u32::try_from(n).ok()?)?;
    let quota = Quota::with_period(period)?.allow_burst(n32);
    Some(RateLimiter::keyed(quota))
}

fn too_many_requests(retry_after: Duration) -> HttpResponse {
    HttpResponse::build(StatusCode::TOO_MANY_REQUESTS)
        .insert_header((header::RETRY_AFTER, retry_after.as_secs().max(1).to_string()))
        .content_type("application/json")
        .body(r#"{"type":"rate_limit","message_key":"rate_limited","message":"Too many requests. Please try again later."}"#.to_string())
}

#[derive(Clone)]
pub struct RateLimit {
    limiters: Arc<EndpointLimiters>,
    key: RateLimitKey,
    bypass: Bypass,
    exempt_paths: &'static [&'static str],
    exempt_prefixes: &'static [&'static str],
}

impl RateLimit {
    /// Global `/api/v0` limits aligned with nginx ingress `limit-rps` and `limit-rpm`; relaxed when `TEST_MODE` is set.
    pub fn global_api_rate_limit_config(test_mode: bool) -> RateLimitConfig {
        if test_mode {
            RateLimitConfig {
                per_second: Some(10000),
                per_minute: Some(200000),
                ..Default::default()
            }
        } else {
            RateLimitConfig {
                per_second: Some(20),
                per_minute: Some(1000),
                per_hour: Some(10000),
                ..Default::default()
            }
        }
    }

    pub fn new(cfg: RateLimitConfig) -> Self {
        Self {
            limiters: Arc::new(EndpointLimiters::from_config(&cfg)),
            key: RateLimitKey::default(),
            bypass: Bypass::Off,
            exempt_paths: &[],
            exempt_prefixes: &[],
        }
    }

    /// Shares each quota by `key` instead of by client IP.
    pub fn keyed_by(self, key: RateLimitKey) -> Self {
        Self { key, ..self }
    }

    /// Skips requests whose full path is exactly one of `paths`, for routes that have their own
    /// limit. They do not use up the quota either.
    pub fn exempting(self, paths: &'static [&'static str]) -> Self {
        Self {
            exempt_paths: paths,
            ..self
        }
    }

    /// Like [`Self::exempting`], for every path under `prefixes`. Each must end with a slash, so
    /// that it matches no sibling.
    pub fn exempting_under(self, prefixes: &'static [&'static str]) -> Self {
        debug_assert!(prefixes.iter().all(|prefix| prefix.ends_with('/')));
        Self {
            exempt_prefixes: prefixes,
            ..self
        }
    }

    /// Lets requests carrying the configured `RATELIMIT_PROTECTION_SAFE_API_KEY` in
    /// [`RATELIMIT_PROTECTION_SAFE_API_KEY_HEADER`] skip this limiter, for trusted servers that
    /// call on behalf of many users from one IP. Never use it on brute-force limiters.
    pub fn bypassable(self) -> Self {
        Self {
            bypass: Bypass::RuntimeConfigKey,
            ..self
        }
    }

    #[cfg(test)]
    fn bypassable_with(self, safe_api_key: SecretString) -> Self {
        Self {
            bypass: Bypass::Key(safe_api_key),
            ..self
        }
    }
}

impl<S, B> Transform<S, ServiceRequest> for RateLimit
where
    S: Service<ServiceRequest, Response = ServiceResponse<B>, Error = Error> + 'static,
    B: MessageBody + 'static,
{
    type Response = ServiceResponse<EitherBody<B>>;
    type Error = Error;
    type InitError = ();
    type Transform = RateLimitInner<S>;
    type Future = Ready<Result<Self::Transform, Self::InitError>>;

    fn new_transform(&self, service: S) -> Self::Future {
        ready(Ok(RateLimitInner {
            service,
            limiters: self.limiters.clone(),
            key: self.key,
            bypass: self.bypass.clone(),
            exempt_paths: self.exempt_paths,
            exempt_prefixes: self.exempt_prefixes,
        }))
    }
}

pub struct RateLimitInner<S> {
    service: S,
    limiters: Arc<EndpointLimiters>,
    key: RateLimitKey,
    bypass: Bypass,
    exempt_paths: &'static [&'static str],
    exempt_prefixes: &'static [&'static str],
}

impl<S> RateLimitInner<S> {
    fn is_exempt(&self, path: &str) -> bool {
        self.exempt_paths.contains(&path)
            || self
                .exempt_prefixes
                .iter()
                .any(|prefix| path.starts_with(prefix))
    }

    fn carries_bypass_key(&self, req: &ServiceRequest) -> bool {
        let Some(provided) = req
            .headers()
            .get(RATELIMIT_PROTECTION_SAFE_API_KEY_HEADER)
            .and_then(|value| value.to_str().ok())
        else {
            return false;
        };
        let expected = match &self.bypass {
            Bypass::Off => return false,
            Bypass::RuntimeConfigKey => server_runtime_config()
                .ratelimit_protection_safe_api_key
                .expose_secret(),
            #[cfg(test)]
            Bypass::Key(key) => key.expose_secret(),
        };
        !expected.is_empty() && constant_time_eq_str(provided, expected)
    }
}

impl<S, B> Service<ServiceRequest> for RateLimitInner<S>
where
    S: Service<ServiceRequest, Response = ServiceResponse<B>, Error = Error> + 'static,
    B: MessageBody + 'static,
{
    type Response = ServiceResponse<EitherBody<B>>;
    type Error = Error;
    type Future = LocalBoxFuture<'static, Result<Self::Response, Self::Error>>;

    fn poll_ready(&self, cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        self.service.poll_ready(cx)
    }

    fn call(&self, req: ServiceRequest) -> Self::Future {
        if self.limiters.is_empty() || self.carries_bypass_key(&req) || self.is_exempt(req.path()) {
            let fut = self.service.call(req);
            return Box::pin(async move { fut.await.map(|r| r.map_into_left_body()) });
        }

        let token_subject = req.extensions().get::<TokenSubject>().copied();
        let key = match self.key {
            RateLimitKey::User => token_subject
                .map(|subject| subject.user_id)
                .or_else(|| session_user_id(&req.get_session()))
                .map(|id| format!("user:{id}"))
                .unwrap_or_else(|| extract_client_ip_key(&req)),
            RateLimitKey::Grant => token_subject
                .map(|subject| format!("grant:{}", subject.grant_id))
                .unwrap_or_else(|| extract_client_ip_key(&req)),
            RateLimitKey::ClientIp => extract_client_ip_key(&req),
        };

        if let Err(retry_after) = self.limiters.check_key(key) {
            let resp = too_many_requests(retry_after);
            return Box::pin(async move { Ok(req.into_response(resp).map_into_right_body()) });
        }

        let fut = self.service.call(req);
        Box::pin(async move { fut.await.map(|r| r.map_into_left_body()) })
    }
}

fn extract_client_ip_key(req: &ServiceRequest) -> String {
    if let Some(ip) = request_client_ip(req.request()).or_else(|| req.peer_addr().map(|sa| sa.ip()))
    {
        return ip.to_string();
    }

    format!("unknown:{}|{}", req.connection_info().host(), req.path())
}

/// The client IP as the one proxy in front of us saw it: the right-most `X-Forwarded-For` entry,
/// or the peer address when there is none. `None` when that entry is not an address.
///
/// Every entry left of the right-most is the client's to forge. Matches Express's `req.ip` under
/// `trust proxy 1`, which is what mooc.fi binds handoffs to; both sides must count the same number
/// of proxy hops.
pub fn request_client_ip(req: &HttpRequest) -> Option<IpAddr> {
    let forwarded_for = req
        .headers()
        .get_all(header::X_FORWARDED_FOR)
        .last()
        .map(|value| value.to_str().ok()?.rsplit(',').next().map(str::trim));
    match forwarded_for {
        Some(entry) => {
            let entry = entry?;
            entry
                .parse::<IpAddr>()
                .ok()
                .or_else(|| entry.parse::<SocketAddr>().ok().map(|address| address.ip()))
        }
        None => req.peer_addr().map(|address| address.ip()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use actix_http::Request;
    use actix_web::{
        App, HttpResponse,
        body::{BoxBody, EitherBody},
        dev::{Service, ServiceResponse},
        http::header,
        test, web,
    };
    use std::net::{IpAddr, Ipv4Addr, SocketAddr};

    fn mw(
        per_minute: Option<u64>,
        per_hour: Option<u64>,
        per_day: Option<u64>,
        per_month: Option<u64>,
    ) -> RateLimit {
        RateLimit::new(RateLimitConfig {
            per_minute,
            per_hour,
            per_day,
            per_month,
            ..Default::default()
        })
    }

    #[actix_web::test]
    async fn global_api_rate_limit_config_uses_test_mode_argument() {
        let test_cfg = RateLimit::global_api_rate_limit_config(true);
        assert_eq!(test_cfg.per_second, Some(10000));
        assert_eq!(test_cfg.per_minute, Some(200000));
        assert_eq!(test_cfg.per_hour, None);

        let production_cfg = RateLimit::global_api_rate_limit_config(false);
        assert_eq!(production_cfg.per_second, Some(20));
        assert_eq!(production_cfg.per_minute, Some(1000));
        assert_eq!(production_cfg.per_hour, Some(10000));
    }

    async fn call_get<S>(
        app: &S,
        uri: &str,
        xff: Option<&str>,
        peer: Option<SocketAddr>,
    ) -> ServiceResponse<EitherBody<BoxBody>>
    where
        S: Service<Request, Response = ServiceResponse<EitherBody<BoxBody>>, Error = Error>,
    {
        let mut tr = test::TestRequest::get().uri(uri);
        if let Some(v) = xff {
            tr = tr.insert_header(("x-forwarded-for", v));
        }
        if let Some(p) = peer {
            tr = tr.peer_addr(p);
        }
        test::call_service(app, tr.to_request()).await
    }

    fn retry_after_secs(resp: &ServiceResponse<EitherBody<BoxBody>>) -> Option<u64> {
        resp.headers()
            .get(header::RETRY_AFTER)
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.parse::<u64>().ok())
    }

    async fn app(
        mw: RateLimit,
    ) -> impl Service<Request, Response = ServiceResponse<EitherBody<BoxBody>>, Error = Error> {
        test::init_service(
            App::new()
                .wrap(mw)
                .route("/", web::get().to(|| async { HttpResponse::Ok().finish() }))
                .route(
                    "/other",
                    web::get().to(|| async { HttpResponse::Ok().finish() }),
                ),
        )
        .await
    }

    #[actix_web::test]
    async fn key_is_trimmed_rightmost_forwarded_entry() {
        let req = test::TestRequest::get()
            .uri("/x")
            .insert_header(("x-forwarded-for", "6.6.6.6, 9.9.9.9 "))
            .to_srv_request();

        assert_eq!(super::extract_client_ip_key(&req), "9.9.9.9");
    }

    #[actix_web::test]
    async fn key_empty_forwarded_entry_falls_back_to_peer_ip() {
        let peer = SocketAddr::new(IpAddr::V4(Ipv4Addr::new(1, 2, 3, 4)), 5555);
        let req = test::TestRequest::get()
            .uri("/x")
            .insert_header(("x-forwarded-for", "     "))
            .peer_addr(peer)
            .to_srv_request();

        assert_eq!(super::extract_client_ip_key(&req), "1.2.3.4");
    }

    #[actix_web::test]
    async fn key_no_forwarded_header_uses_peer_ip() {
        let peer = SocketAddr::new(IpAddr::V4(Ipv4Addr::new(10, 0, 0, 9)), 1234);
        let req = test::TestRequest::get()
            .uri("/x")
            .peer_addr(peer)
            .to_srv_request();
        assert_eq!(super::extract_client_ip_key(&req), "10.0.0.9");
    }

    #[actix_web::test]
    async fn key_no_forwarded_header_and_no_peer_uses_unknown_host_and_path() {
        let req = test::TestRequest::get().uri("/path123").to_srv_request();
        let k = super::extract_client_ip_key(&req);
        assert!(k.starts_with("unknown:"), "key={k}");
        assert!(k.contains("|/path123"), "key={k}");
    }

    #[actix_web::test]
    async fn passthrough_when_no_limits() {
        let app = app(mw(None, None, None, None)).await;

        let r1 = call_get(&app, "/", Some("1.2.3.4"), None).await;
        let r2 = call_get(&app, "/", Some("1.2.3.4"), None).await;

        assert_eq!(r1.status(), StatusCode::OK);
        assert_eq!(r2.status(), StatusCode::OK);
        assert!(r2.headers().get(header::RETRY_AFTER).is_none());
    }

    #[actix_web::test]
    async fn per_minute_zero_disables_window() {
        let app = app(mw(Some(0), None, None, None)).await;

        let r1 = call_get(&app, "/", Some("1.2.3.4"), None).await;
        let r2 = call_get(&app, "/", Some("1.2.3.4"), None).await;

        assert_eq!(r1.status(), StatusCode::OK);
        assert_eq!(r2.status(), StatusCode::OK);
    }

    #[actix_web::test]
    async fn per_minute_over_u32_disables_window() {
        let app = app(mw(Some(u64::from(u32::MAX) + 1), None, None, None)).await;

        let r1 = call_get(&app, "/", Some("1.2.3.4"), None).await;
        let r2 = call_get(&app, "/", Some("1.2.3.4"), None).await;

        assert_eq!(r1.status(), StatusCode::OK);
        assert_eq!(r2.status(), StatusCode::OK);
    }

    #[actix_web::test]
    async fn blocks_second_request_same_key() {
        let app = app(mw(Some(1), None, None, None)).await;

        let ok = call_get(&app, "/", Some("1.2.3.4"), None).await;
        assert_eq!(ok.status(), StatusCode::OK);

        let blocked = call_get(&app, "/", Some("1.2.3.4"), None).await;
        assert_eq!(blocked.status(), StatusCode::TOO_MANY_REQUESTS);

        let ra = retry_after_secs(&blocked).expect("missing Retry-After");
        assert!(ra >= 1);
    }

    #[actix_web::test]
    async fn retry_after_is_integer_seconds_and_body_is_json() {
        let app = app(mw(Some(1), None, None, None)).await;

        let _ = call_get(&app, "/", Some("1.2.3.4"), None).await;
        let blocked = call_get(&app, "/", Some("1.2.3.4"), None).await;

        assert_eq!(blocked.status(), StatusCode::TOO_MANY_REQUESTS);

        let ra_hdr = blocked.headers().get(header::RETRY_AFTER).unwrap();
        let ra_str = ra_hdr.to_str().unwrap();
        assert!(
            ra_str.parse::<u64>().is_ok(),
            "Retry-After not int: {ra_str}"
        );

        let bytes = test::read_body(blocked).await;
        let body = std::str::from_utf8(&bytes).unwrap();
        assert!(body.contains(r#""type":"rate_limit""#), "body={body}");
        let v: serde_json::Value = serde_json::from_str(body).unwrap();
        assert_eq!(v["type"], "rate_limit");
        assert_eq!(v["message_key"], "rate_limited");
        assert!(v.get("retry_after").is_none());
    }

    #[actix_web::test]
    async fn different_keys_independent() {
        let app = app(mw(Some(1), None, None, None)).await;

        let a1 = call_get(&app, "/", Some("10.0.0.1"), None).await;
        let b1 = call_get(&app, "/", Some("10.0.0.2"), None).await;
        assert_eq!(a1.status(), StatusCode::OK);
        assert_eq!(b1.status(), StatusCode::OK);

        let a2 = call_get(&app, "/", Some("10.0.0.1"), None).await;
        assert_eq!(a2.status(), StatusCode::TOO_MANY_REQUESTS);
    }

    #[actix_web::test]
    async fn same_key_shared_across_routes_in_same_app() {
        let app = app(mw(Some(1), None, None, None)).await;

        let r1 = call_get(&app, "/", Some("1.2.3.4"), None).await;
        assert_eq!(r1.status(), StatusCode::OK);

        let r2 = call_get(&app, "/other", Some("1.2.3.4"), None).await;
        assert_eq!(r2.status(), StatusCode::TOO_MANY_REQUESTS);
    }

    #[actix_web::test]
    async fn max_retry_after_prefers_longer_window() {
        let app = app(mw(Some(1), Some(1), None, None)).await;

        let r1 = call_get(&app, "/", Some("1.2.3.4"), None).await;
        assert_eq!(r1.status(), StatusCode::OK);

        let r2 = call_get(&app, "/", Some("1.2.3.4"), None).await;
        assert_eq!(r2.status(), StatusCode::TOO_MANY_REQUESTS);

        let ra = retry_after_secs(&r2).expect("missing Retry-After");
        // hour window should dominate minute window; be tolerant but meaningful
        assert!(ra >= 120, "expected hour-dominated Retry-After, got {ra}");
    }

    #[actix_web::test]
    async fn peer_addr_used_when_no_forwarded_headers() {
        let app = app(mw(Some(1), None, None, None)).await;

        let peer = SocketAddr::new(IpAddr::V4(Ipv4Addr::new(7, 7, 7, 7)), 9999);
        let r1 = call_get(&app, "/", None, Some(peer)).await;
        let r2 = call_get(&app, "/", None, Some(peer)).await;

        assert_eq!(r1.status(), StatusCode::OK);
        assert_eq!(r2.status(), StatusCode::TOO_MANY_REQUESTS);
    }

    #[actix_web::test]
    async fn empty_forwarded_header_does_not_create_empty_key_bucket() {
        let app = app(mw(Some(1), None, None, None)).await;

        let peer = SocketAddr::new(IpAddr::V4(Ipv4Addr::new(8, 8, 8, 8)), 1111);
        let r1 = call_get(&app, "/", Some("   "), Some(peer)).await;
        let r2 = call_get(&app, "/", Some("   "), Some(peer)).await;

        assert_eq!(r1.status(), StatusCode::OK);
        assert_eq!(r2.status(), StatusCode::TOO_MANY_REQUESTS);
    }

    #[actix_web::test]
    async fn unknown_bucket_includes_path_to_reduce_collisions() {
        let app = app(mw(Some(1), None, None, None)).await;

        let r1 = call_get(&app, "/", None, None).await;
        let r2 = call_get(&app, "/other", None, None).await;

        assert_eq!(r1.status(), StatusCode::OK);
        assert_eq!(r2.status(), StatusCode::OK);

        let r1b = call_get(&app, "/", None, None).await;
        assert_eq!(r1b.status(), StatusCode::TOO_MANY_REQUESTS);
    }

    #[actix_web::test]
    async fn housekeeping_retain_recent_path_executes() {
        // Trigger retain_recent() at 1024 calls; keep limit huge to avoid 429.
        let app = app(mw(Some(1_000_000), None, None, None)).await;

        for i in 0..=1024 {
            let ip = format!("192.0.2.{}", (i % 250) + 1);
            let resp = call_get(&app, "/", Some(&ip), None).await;
            assert_eq!(resp.status(), StatusCode::OK, "i={i} ip={ip}");
        }
    }

    #[actix_web::test]
    async fn forwarded_port_does_not_split_the_key() {
        let app = app(mw(Some(1), None, None, None)).await;

        let a = call_get(&app, "/", Some("1.2.3.4"), None).await;
        let b = call_get(&app, "/", Some("1.2.3.4:12345"), None).await;

        assert_eq!(a.status(), StatusCode::OK);
        assert_eq!(b.status(), StatusCode::TOO_MANY_REQUESTS);
    }

    async fn call_get_with_safe_api_key<S>(
        app: &S,
        safe_api_key: &str,
    ) -> ServiceResponse<EitherBody<BoxBody>>
    where
        S: Service<Request, Response = ServiceResponse<EitherBody<BoxBody>>, Error = Error>,
    {
        let req = test::TestRequest::get()
            .uri("/")
            .insert_header(("x-forwarded-for", "1.2.3.4"))
            .insert_header((RATELIMIT_PROTECTION_SAFE_API_KEY_HEADER, safe_api_key))
            .to_request();
        test::call_service(app, req).await
    }

    #[actix_web::test]
    async fn bypassable_limiter_skips_requests_with_safe_api_key() {
        let app = app(mw(Some(1), None, None, None).bypassable_with("safe-key".into())).await;

        for _ in 0..3 {
            let resp = call_get_with_safe_api_key(&app, "safe-key").await;
            assert_eq!(resp.status(), StatusCode::OK);
        }
    }

    #[actix_web::test]
    async fn bypassable_limiter_limits_wrong_safe_api_key() {
        let app = app(mw(Some(1), None, None, None).bypassable_with("safe-key".into())).await;

        let r1 = call_get_with_safe_api_key(&app, "wrong-key").await;
        let r2 = call_get_with_safe_api_key(&app, "wrong-key").await;

        assert_eq!(r1.status(), StatusCode::OK);
        assert_eq!(r2.status(), StatusCode::TOO_MANY_REQUESTS);
    }

    #[actix_web::test]
    async fn non_bypassable_limiter_limits_safe_api_key() {
        let app = app(mw(Some(1), None, None, None)).await;

        let r1 = call_get_with_safe_api_key(&app, "safe-key").await;
        let r2 = call_get_with_safe_api_key(&app, "safe-key").await;

        assert_eq!(r1.status(), StatusCode::OK);
        assert_eq!(r2.status(), StatusCode::TOO_MANY_REQUESTS);
    }

    #[actix_web::test]
    async fn empty_configured_safe_api_key_never_bypasses() {
        let app = app(mw(Some(1), None, None, None).bypassable_with("".into())).await;

        let r1 = call_get_with_safe_api_key(&app, "").await;
        let r2 = call_get_with_safe_api_key(&app, "").await;

        assert_eq!(r1.status(), StatusCode::OK);
        assert_eq!(r2.status(), StatusCode::TOO_MANY_REQUESTS);
    }

    #[actix_web::test]
    async fn exempt_paths_are_matched_exactly_and_use_no_quota() {
        let ok = || async { HttpResponse::Ok().finish() };
        let app = test::init_service(
            App::new().service(
                web::scope("/api")
                    .wrap(mw(Some(1), None, None, None).exempting(&["/api/launch"]))
                    .default_service(web::to(ok)),
            ),
        )
        .await;
        let status = async |uri: &str| {
            let request = test::TestRequest::get()
                .uri(uri)
                .insert_header(("x-forwarded-for", "1.2.3.4"))
                .to_request();
            test::call_service(&app, request).await.status()
        };

        for uri in ["/api/launch", "/api/launch?a=1", "/api/launch"] {
            assert_eq!(status(uri).await, StatusCode::OK, "{uri}");
        }

        assert_eq!(status("/api/other").await, StatusCode::OK);
        for uri in [
            "/api/other",
            "/api/launch/",
            "/api/launch/more",
            "/api/Launch",
            "/api/other?path=/api/launch",
        ] {
            assert_eq!(status(uri).await, StatusCode::TOO_MANY_REQUESTS, "{uri}");
        }

        assert_eq!(status("/api/launch").await, StatusCode::OK);
    }
}
