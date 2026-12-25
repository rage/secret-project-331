//! Which site a request comes from, by the headers that browsers set themselves.

use actix_web::HttpRequest;
use headless_lms_base::config::ApplicationConfiguration;

/// The browser's word on where the request comes from. `None` from older browsers and other clients, which
/// can also send anything.
pub fn sec_fetch_site(request: &HttpRequest) -> Option<&str> {
    request
        .headers()
        .get("Sec-Fetch-Site")
        .and_then(|value| value.to_str().ok())
}

/// From a page of ours. Browsers without Fetch Metadata, such as Safari before 16.4, still send
/// `Origin` on a POST.
pub fn is_same_origin(request: &HttpRequest, app_conf: &ApplicationConfiguration) -> bool {
    match sec_fetch_site(request) {
        Some(site) => site == "same-origin",
        None => request
            .headers()
            .get("Origin")
            .and_then(|value| value.to_str().ok())
            .is_some_and(|origin| {
                url::Url::parse(&app_conf.base_url)
                    .is_ok_and(|base_url| base_url.origin().ascii_serialization() == origin)
            }),
    }
}
