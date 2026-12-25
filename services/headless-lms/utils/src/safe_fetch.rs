//! Requests to URLs that someone outside this deployment chose. Resolves the host once, refuses
//! non-public addresses, pins the connection to the checked ones and follows no redirects.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::time::Duration;

use headless_lms_base::config::LtiConfiguration;
use reqwest::dns::{Name, Resolve, Resolving};
use reqwest::header::HeaderMap;
use reqwest::{Client, Response, StatusCode};
use secrecy::{ExposeSecret, SecretString};
use serde::de::DeserializeOwned;
use url::Url;

use crate::error::util_error::missing_util_error;
use crate::http::base_client_builder;
use crate::prelude::*;

/// Deadline of the name lookup, and again of a [`get_json`] exchange.
pub const FETCH_TIMEOUT: Duration = Duration::from_secs(5);
/// Default deadline of a [`client_for`] request; a per-request timeout takes precedence.
const CLIENT_TIMEOUT: Duration = Duration::from_secs(30);

/// Which hosts may be contacted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AllowedTargets {
    PublicHttps,
    /// Also plain HTTP and private addresses. Only for `TEST_MODE`.
    AlsoLocal,
}

impl AllowedTargets {
    /// What LTI registrations may point at; local targets need `TEST_MODE`.
    pub fn for_lti(config: &LtiConfiguration) -> Self {
        if config.allow_local_targets {
            Self::AlsoLocal
        } else {
            Self::PublicHttps
        }
    }
}

/// A client pinned to `url`'s host at the addresses that were checked. For requests that
/// [`get_json`] and [`post`] do not cover. Build a new one for every URL the other side supplies,
/// next-page links included: other host names fail, but an IP address in a URL is not checked again.
pub async fn client_for(url: &Url, targets: AllowedTargets) -> UtilResult<Client> {
    match (url.scheme(), targets) {
        ("https", _) | ("http", AllowedTargets::AlsoLocal) => {}
        (scheme, _) => {
            return Err(util_err!(
                Other,
                format!("the URL scheme {scheme} is not allowed")
            ));
        }
    }
    let host = url.host_str().ok_or_else(missing_util_error(
        UtilErrorType::Other,
        "the URL has no host",
    ))?;
    let port = url.port_or_known_default().unwrap_or(443);
    let addresses: Vec<SocketAddr> =
        tokio::time::timeout(FETCH_TIMEOUT, tokio::net::lookup_host((host, port)))
            .await
            .map_err(|_| util_err!(Other, "resolving the host timed out".to_string()))?
            .map_err(|err| util_err!(Other, format!("resolving the host failed: {err}"), err))?
            .collect();
    check_addresses(&addresses, targets)?;

    base_client_builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(CLIENT_TIMEOUT)
        .https_only(targets == AllowedTargets::PublicHttps)
        .dns_resolver(RefuseOtherHosts)
        .resolve_to_addrs(host, &addresses)
        .build()
        .map_err(|err| {
            util_err!(
                ReqwestError,
                format!("building the HTTP client failed: {err}"),
                err
            )
        })
}

/// GETs a JSON document of at most `limit` bytes.
pub async fn get_json<T: DeserializeOwned>(
    url: &Url,
    limit: usize,
    targets: AllowedTargets,
) -> UtilResult<T> {
    let mut response = client_for(url, targets)
        .await?
        .get(url.clone())
        .timeout(FETCH_TIMEOUT)
        .header(reqwest::header::ACCEPT, "application/json")
        .send()
        .await
        .map_err(|err| {
            util_err!(
                ReqwestError,
                format!("fetching the document failed: {err}"),
                err
            )
        })?;
    if !response.status().is_success() {
        return Err(util_err!(
            Other,
            format!("the document responded with {}", response.status())
        ));
    }
    let (body, is_truncated) = read_up_to(&mut response, limit).await?;
    if is_truncated {
        return Err(util_err!(Other, "the document is too large".to_string()));
    }
    serde_json::from_slice(&body).map_err(|err| {
        util_err!(
            DeserializationError,
            format!("the document is not valid: {err}"),
            err
        )
    })
}

