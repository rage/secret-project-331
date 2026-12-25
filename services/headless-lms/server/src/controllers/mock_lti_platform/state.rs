//! What the mock remembers, and the checks its service endpoints share.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use actix_web::http::{StatusCode, header};
use headless_lms_lti::protocol::ags::LineItem;
use once_cell::sync::Lazy;

use super::auth::LaunchParameters;
use crate::domain::authentication::authorization_credential;
use crate::prelude::*;

static STATE: Lazy<Mutex<MockPlatformState>> = Lazy::new(Default::default);

/// Everything the mock remembers, for all tests that run at the same time.
#[derive(Default)]
pub struct MockPlatformState {
    pub sessions: HashMap<String, Session>,
    /// Launches waiting for the tool's authorization request, by `lti_message_hint`.
    pub launches: HashMap<String, LaunchParameters>,
    pub access_tokens: HashMap<String, AccessToken>,
    pub used_jtis: HashSet<String>,
}

impl MockPlatformState {
    /// The session of one test, made on first use.
    pub fn session(&mut self, id: &str) -> &mut Session {
        self.sessions.entry(id.to_string()).or_default()
    }
}

/// What one test sets and reads.
#[derive(Default)]
pub struct Session {
    /// By the id in their URL.
    pub line_items: BTreeMap<u32, LineItem>,
    pub score_requests: Vec<RecordedScoreRequest>,
    pub last_launch: Option<SentLaunch>,
    /// The verified claims, oldest first.
    pub deep_linking_responses: Vec<serde_json::Value>,
    pub faults: HashMap<Service, ServiceFault>,
}

/// What an issued access token allows, and until when.
pub struct AccessToken {
    pub scopes: Vec<String>,
    pub expires_at: DateTime<Utc>,
}

/// One score POST and how the mock answered it.
#[derive(Clone, Serialize, Deserialize)]
pub struct RecordedScoreRequest {
    pub received_at: DateTime<Utc>,
    /// The URL of the line item.
    pub line_item: String,
    pub resource_link_id: Option<String>,
    /// The body as received; `null` if it is not JSON.
    pub score: serde_json::Value,
    pub status: u16,
}

/// The form that `auth` last returned.
#[derive(Clone, Serialize, Deserialize)]
pub struct SentLaunch {
    pub client_id: String,
    pub redirect_uri: String,
    pub id_token: String,
    pub state: String,
}

/// A service that can be told to misbehave.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Service {
    LineItems,
    Scores,
}

/// How a service misbehaves. Without a `status` it still answers normally, after the delay.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ServiceFault {
    /// Such as 401, 429 or 500.
    pub status: Option<u16>,
    /// Sent as `Retry-After` with the status.
    pub retry_after_seconds: Option<u32>,
    pub delay_ms: Option<u64>,
    /// How many requests it affects; every one if absent.
    pub times: Option<u32>,
}

impl ServiceFault {
    /// Uses up one of `times`. A fault that has none left does nothing.
    pub fn take(&mut self) -> Self {
        match &mut self.times {
            Some(0) => return Self::default(),
            Some(times) => *times -= 1,
            None => {}
        }
        self.clone()
    }

    /// Waits, then returns the answer that replaces the normal one, if any.
    pub async fn apply(self) -> Option<HttpResponse> {
        if let Some(delay_ms) = self.delay_ms {
            tokio::time::sleep(Duration::from_millis(delay_ms)).await;
        }
        let status =
            StatusCode::from_u16(self.status?).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
        let mut response = HttpResponse::build(status);
        if let Some(seconds) = self.retry_after_seconds {
            response.insert_header((header::RETRY_AFTER, seconds.to_string()));
        }
        Some(response.body("A test asked for this failure"))
    }
}

/// Never hold it across an await.
pub fn state() -> MutexGuard<'static, MockPlatformState> {
    // A test that panicked mid-update leaves nothing half-written worth refusing over.
    STATE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Checks the bearer token and applies the session's fault. Returns the answer to a request that
/// goes no further. Any one of `scopes` is enough.
pub async fn refuse_service_request(
    request: &HttpRequest,
    session: &str,
    service: Service,
    scopes: &[&str],
) -> Option<HttpResponse> {
    let fault = {
        let mut state = state();
        let token = authorization_credential(request, "Bearer")
            .and_then(|token| state.access_tokens.get(token))
            .filter(|token| token.expires_at > Utc::now());
        let Some(token) = token else {
            return Some(HttpResponse::Unauthorized().body("Unknown or expired access token"));
        };
        if !token.scopes.iter().any(|s| scopes.contains(&s.as_str())) {
            return Some(HttpResponse::Forbidden().body("The access token lacks the scope"));
        }
        state
            .session(session)
            .faults
            .get_mut(&service)
            .map(ServiceFault::take)
            .unwrap_or_default()
    };
    fault.apply().await
}

/// Whether the request's `Content-Type` is `expected`, parameters aside.
pub fn has_media_type(request: &HttpRequest, expected: &str) -> bool {
    request
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(';').next())
        .is_some_and(|value| value.trim().eq_ignore_ascii_case(expected))
}
