//! Sisu's public catalog API, Kori: anonymous GETs of course units, assessment items, realisations,
//! open university products, persons and organisations.
//!
//! These are the unversioned endpoints Sisu's own frontend uses, so they can change without notice:
//! documents come back as JSON values, and the typed model lives in models, where a document that
//! does not parse is a "could not check" rather than a crash.

use std::sync::Arc;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use headless_lms_base::config::bool_env_false_by_default;
use reqwest::StatusCode;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use url::Url;
use utoipa::ToSchema;

use crate::error::util_error::SisuErrorVariant;
use crate::prelude::*;
use crate::url_encoding::percent_encode_component;

const TIMEOUT: Duration = Duration::from_secs(60);
const KORI_URL: &str = "https://sisu.helsinki.fi/kori/api/";
/// Sisu's course unit search pages its results; a truncated answer could hide the exact match.
const SEARCH_LIMIT: usize = 100;

/// A Kori endpoint we call.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, sqlx::Type, ToSchema)]
#[sqlx(type_name = "sisu_endpoint", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum KoriEndpoint {
    CourseUnitSearch,
    CourseUnitsByGroup,
    CourseUnitsByAssessmentItem,
    CourseUnit,
    AssessmentItems,
    CourseUnitRealisations,
    RealisationsByAssessmentItem,
    OpenUniversityProducts,
    Person,
    Organisation,
}

/// What made a Kori call. Only [`SisuCaller::Background`] counts toward the daily cap.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, sqlx::Type, ToSchema)]
#[sqlx(type_name = "sisu_caller", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum SisuCaller {
    /// The `sisu-catalog` phase.
    Background,
    /// A read-through miss from the course description generator.
    CourseDescriptions,
    /// A read-through miss from the chatbot's course contacts tool.
    Chatbot,
}

/// One finished Kori call, for the call log.
#[derive(Debug, Clone)]
pub struct KoriCall {
    pub endpoint: KoriEndpoint,
    pub caller: SisuCaller,
    pub http_status: Option<u16>,
    pub duration: Duration,
    pub succeeded: bool,
    pub error_message: Option<String>,
    pub started_at: DateTime<Utc>,
}

/// Persists one `sisu_api_calls` row per call. A trait because the table is in the models crate,
/// which depends on this one. Recording must not fail the call, so it returns nothing.
#[async_trait]
pub trait SisuCallLog: Send + Sync {
    async fn record(&self, call: KoriCall);
}

pub struct NoSisuCallLog;

/// Holds calls until [`Self::take`], for a caller that has a connection but no pool to give the
/// log.
#[derive(Default)]
pub struct BufferedSisuCallLog {
    calls: std::sync::Mutex<Vec<KoriCall>>,
}

impl BufferedSisuCallLog {
    /// The calls recorded since the last take.
    pub fn take(&self) -> Vec<KoriCall> {
        std::mem::take(
            &mut *self
                .calls
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()),
        )
    }
}

#[async_trait]
impl SisuCallLog for BufferedSisuCallLog {
    async fn record(&self, call: KoriCall) {
        self.calls
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push(call);
    }
}

#[async_trait]
impl SisuCallLog for NoSisuCallLog {
    async fn record(&self, _call: KoriCall) {}
}

/// How a Kori call failed; what a caller decides by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KoriErrorVariant {
    /// The kill switch is on: no call was made.
    Disabled,
    /// Kori asked us to slow down (429) or is unavailable (503). Stop calling for a while.
    BackOff,
    /// Another non-success status.
    Status,
    /// The request or the connection failed.
    Transport,
    /// Kori answered with something we could not read.
    Body,
}

/// A Kori call that got no usable answer. The message and the source are for the logs.
#[derive(Debug)]
pub struct KoriError {
    pub variant: KoriErrorVariant,
    pub http_status: Option<u16>,
    /// Kori's `Retry-After`, on a [`KoriErrorVariant::BackOff`].
    pub retry_after: Option<Duration>,
    error: UtilError,
}

impl KoriError {
    #[track_caller]
    fn new(
        variant: KoriErrorVariant,
        http_status: Option<u16>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            variant,
            http_status,
            retry_after: None,
            error: util_err!(
                SisuClientError(SisuErrorVariant::GenericSisuError),
                message.into()
            ),
        }
    }

    /// The error's text without the variant prefix `Display` adds.
    pub fn message(&self) -> &str {
        self.error.message()
    }
}