/// What [`post`] sends.
pub struct PostRequest<'a> {
    pub content_type: &'a str,
    pub accept: &'a str,
    pub bearer_token: Option<&'a SecretString>,
    pub body: Vec<u8>,
    /// For the whole exchange, after the name lookup.
    pub timeout: Duration,
}

/// Any answer to a [`post`], error statuses and unfollowed redirects included.
#[derive(Debug)]
pub struct PostResponse {
    pub status: StatusCode,
    pub headers: HeaderMap,
    /// At most the limit given to [`post`].
    pub body: Vec<u8>,
    /// Whether the body was longer and has been cut.
    pub is_truncated: bool,
}

/// POSTs to a URL the other side supplied and reads at most `limit` bytes of the answer. Errors only
/// if the URL may not be contacted or no whole answer came.
pub async fn post(
    url: &Url,
    request: PostRequest<'_>,
    limit: usize,
    targets: AllowedTargets,
) -> UtilResult<PostResponse> {
    let mut builder = client_for(url, targets)
        .await?
        .post(url.clone())
        .timeout(request.timeout)
        .header(reqwest::header::ACCEPT, request.accept)
        .header(reqwest::header::CONTENT_TYPE, request.content_type)
        .body(request.body);
    if let Some(token) = request.bearer_token {
        builder = builder.bearer_auth(token.expose_secret());
    }
    let mut response = builder.send().await.map_err(|err| {
        util_err!(
            ReqwestError,
            format!("sending the request failed: {err}"),
            err
        )
    })?;
    let (body, is_truncated) = read_up_to(&mut response, limit).await?;
    Ok(PostResponse {
        status: response.status(),
        headers: std::mem::take(response.headers_mut()),
        body,
        is_truncated,
    })
}

/// The first `limit` bytes of the body, and whether there were more.
async fn read_up_to(response: &mut Response, limit: usize) -> UtilResult<(Vec<u8>, bool)> {
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|err| {
        util_err!(
            ReqwestError,
            format!("reading the document failed: {err}"),
            err
        )
    })? {
        body.extend_from_slice(&chunk);
        if body.len() > limit {
            body.truncate(limit);
            return Ok((body, true));
        }
    }
    Ok((body, false))
}

/// Refuses the host if any of its addresses is off limits, since any of them could be connected to.
fn check_addresses(addresses: &[SocketAddr], targets: AllowedTargets) -> UtilResult<()> {
    if addresses.is_empty() {
        return Err(util_err!(Other, "the host has no addresses".to_string()));
    }
    if targets == AllowedTargets::PublicHttps
        && let Some(address) = addresses.iter().find(|a| !is_public_address(a.ip()))
    {
        return Err(util_err!(
            Other,
            format!("the host resolves to a non-public address {}", address.ip())
        ));
    }
    Ok(())
}

/// Answers for every host name but the pinned one.
struct RefuseOtherHosts;

impl Resolve for RefuseOtherHosts {
    fn resolve(&self, name: Name) -> Resolving {
        let message = format!("this client may not contact {}", name.as_str());
        Box::pin(std::future::ready(Err(message.into())))
    }
}

/// Whether the address is reachable on the public internet, not loopback, private or reserved.
pub fn is_public_address(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => is_public_ipv4(ip),
        IpAddr::V6(ip) => match ip.to_ipv4() {
            Some(embedded) => is_public_ipv4(embedded),
            None => is_public_ipv6(ip),
        },
    }
}

fn is_public_ipv4(ip: Ipv4Addr) -> bool {
    let [a, b, ..] = ip.octets();
    !(ip.is_private()
        || ip.is_loopback()
        || ip.is_link_local()
        || ip.is_broadcast()
        || ip.is_documentation()
        || ip.is_unspecified()
        || ip.is_multicast()
        || a == 0
        || (a == 100 && (64..128).contains(&b))
        || (a == 192 && b == 0)
        || (a == 198 && (18..20).contains(&b))
        || a >= 240)
}

