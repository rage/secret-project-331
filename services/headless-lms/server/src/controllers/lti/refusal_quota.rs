//! Limits how many signed-out refusals one client address can add to the launch log.

use std::time::Duration;

use actix_web::http::{
    StatusCode,
    header::{HeaderValue, RETRY_AFTER},
};
use headless_lms_lti::LtiErrorCode;

use crate::controllers::lti::html;
use crate::controllers::lti::page_texts::PageTexts;
use crate::domain::rate_limit_middleware_builder::{
    EndpointLimiters, RateLimitConfig, request_client_ip,
};
use crate::prelude::*;

/// Keep one in a static per LTI role, so that refusals in one do not lock a learner out of the
/// other. The counts are each server process's own.
pub fn signed_out_quota(per_hour: u64) -> EndpointLimiters {
    EndpointLimiters::from_config(&RateLimitConfig {
        per_hour: Some(per_hour),
        ..Default::default()
    })
}

/// The client's address, or one key shared by all requests that have none.
pub fn client_key(request: &HttpRequest) -> String {
    request_client_ip(request)
        .or_else(|| Some(request.peer_addr()?.ip()))
        .map_or_else(|| "unknown".to_string(), |ip| ip.to_string())
}

/// The error page for a request over the quota, which is not logged and so has no reference id.
pub fn too_many_requests(
    texts: &PageTexts,
    code: LtiErrorCode,
    retry_after: Duration,
) -> HttpResponse {
    let mut response = html::error_page(texts, code, None);
    *response.status_mut() = StatusCode::TOO_MANY_REQUESTS;
    response
        .headers_mut()
        .insert(RETRY_AFTER, HeaderValue::from(retry_after.as_secs().max(1)));
    response
}

#[cfg(test)]
mod tests {
    use actix_web::http::header::X_FORWARDED_FOR;
    use actix_web::test;

    use super::*;
    use crate::controllers::lti::page_texts;

    #[actix_web::test]
    async fn requests_without_an_address_share_one_key() {
        let without_address = test::TestRequest::get().to_http_request();
        assert_eq!(client_key(&without_address), "unknown");
        let behind_proxy = test::TestRequest::get()
            .insert_header((X_FORWARDED_FOR, "6.6.6.6, 192.0.2.7"))
            .to_http_request();
        assert_eq!(client_key(&behind_proxy), "192.0.2.7");
    }

    #[actix_web::test]
    async fn quotas_count_apart_and_say_when_to_retry() {
        let (one, other) = (signed_out_quota(1), signed_out_quota(1));
        let key = || "192.0.2.7".to_string();
        assert!(one.check_key(key()).is_ok());
        let retry_after = one.check_key(key()).unwrap_err();
        assert!(other.check_key(key()).is_ok());

        let response = too_many_requests(
            &page_texts::ENGLISH,
            LtiErrorCode::StateMissing,
            retry_after,
        );
        assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
        let seconds: u64 = response
            .headers()
            .get(RETRY_AFTER)
            .unwrap()
            .to_str()
            .unwrap()
            .parse()
            .unwrap();
        assert!((1..=3600).contains(&seconds));
    }
}