impl std::fmt::Display for KoriError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}: {}", self.variant, self.message())
    }
}

impl std::error::Error for KoriError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.error)
    }
}

pub type KoriResult<T> = Result<T, KoriError>;

/// The course unit search for one code, narrowed to exact code matches: `codeQuery` is a prefix
/// match, so TKT10002 also finds TKT100021.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CourseUnitSearch {
    /// Distinct, in Sisu's order.
    pub group_ids: Vec<String>,
    /// Sisu cut the result list short, so an exact match may be missing.
    pub truncated: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SearchResponse {
    #[serde(default)]
    search_results: Vec<SearchHit>,
    #[serde(default)]
    truncated: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SearchHit {
    code: Option<String>,
    group_id: Option<String>,
}

/// Anonymous Kori GETs, logged through [`SisuCallLog`] and stopped by the kill switch
/// (`SISU_CALLS_DISABLED`). Never adds cache-busting parameters: Funidata caches the list
/// endpoints for hours and we respect that. Pacing is the caller's.
#[derive(Clone)]
pub struct KoriClient {
    base_url: Url,
    user_agent: String,
    is_disabled: bool,
    request_timeout: Duration,
    log: Arc<dyn SisuCallLog>,
}

impl KoriClient {
    /// `app_base_url` is only used to reach the mock endpoints when `USE_MOCK_SISU_ENDPOINT` is set.
    pub fn new(app_base_url: &str, log: Arc<dyn SisuCallLog>) -> Self {
        let base_url = if bool_env_false_by_default("USE_MOCK_SISU_ENDPOINT") {
            Url::parse(app_base_url)
                .and_then(|url| url.join("/api/v0/mock-sisu/"))
                .unwrap_or_else(|_| Url::parse(KORI_URL).expect("Kori URL parses"))
        } else {
            Url::parse(KORI_URL).expect("Kori URL parses")
        };
        // Optional: a missing variable must not take the web server down with it.
        let contact = std::env::var("SISU_USER_AGENT_CONTACT")
            .ok()
            .map(|contact| contact.trim().to_string())
            .filter(|contact| !contact.is_empty());
        let user_agent = match contact {
            Some(contact) => format!("mooc.fi course platform ({contact})"),
            None => "mooc.fi course platform".to_string(),
        };
        Self {
            base_url,
            user_agent,
            is_disabled: bool_env_false_by_default("SISU_CALLS_DISABLED"),
            request_timeout: TIMEOUT,
            log,
        }
    }

    /// For a caller someone is waiting on.
    pub fn with_request_timeout(self, request_timeout: Duration) -> Self {
        Self {
            request_timeout,
            ..self
        }
    }

    /// The same client logging under another caller's name is just another `log`; this keeps the
    /// base URL and kill switch.
    pub fn with_log(&self, log: Arc<dyn SisuCallLog>) -> Self {
        Self {
            log,
            ..self.clone()
        }
    }

    pub fn is_disabled(&self) -> bool {
        self.is_disabled
    }

    pub async fn search_course_units(
        &self,
        caller: SisuCaller,
        course_code: &str,
    ) -> KoriResult<CourseUnitSearch> {
        let path = format!(
            "course-unit-search?codeQuery={}&validity=ALL&returnAllGroupVersions=true&limit={SEARCH_LIMIT}",
            percent_encode_component(course_code.trim())
        );
        let body = self
            .get(KoriEndpoint::CourseUnitSearch, caller, &path)
            .await?
            .unwrap_or(Value::Null);
        let response: SearchResponse = serde_json::from_value(body)
            .map_err(|error| KoriError::new(KoriErrorVariant::Body, None, error.to_string()))?;
        let mut group_ids: Vec<String> = Vec::new();
        for hit in response.search_results {
            let is_exact = hit
                .code
                .as_deref()
                .is_some_and(|code| code.trim().eq_ignore_ascii_case(course_code.trim()));
            if let (true, Some(group_id)) = (is_exact, hit.group_id)
                && !group_ids.contains(&group_id)
            {
                group_ids.push(group_id);
            }
        }
        Ok(CourseUnitSearch {
            group_ids,
            truncated: response.truncated,
        })
    }

    /// Every version of a course unit group, expired ones included.
    pub async fn course_units_by_group(
        &self,
        caller: SisuCaller,
        group_id: &str,
    ) -> KoriResult<Vec<Value>> {
        let path = format!(
            "course-units?groupId={}&includeExpired=true",
            percent_encode_component(group_id)
        );
        self.get_list(KoriEndpoint::CourseUnitsByGroup, caller, &path)
            .await
    }

    /// The course unit versions whose completion methods contain the assessment item.
    pub async fn course_units_by_assessment_item(
        &self,
        caller: SisuCaller,
        assessment_item_id: &str,
    ) -> KoriResult<Vec<Value>> {
        let path = format!(
            "course-units?assessmentItemId={}",
            percent_encode_component(assessment_item_id)
        );
        self.get_list(KoriEndpoint::CourseUnitsByAssessmentItem, caller, &path)
            .await
    }

    /// One course unit version; `None` when Sisu has no such id.
    pub async fn course_unit(&self, caller: SisuCaller, id: &str) -> KoriResult<Option<Value>> {
        let path = format!("course-units/v1/{}", percent_encode_component(id));
        self.get(KoriEndpoint::CourseUnit, caller, &path).await
    }

    /// Several assessment items in one call. `None` when any id is unknown: Kori answers the whole
    /// batch with 404 then, so the caller has to ask id by id to learn which.
    pub async fn assessment_items(
        &self,
        caller: SisuCaller,
        ids: &[String],
    ) -> KoriResult<Option<Vec<Value>>> {
        self.get_batch(
            KoriEndpoint::AssessmentItems,
            caller,
            "assessment-items",
            ids,
        )
        .await
    }

    /// Several realisations in one call, all or nothing like [`Self::assessment_items`].
    pub async fn course_unit_realisations(
        &self,
        caller: SisuCaller,
        ids: &[String],
    ) -> KoriResult<Option<Vec<Value>>> {
        self.get_batch(
            KoriEndpoint::CourseUnitRealisations,
            caller,
            "course-unit-realisations",
            ids,
        )
        .await
    }

    /// Every realisation of one assessment item; empty for an unknown item.
    pub async fn realisations_by_assessment_item(
        &self,
        caller: SisuCaller,
        assessment_item_id: &str,
    ) -> KoriResult<Vec<Value>> {
        let path = format!(
            "course-unit-realisations-by-assessment-item-id?assessmentItemId={}",
            percent_encode_component(assessment_item_id)
        );
        self.get_list(KoriEndpoint::RealisationsByAssessmentItem, caller, &path)
            .await
    }

    /// The open university products of one course unit version.
    pub async fn open_university_products(
        &self,
        caller: SisuCaller,
        course_unit_id: &str,
    ) -> KoriResult<Vec<Value>> {
        let path = format!(
            "open-university-products/find-by-course-unit-id/{}",
            percent_encode_component(course_unit_id)
        );
        self.get_list(KoriEndpoint::OpenUniversityProducts, caller, &path)
            .await
    }

    /// `None` when Sisu has no such person.
    pub async fn person(&self, caller: SisuCaller, id: &str) -> KoriResult<Option<Value>> {
        let path = format!("persons/v1/{}", percent_encode_component(id));
        self.get(KoriEndpoint::Person, caller, &path).await
    }

    /// `None` when Sisu has no such organisation.
    pub async fn organisation(&self, caller: SisuCaller, id: &str) -> KoriResult<Option<Value>> {
        let path = format!("organisations/{}", percent_encode_component(id));
        self.get(KoriEndpoint::Organisation, caller, &path).await
    }

    /// The public JSON of a document, for an admin's "Open in Kori" link.
    pub fn public_url(&self, path: &str) -> Option<String> {
        self.base_url.join(path).ok().map(String::from)
    }

    async fn get_batch(
        &self,
        endpoint: KoriEndpoint,
        caller: SisuCaller,
        resource: &str,
        ids: &[String],
    ) -> KoriResult<Option<Vec<Value>>> {
        if ids.is_empty() {
            return Ok(Some(Vec::new()));
        }
        let query = ids
            .iter()
            .map(|id| format!("id={}", percent_encode_component(id)))
            .collect::<Vec<_>>()
            .join("&");
        match self
            .get(endpoint, caller, &format!("{resource}?{query}"))
            .await?
        {
            Some(body) => Ok(Some(into_list(body)?)),
            None => Ok(None),
        }
    }

    async fn get_list(
        &self,
        endpoint: KoriEndpoint,
        caller: SisuCaller,
        path: &str,
    ) -> KoriResult<Vec<Value>> {
        match self.get(endpoint, caller, path).await? {
            Some(body) => into_list(body),
            None => Ok(Vec::new()),
        }
    }

    /// GETs `path` as JSON; `None` on 404 or 400, which Kori answers for unknown ids.
    async fn get(
        &self,
        endpoint: KoriEndpoint,
        caller: SisuCaller,
        path: &str,
    ) -> KoriResult<Option<Value>> {
        if self.is_disabled {
            return Err(KoriError::new(
                KoriErrorVariant::Disabled,
                None,
                "Sisu calls are switched off",
            ));
        }
        let url = self.base_url.join(path).map_err(|error| {
            KoriError::new(KoriErrorVariant::Transport, None, error.to_string())
        })?;
        let started_at = Utc::now();
        let started = Instant::now();
        let result = self.send(url).await;
        let (http_status, error_message) = match &result {
            Ok((status, _)) => (Some(*status), None),
            Err(error) => (error.http_status, Some(error.message().to_string())),
        };
        self.log
            .record(KoriCall {
                endpoint,
                caller,
                http_status,
                duration: started.elapsed(),
                succeeded: result.is_ok(),
                error_message,
                started_at,
            })
            .await;
        result.map(|(_, body)| body)
    }

    async fn send(&self, url: Url) -> Result<(u16, Option<Value>), KoriError> {
        let response = crate::http::REQWEST_CLIENT
            .get(url)
            .timeout(self.request_timeout)
            .header(reqwest::header::USER_AGENT, &self.user_agent)
            .header(reqwest::header::ACCEPT, "application/json")
            .send()
            .await
            .map_err(|error| {
                KoriError::new(
                    KoriErrorVariant::Transport,
                    None,
                    format!("Request to Sisu failed: {}", error.without_url()),
                )
            })?;
        let status = response.status();
        let code = status.as_u16();
        if status == StatusCode::NOT_FOUND || status == StatusCode::BAD_REQUEST {
            return Ok((code, None));
        }
        if status == StatusCode::TOO_MANY_REQUESTS || status == StatusCode::SERVICE_UNAVAILABLE {
            let retry_after = response
                .headers()
                .get(reqwest::header::RETRY_AFTER)
                .and_then(|value| value.to_str().ok())
                .and_then(|value| value.trim().parse::<u64>().ok())
                .map(Duration::from_secs);
            return Err(KoriError {
                retry_after,
                ..KoriError::new(
                    KoriErrorVariant::BackOff,
                    Some(code),
                    format!("Sisu asked us to back off ({code})"),
                )
            });
        }
        if !status.is_success() {
            return Err(KoriError::new(
                KoriErrorVariant::Status,
                Some(code),
                format!("Sisu answered {code}"),
            ));
        }
        let body = response.json::<Value>().await.map_err(|error| {
            KoriError::new(
                KoriErrorVariant::Body,
                Some(code),
                format!("Sisu's answer could not be read: {}", error.without_url()),
            )
        })?;
        Ok((code, Some(body)))
    }
}

fn into_list(body: Value) -> KoriResult<Vec<Value>> {
    match body {
        Value::Array(items) => Ok(items),
        other => Err(KoriError::new(
            KoriErrorVariant::Body,
            None,
            format!(
                "Sisu answered {} where a list was expected",
                json_kind(&other)
            ),
        )),
    }
}

fn json_kind(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "a boolean",
        Value::Number(_) => "a number",
        Value::String(_) => "a string",
        Value::Array(_) => "a list",
        Value::Object(_) => "an object",
    }
}

/// The `id` of a Kori document, if it has one.
pub fn document_id(document: &Value) -> Option<&str> {
    document.get("id").and_then(Value::as_str)
}