fn is_public_ipv6(ip: Ipv6Addr) -> bool {
    let [first, second, ..] = ip.segments();
    !(ip.is_loopback()
        || ip.is_unspecified()
        || ip.is_multicast()
        || (first & 0xfe00) == 0xfc00
        || (first & 0xffc0) == 0xfe80
        || first == 0x2001 && second == 0x0db8
        // 6to4 and Teredo tunnel to IPv4 addresses that may be private.
        || first == 0x2002
        || first == 0x2001 && second == 0
        || first == 0x0064 && second == 0xff9b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn url(url: &str) -> Url {
        Url::parse(url).unwrap()
    }

    #[test]
    fn only_public_addresses_are_public() {
        for ip in ["8.8.8.8", "193.166.3.2", "2001:4860:4860::8888"] {
            assert!(is_public_address(ip.parse().unwrap()), "{ip}");
        }
        for ip in [
            "0.0.0.0",
            "10.0.0.1",
            "100.64.0.1",
            "127.0.0.1",
            "169.254.169.254",
            "172.16.0.1",
            "192.168.1.1",
            "255.255.255.255",
            "::",
            "::1",
            "::ffff:10.0.0.1",
            "64:ff9b::a00:1",
            "2002:a00:1::",
            "fc00::1",
            "fe80::1",
        ] {
            assert!(!is_public_address(ip.parse().unwrap()), "{ip}");
        }
    }

    #[test]
    fn one_private_address_refuses_the_host() {
        let addresses = [
            "8.8.8.8:443".parse().unwrap(),
            "10.0.0.1:443".parse().unwrap(),
        ];
        assert!(check_addresses(&addresses[..1], AllowedTargets::PublicHttps).is_ok());
        assert!(check_addresses(&addresses, AllowedTargets::PublicHttps).is_err());
        assert!(check_addresses(&addresses, AllowedTargets::AlsoLocal).is_ok());
        assert!(check_addresses(&[], AllowedTargets::AlsoLocal).is_err());
    }

    #[tokio::test]
    async fn private_hosts_and_plain_http_need_the_local_switch() {
        for target in [
            "https://127.0.0.1/",
            "https://localhost/",
            "https://169.254.169.254/latest",
            "http://8.8.8.8/",
        ] {
            let target = url(target);
            assert!(
                client_for(&target, AllowedTargets::PublicHttps)
                    .await
                    .is_err(),
                "{target}"
            );
            assert!(
                client_for(&target, AllowedTargets::AlsoLocal).await.is_ok(),
                "{target}"
            );
        }
        for target in ["ftp://8.8.8.8/", "file:///etc/passwd"] {
            assert!(
                client_for(&url(target), AllowedTargets::AlsoLocal)
                    .await
                    .is_err(),
                "{target}"
            );
        }
    }

    #[test]
    fn lti_reaches_local_targets_only_when_configured() {
        let mut config = LtiConfiguration::mock_conf();
        assert_eq!(AllowedTargets::for_lti(&config), AllowedTargets::AlsoLocal);
        config.allow_local_targets = false;
        assert_eq!(
            AllowedTargets::for_lti(&config),
            AllowedTargets::PublicHttps
        );
    }

    #[tokio::test]
    async fn json_is_fetched_up_to_the_limit() {
        let mut server = mockito::Server::new_async().await;
        let body = json!({ "keys": [] }).to_string();
        server
            .mock("GET", "/ok")
            .match_header("accept", "application/json")
            .match_header(
                "user-agent",
                mockito::Matcher::Regex("^moocfi/".to_string()),
            )
            .with_body(&body)
            .create_async()
            .await;
        let target = url(&format!("{}/ok", server.url()));
        let fetch = |limit, targets| get_json::<Value>(&target, limit, targets);

        let fetched = fetch(body.len(), AllowedTargets::AlsoLocal).await.unwrap();
        assert_eq!(fetched, json!({ "keys": [] }));
        assert!(
            fetch(body.len() - 1, AllowedTargets::AlsoLocal)
                .await
                .is_err()
        );
        assert!(
            fetch(body.len(), AllowedTargets::PublicHttps)
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn errors_redirects_and_other_formats_are_refused() {
        let mut server = mockito::Server::new_async().await;
        let landing = server
            .mock("GET", "/landing")
            .with_body("{}")
            .expect(0)
            .create_async()
            .await;
        server
            .mock("GET", "/redirect")
            .with_status(302)
            .with_header("location", "/landing")
            .create_async()
            .await;
        server
            .mock("GET", "/html")
            .with_body("<html>")
            .create_async()
            .await;
        for path in ["/redirect", "/html", "/missing"] {
            let target = url(&format!("{}{path}", server.url()));
            assert!(
                get_json::<Value>(&target, 1024, AllowedTargets::AlsoLocal)
                    .await
                    .is_err(),
                "{path}"
            );
        }
        landing.assert_async().await;
    }

    fn post_request(bearer_token: Option<&SecretString>) -> PostRequest<'_> {
        PostRequest {
            content_type: "application/vnd.example+json",
            accept: "application/json",
            bearer_token,
            body: b"{}".to_vec(),
            timeout: FETCH_TIMEOUT,
        }
    }

    #[tokio::test]
    async fn a_post_returns_the_answer_up_to_the_limit() {
        let mut server = mockito::Server::new_async().await;
        server
            .mock("POST", "/ok")
            .match_header("accept", "application/json")
            .match_header("content-type", "application/vnd.example+json")
            .match_header("authorization", "Bearer token")
            .match_header(
                "user-agent",
                mockito::Matcher::Regex("^moocfi/".to_string()),
            )
            .match_body("{}")
            .with_status(429)
            .with_header("retry-after", "7")
            .with_body("answer")
            .create_async()
            .await;
        let target = url(&format!("{}/ok", server.url()));
        let token = SecretString::from("token");
        for (limit, body, is_truncated) in [(6, "answer", false), (5, "answe", true)] {
            let request = post_request(Some(&token));
            let response = post(&target, request, limit, AllowedTargets::AlsoLocal)
                .await
                .unwrap();
            assert_eq!(response.status, StatusCode::TOO_MANY_REQUESTS);
            assert_eq!(response.headers.get("retry-after").unwrap(), "7");
            assert_eq!(response.body, body.as_bytes());
            assert_eq!(response.is_truncated, is_truncated);
        }
    }

    #[tokio::test]
    async fn a_post_follows_no_redirect_and_needs_the_local_switch() {
        let mut server = mockito::Server::new_async().await;
        let landing = server
            .mock("POST", "/landing")
            .expect(0)
            .create_async()
            .await;
        let redirect = server
            .mock("POST", "/redirect")
            .with_status(307)
            .with_header("location", "/landing")
            .expect(1)
            .create_async()
            .await;
        let target = url(&format!("{}/redirect", server.url()));
        let send = |targets| post(&target, post_request(None), 1024, targets);
        assert!(send(AllowedTargets::PublicHttps).await.is_err());
        let response = send(AllowedTargets::AlsoLocal).await.unwrap();
        assert_eq!(response.status, StatusCode::TEMPORARY_REDIRECT);
        redirect.assert_async().await;
        landing.assert_async().await;

        for target in ["https://127.0.0.1/", "https://169.254.169.254/latest"] {
            assert!(
                post(
                    &url(target),
                    post_request(None),
                    1024,
                    AllowedTargets::PublicHttps
                )
                .await
                .is_err(),
                "{target}"
            );
        }
    }

    #[tokio::test]
    async fn the_client_reaches_no_other_host_name() {
        let server = mockito::Server::new_async().await;
        let client = client_for(&url(&server.url()), AllowedTargets::AlsoLocal)
            .await
            .unwrap();
        let other = server.url().replace("127.0.0.1", "localhost");
        assert!(client.get(other).send().await.unwrap_err().is_connect());
        assert!(client.get(server.url()).send().await.is_ok());
    }
}
