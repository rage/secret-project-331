/*!
Middleware that wraps HTTP requests to tokio tracing spans for debugging and attaches a request id to all log messages.
*/

use super::request_id::RequestId;
use actix_http::{
    HttpMessage,
    header::{HeaderName, HeaderValue},
};
use actix_web::{
    Error,
    dev::{ConnectionInfo, Service, ServiceRequest, ServiceResponse, Transform, forward_ready},
};
use futures_util::future::LocalBoxFuture;
use headless_lms_utils::url_encoding::url_decode;
use std::future::{Ready, ready};
use tracing::Instrument;
use uuid::Uuid;

/// The client address as seen through proxy headers, for log lines.
pub fn client_ip(connection_info: &ConnectionInfo) -> Option<&str> {
    connection_info.realip_remote_addr()
}

/// The path for log lines, with the student-number linking token masked.
/// Compares decoded segments, as the router does, but writes them as they came in.
pub fn redacted_path(path: &str) -> String {
    let mut redacted = String::with_capacity(path.len());
    let mut is_token_segment = false;
    for (i, segment) in path.split('/').enumerate() {
        if i > 0 {
            redacted.push('/');
        }
        // `//` must not let the token after it through.
        if segment.is_empty() {
            continue;
        }
        redacted.push_str(if is_token_segment { "{token}" } else { segment });
        // One that is not UTF-8 names no route.
        let decoded = url_decode(segment).unwrap_or_default();
        // Frontends from before the token moved to the body still call these routes during a deploy.
        is_token_segment = decoded == "student-number-verifications";
    }
    redacted
}

pub struct RequestSpan;

impl<S, B> Transform<S, ServiceRequest> for RequestSpan
where
    S: Service<ServiceRequest, Response = ServiceResponse<B>, Error = Error>,
    S::Future: 'static,
    B: 'static,
{
    type Response = ServiceResponse<B>;
    type Error = Error;
    type InitError = ();
    type Transform = RequestSpanMiddleware<S>;
    type Future = Ready<Result<Self::Transform, Self::InitError>>;

    fn new_transform(&self, service: S) -> Self::Future {
        ready(Ok(RequestSpanMiddleware { service }))
    }
}

/// Wraps HTTP requests into tokio tracing spans, helps with debugging.
pub struct RequestSpanMiddleware<S> {
    service: S,
}

impl<S, B> Service<ServiceRequest> for RequestSpanMiddleware<S>
where
    S: Service<ServiceRequest, Response = ServiceResponse<B>, Error = Error>,
    S::Future: 'static,
    B: 'static,
{
    type Response = ServiceResponse<B>;
    type Error = Error;
    type Future = LocalBoxFuture<'static, Result<Self::Response, Self::Error>>;

    forward_ready!(service);

    fn call(&self, req: ServiceRequest) -> Self::Future {
        let request_id = Uuid::new_v4();
        let request_id_string = request_id.to_string();
        let request_span = tracing::info_span!("http_request", request_id = &request_id_string,);
        request_span.in_scope(|| {
            // Logging request start along with relevant information so that we can associate later log messages with the request context though the request id.
            info!(
                method =?req.method(),
                path=?redacted_path(req.path()),
                ip=?client_ip(&req.connection_info()),
                "Start handling request.",
            );
        });

        // insert the generated id as an extension so that handlers can extract it if needed
        req.extensions_mut().insert(RequestId(request_id));

        let fut = self.service.call(req).instrument(request_span);

        Box::pin(async move {
            let mut res = fut.await?;
            let headers = res.headers_mut();
            headers.insert(
                HeaderName::from_static("request-id"),
                HeaderValue::from_str(&request_id_string)?,
            );
            Ok(res)
        })
    }
}

#[cfg(test)]
mod tests {
    use actix_web::test::{TestRequest, call_service, init_service};
    use actix_web::{App, HttpResponse, web};

    use super::*;

    #[test]
    fn only_the_tokens_in_a_path_are_masked() {
        for (path, expected) in [
            (
                "/api/v0/x/student-number-verifications/s3cr3t/claim",
                "/api/v0/x/student-number-verifications/{token}/claim",
            ),
            (
                "/api/v0/lti/platform/jwks.json",
                "/api/v0/lti/platform/jwks.json",
            ),
            (
                "/api/v0/x/student%2Dnumber-verification%73/s3cr3t/claim",
                "/api/v0/x/student%2Dnumber-verification%73/{token}/claim",
            ),
            (
                "/api/v0/x/student-number-verifications//s3cr3t",
                "/api/v0/x/student-number-verifications//{token}",
            ),
            ("/a%FF/%61//b/", "/a%FF/%61//b/"),
        ] {
            assert_eq!(redacted_path(path), expected);
        }
    }

    /// The router's side of the forms above, on routes shaped like the ones with a token.
    #[actix_web::test]
    async fn the_router_decodes_segments_once_and_keeps_empty_ones() {
        let app = init_service(
            App::new().route("/student-number-verifications/{token}", web::get().to(ok)),
        )
        .await;
        for (path, is_routed) in [
            ("/student%2Dnumber-verification%73/s3cr3t", true),
            ("/student-number-verifications//s3cr3t", false),
        ] {
            let request = TestRequest::get().uri(path).to_request();
            let status = call_service(&app, request).await.status();
            assert_eq!(status.is_success(), is_routed, "{path}");
        }
    }

    async fn ok() -> HttpResponse {
        HttpResponse::Ok().finish()
    }
}
