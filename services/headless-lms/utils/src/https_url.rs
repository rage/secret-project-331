//! Checks for URLs that may load only from known providers.

use url::Url;

/// Whether `url` is `https:` on one of `domains` or their subdomains. `domains` are bare host
/// names such as `vimeo.com`; a look-alike such as `evilvimeo.com` does not match.
pub fn is_https_url_on_domains(url: &Url, domains: &[&str]) -> bool {
    let host = url.host_str().unwrap_or_default();
    url.scheme() == "https"
        && domains.iter().any(|domain| {
            host == *domain
                || host
                    .strip_suffix(domain)
                    .is_some_and(|subdomain| subdomain.ends_with('.'))
        })
}
