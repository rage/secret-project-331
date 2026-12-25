//! Checks on demand that a tool's login URL and key set answer.
//!
//! Proves only that the addresses answer, not that a launch works. Nothing is stored.

use headless_lms_models::lti::lti_tool_registrations::LtiToolRegistration;
use headless_lms_utils::safe_fetch::{AllowedTargets, FETCH_TIMEOUT, client_for};
use jsonwebtoken::jwk::JwkSet;
use reqwest::Response;
use serde::Serialize;
use url::Url;
use utoipa::ToSchema;

const MAX_KEY_SET_BYTES: usize = 64 * 1024;

/// What a check found. Never says the addresses, which may hold a password.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct LtiToolCheck {
    pub login_url: LtiEndpointCheck,
    /// `None` if launches do not use the key set: a pasted key wins over it.
    pub key_set: Option<LtiEndpointCheck>,
}

/// How one address of a tool answered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(tag = "result", rename_all = "snake_case")]
pub enum LtiEndpointCheck {
    Working,
    /// The host does not resolve, or this server may not contact it.
    UnusableAddress,
    NoAnswer,
    HttpStatus {
        status: u16,
    },
    TooLarge,
    NotAKeySet,
    NoKeys,
}

/// Contacts the tool. Takes up to [`FETCH_TIMEOUT`].
pub async fn check_tool(tool: &LtiToolRegistration, targets: AllowedTargets) -> LtiToolCheck {
    let key_set_url = match tool.public_key_pem {
        Some(_) => None,
        None => tool.jwks_url.as_deref(),
    };
    let (login_url, key_set) = tokio::join!(try_login_url(&tool.login_url, targets), async {
        Some(try_key_set(key_set_url?, targets).await)
    });
    let found =
        |result: Result<(), LtiEndpointCheck>| result.err().unwrap_or(LtiEndpointCheck::Working);
    LtiToolCheck {
        login_url: found(login_url),
        key_set: key_set.map(found),
    }
}

async fn get(url: &str, targets: AllowedTargets) -> Result<Response, LtiEndpointCheck> {
    let url = Url::parse(url).map_err(|_| LtiEndpointCheck::UnusableAddress)?;
    let client = client_for(&url, targets)
        .await
        .map_err(|_| LtiEndpointCheck::UnusableAddress)?;
    client
        .get(url)
        .timeout(FETCH_TIMEOUT)
        .send()
        .await
        .map_err(|_| LtiEndpointCheck::NoAnswer)
}

/// Tools rightly refuse a login without parameters, some with a 404, so nearly every answer means
/// that it works.
async fn try_login_url(url: &str, targets: AllowedTargets) -> Result<(), LtiEndpointCheck> {
    match get(url, targets).await?.status().as_u16() {
        status @ (410 | 502 | 503 | 504) => Err(LtiEndpointCheck::HttpStatus { status }),
        _ => Ok(()),
    }
}

/// Reads the answer itself, because the errors of `get_json` tell a status only by their text.
async fn try_key_set(url: &str, targets: AllowedTargets) -> Result<(), LtiEndpointCheck> {
    let mut response = get(url, targets).await?;
    if !response.status().is_success() {
        return Err(LtiEndpointCheck::HttpStatus {
            status: response.status().as_u16(),
        });
    }
    let mut body = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| LtiEndpointCheck::NoAnswer)?
    {
        if body.len() + chunk.len() > MAX_KEY_SET_BYTES {
            return Err(LtiEndpointCheck::TooLarge);
        }
        body.extend_from_slice(&chunk);
    }
    let key_set: JwkSet =
        serde_json::from_slice(&body).map_err(|_| LtiEndpointCheck::NotAKeySet)?;
    if key_set.keys.is_empty() {
        return Err(LtiEndpointCheck::NoKeys);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use headless_lms_base::config::LtiConfiguration;
    use mockito::ServerGuard;

    use super::*;
    use crate::keys::LtiSigner;

    const LOCAL: AllowedTargets = AllowedTargets::AlsoLocal;

    async fn answer(server: &mut ServerGuard, path: &str, status: usize, body: &str) -> String {
        server
            .mock("GET", path)
            .with_status(status)
            .with_header("location", "http://127.0.0.1:1/")
            .with_body(body)
            .create_async()
            .await;
        format!("{}{path}", server.url())
    }

    fn valid_key_set() -> String {
        let signer = LtiSigner::from_config(&LtiConfiguration::mock_conf()).unwrap();
        serde_json::to_string(&signer.public_keys()).unwrap()
    }

    #[tokio::test]
    async fn a_login_url_works_unless_nothing_is_there() {
        let mut server = mockito::Server::new_async().await;
        for (status, is_working) in [
            (200, true),
            (302, true),
            (400, true),
            (401, true),
            (500, true),
            (404, true),
            (410, false),
            (502, false),
            (503, false),
            (504, false),
        ] {
            let url = answer(&mut server, &format!("/{status}"), status, "").await;
            let failure = LtiEndpointCheck::HttpStatus {
                status: u16::try_from(status).unwrap(),
            };
            let expected = if is_working { Ok(()) } else { Err(failure) };
            assert_eq!(try_login_url(&url, LOCAL).await, expected, "{status}");
        }
    }

    #[tokio::test]
    async fn a_key_set_must_hold_a_key() {
        let mut server = mockito::Server::new_async().await;
        let large = " ".repeat(MAX_KEY_SET_BYTES + 1);
        for (path, status, body, expected) in [
            ("/ok", 200, valid_key_set().as_str(), Ok(())),
            (
                "/status",
                500,
                "",
                Err(LtiEndpointCheck::HttpStatus { status: 500 }),
            ),
            // Followed, it would say that nothing answers.
            (
                "/redirect",
                302,
                "",
                Err(LtiEndpointCheck::HttpStatus { status: 302 }),
            ),
            ("/html", 200, "<html>", Err(LtiEndpointCheck::NotAKeySet)),
            (
                "/none",
                200,
                r#"{"keys":[]}"#,
                Err(LtiEndpointCheck::NoKeys),
            ),
            ("/large", 200, &large, Err(LtiEndpointCheck::TooLarge)),
        ] {
            let url = answer(&mut server, path, status, body).await;
            assert_eq!(try_key_set(&url, LOCAL).await, expected, "{path}");
        }
    }

    #[tokio::test]
    async fn an_address_that_may_not_be_contacted_is_refused() {
        let mut server = mockito::Server::new_async().await;
        let mock = server.mock("GET", "/").expect(0).create_async().await;
        let local = server.url();
        for url in [
            local.as_str(),
            &local.replace("http:", "https:"),
            "file:///etc/passwd",
            "no url",
        ] {
            let refused = Err(LtiEndpointCheck::UnusableAddress);
            let public = AllowedTargets::PublicHttps;
            assert_eq!(try_login_url(url, public).await, refused, "{url}");
            assert_eq!(try_key_set(url, public).await, refused, "{url}");
        }
        mock.assert_async().await;
        let closed = "http://127.0.0.1:1/";
        let no_answer = Err(LtiEndpointCheck::NoAnswer);
        assert_eq!(try_login_url(closed, LOCAL).await, no_answer);
        assert_eq!(try_key_set(closed, LOCAL).await, no_answer);
    }
}
