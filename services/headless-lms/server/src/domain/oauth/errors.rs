use std::panic::Location;

use crate::{domain::oauth::redirects::error_redirect_url, prelude::BackendError};
use actix_http::StatusCode;
use actix_web::{HttpResponse, HttpResponseBuilder, error, http::header::ContentType};
use backtrace::Backtrace;
use derive_more::Display;
use dpop_verifier::DpopError;
use headless_lms_models::{ModelError, ModelErrorType, errors::MessageKey};
use headless_lms_utils::http::escape_auth_param;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use tracing_error::SpanTrace;

pub type OAuthResult<T, E = OAuthError> = std::result::Result<T, E>;

/// The type of [OAuthErrorType] that occured.
#[derive(Debug, Display, Serialize, Deserialize)]
pub enum OAuthErrorType {
    /// HTTP status code 500.
    #[display("Internal server error")]
    InternalServerError,
    /// HTTP status code 400.
    #[display("Bad request")]
    BadRequest,
    /// HTTP status code 404.
    #[display("Not found")]
    NotFound,
    /// Varied response based on error
    #[display("OAuthError")]
    OAuthError(Box<OAuthErrorData>),
}

pub struct OAuthError {
    error_type: <OAuthError as BackendError>::ErrorType,
    message: String,
    /// Original error that caused this error.
    source: Option<anyhow::Error>,
    /// A trace of tokio tracing spans, generated automatically when the error is generated.
    span_trace: Box<SpanTrace>,
    /// Stack trace, generated automatically when the error is created.
    backtrace: Box<Backtrace>,
    /// Source location where the error was raised.
    location: Option<&'static Location<'static>>,
}

impl OAuthError {
    /// Adds the authorization server's issuer to an OAuth error that redirects to the client.
    pub fn with_oauth_issuer(mut self, issuer: String) -> Self {
        if let OAuthErrorType::OAuthError(data) = &mut self.error_type
            && data.redirect_uri.is_some()
        {
            data.issuer = Some(issuer);
        }
        self
    }

    fn error_type_and_message_key(&self) -> (&'static str, MessageKey) {
        match self.error_type {
            OAuthErrorType::InternalServerError => ("internal_error", MessageKey::InternalError),
            OAuthErrorType::BadRequest => ("validation_error", MessageKey::ValidationError),
            OAuthErrorType::NotFound => ("not_found", MessageKey::NotFound),
            OAuthErrorType::OAuthError(_) => ("oauth_error", MessageKey::OauthError),
        }
    }
}

#[derive(Debug, Serialize, Deserialize, Clone, Default)]
#[serde(rename_all = "snake_case")]
pub struct OAuthErrorData {
    pub error: String,
    pub error_description: String,
    pub redirect_uri: Option<String>,
    pub state: Option<String>,
    pub nonce: Option<String>,
    /// Sent with errors redirected to the client (RFC 9207); see
    /// [`OAuthError::with_oauth_issuer`].
    pub issuer: Option<String>,
}

impl OAuthErrorData {
    /// An error answered as JSON; set `redirect_uri` to send it to the client instead.
    pub fn new(code: OAuthErrorCode, description: impl Into<String>) -> Self {
        Self {
            error: code.as_str().to_string(),
            error_description: description.into(),
            ..Default::default()
        }
    }
}

pub enum OAuthErrorCode {
    InvalidGrant,
    InvalidRequest,
    InvalidClient,
    InvalidToken,
    InsufficientScope,
    InvalidScope,
    UnauthorizedClient,
    UnsupportedGrantType,
    UnsupportedResponseType,
    /// RFC 8707: the requested resource is unknown or not allowed.
    InvalidTarget,
    ServerError,
    TemporarilyUnavailable,
    // OpenID Connect Core §3.1.2.6 authorization errors.
    LoginRequired,
    ConsentRequired,
    RequestNotSupported,
    InvalidDpopProof,
    UseDpopNonce,
    // RFC 8628 Device Authorization Grant token-endpoint errors. All map to
    // HTTP 400 (the default in `error_response`), which is RFC-compliant.
    AuthorizationPending,
    SlowDown,
    ExpiredToken,
    AccessDenied,
}

impl OAuthErrorCode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::InvalidGrant => "invalid_grant",
            Self::InvalidRequest => "invalid_request",
            Self::InvalidClient => "invalid_client",
            Self::InvalidToken => "invalid_token",
            Self::InsufficientScope => "insufficient_scope",
            Self::InvalidScope => "invalid_scope",
            Self::UnauthorizedClient => "unauthorized_client",
            Self::UnsupportedGrantType => "unsupported_grant_type",
            Self::UnsupportedResponseType => "unsupported_response_type",
            Self::InvalidTarget => "invalid_target",
            Self::ServerError => "server_error",
            Self::TemporarilyUnavailable => "temporarily_unavailable",
            Self::LoginRequired => "login_required",
            Self::ConsentRequired => "consent_required",
            Self::RequestNotSupported => "request_not_supported",
            Self::InvalidDpopProof => "invalid_dpop_proof",
            Self::UseDpopNonce => "use_dpop_nonce",
            Self::AuthorizationPending => "authorization_pending",
            Self::SlowDown => "slow_down",
            Self::ExpiredToken => "expired_token",
            Self::AccessDenied => "access_denied",
        }
    }
}

impl std::error::Error for OAuthError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.source
            .as_deref()
            .map(|e| e as &(dyn std::error::Error + 'static))
    }

    fn cause(&self) -> Option<&dyn std::error::Error> {
        self.source()
    }
}

// Generate the clean developer `Debug`/`clean_string` and a cause resolver.
headless_lms_base::impl_clean_debug!(OAuthError, [OAuthError]);

impl std::fmt::Display for OAuthError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "OAuthError  {:?} {:?}", self.error_type, self.message)
    }
}

impl BackendError for OAuthError {
    type ErrorType = OAuthErrorType;

    fn backtrace(&self) -> Option<&Backtrace> {
        Some(&self.backtrace)
    }

    fn error_type(&self) -> &Self::ErrorType {
        &self.error_type
    }

    fn message(&self) -> &str {
        &self.message
    }

    fn span_trace(&self) -> &SpanTrace {
        &self.span_trace
    }

    fn location(&self) -> Option<&'static Location<'static>> {
        self.location
    }

    fn new_with_traces_and_location<M: Into<String>, S: Into<Option<anyhow::Error>>>(
        error_type: Self::ErrorType,
        message: M,
        source_error: S,
        backtrace: Backtrace,
        span_trace: SpanTrace,
        location: Option<&'static Location<'static>>,
    ) -> Self {
        Self {
            error_type,
            message: message.into(),
            source: source_error.into(),
            span_trace: Box::new(span_trace),
            backtrace: Box::new(backtrace),
            location,
        }
    }
}

/// Domain-specific errors for OAuth token grant processing.
#[derive(Debug, Error)]
pub enum TokenGrantError {
    /// Invalid grant (e.g., invalid authorization code or refresh token)
    #[error("Invalid grant: {0}")]
    InvalidGrant(String),

    /// Invalid client (e.g., client ID mismatch or missing DPoP header)
    #[error("Invalid client: {0}")]
    InvalidClient(String),

    /// RFC 6749 §6: a refresh-token grant requested a scope that is not a
    /// subset of the scope originally granted to the token being refreshed.
    #[error("Invalid scope: {0}")]
    InvalidScope(String),

    /// PKCE verification failed
    #[error("PKCE verification failed")]
    PkceVerificationFailed,

    /// Unsupported grant type
    #[error("Unsupported grant type")]
    UnsupportedGrantType,

    /// DPoP JKT mismatch
    #[error("DPoP JKT mismatch")]
    DpopMismatch,

    /// RFC 8628: the authorization request is still pending (user has not yet
    /// approved or denied the device code).
    #[error("Authorization pending")]
    AuthorizationPending,

    /// RFC 8628: the client is polling faster than the permitted interval.
    #[error("Slow down")]
    SlowDown,

    /// RFC 8628: the device code has expired.
    #[error("Device code expired")]
    ExpiredToken,

    /// RFC 8628: the user denied the authorization request.
    #[error("Access denied")]
    AccessDenied,

    /// RFC 8707: the requested resource does not match the grant.
    #[error("Invalid target: {0}")]
    InvalidTarget(String),

    /// Server error (database or other internal error)
    #[error("Server error: {0}")]
    ServerError(String),
}

impl From<TokenGrantError> for OAuthError {
    fn from(err: TokenGrantError) -> Self {
        let data = match &err {
            TokenGrantError::InvalidGrant(msg) => {
                OAuthErrorData::new(OAuthErrorCode::InvalidGrant, msg)
            }
            TokenGrantError::InvalidClient(msg) => {
                OAuthErrorData::new(OAuthErrorCode::InvalidClient, msg)
            }
            TokenGrantError::InvalidScope(msg) => {
                OAuthErrorData::new(OAuthErrorCode::InvalidScope, msg)
            }
            TokenGrantError::PkceVerificationFailed => {
                OAuthErrorData::new(OAuthErrorCode::InvalidGrant, "PKCE verification failed")
            }
            TokenGrantError::UnsupportedGrantType => OAuthErrorData::new(
                OAuthErrorCode::UnsupportedGrantType,
                "unsupported grant type",
            ),
            TokenGrantError::DpopMismatch => {
                OAuthErrorData::new(OAuthErrorCode::InvalidToken, "DPoP JKT mismatch")
            }
            TokenGrantError::AuthorizationPending => OAuthErrorData::new(
                OAuthErrorCode::AuthorizationPending,
                "authorization request is still pending",
            ),
            TokenGrantError::SlowDown => OAuthErrorData::new(
                OAuthErrorCode::SlowDown,
                "polling too frequently; slow down",
            ),
            TokenGrantError::ExpiredToken => {
                OAuthErrorData::new(OAuthErrorCode::ExpiredToken, "device code has expired")
            }
            TokenGrantError::AccessDenied => OAuthErrorData::new(
                OAuthErrorCode::AccessDenied,
                "authorization request was denied",
            ),
            TokenGrantError::InvalidTarget(msg) => {
                OAuthErrorData::new(OAuthErrorCode::InvalidTarget, msg)
            }
            TokenGrantError::ServerError(msg) => {
                OAuthErrorData::new(OAuthErrorCode::ServerError, msg)
            }
        };

        OAuthError::new(
            OAuthErrorType::OAuthError(Box::new(data)),
            err.to_string(),
            Some(anyhow::anyhow!(err)),
        )
    }
}

impl From<DpopError> for TokenGrantError {
    fn from(err: DpopError) -> Self {
        match err {
            DpopError::AthMismatch => TokenGrantError::DpopMismatch,
            _ => TokenGrantError::ServerError(format!("DPoP error: {}", err)),
        }
    }
}

impl From<sqlx::Error> for OAuthError {
    fn from(err: sqlx::Error) -> OAuthError {
        Self::new(
            OAuthErrorType::InternalServerError,
            err.to_string(),
            Some(err.into()),
        )
    }
}

impl From<anyhow::Error> for OAuthError {
    fn from(err: anyhow::Error) -> OAuthError {
        Self::new(
            OAuthErrorType::InternalServerError,
            err.to_string(),
            Some(err),
        )
    }
}

impl From<dpop_verifier::error::DpopError> for OAuthError {
    fn from(err: DpopError) -> Self {
        let oauth_error = match &err {
            DpopError::MultipleDpopHeaders
            | DpopError::InvalidDpopHeader
            | DpopError::MissingDpopHeader
            | DpopError::MalformedJws
            | DpopError::InvalidAlg(_)
            | DpopError::UnsupportedAlg(_)
            | DpopError::InvalidSignature
            | DpopError::BadJwk(_)
            | DpopError::MissingClaim(_)
            | DpopError::InvalidMethod
            | DpopError::HtmMismatch
            | DpopError::MalformedHtu
            | DpopError::HtuMismatch
            | DpopError::AthMalformed
            | DpopError::MissingAth
            | DpopError::AthMismatch
            | DpopError::FutureSkew
            | DpopError::Stale
            | DpopError::Replay
            | DpopError::JtiTooLong
            | DpopError::NonceMismatch
            | DpopError::NonceStale
            | DpopError::InvalidHmacConfig
            | DpopError::MissingNonce => {
                OAuthErrorData::new(OAuthErrorCode::InvalidDpopProof, err.to_string())
            }
            DpopError::Store(e) => OAuthErrorData::new(
                OAuthErrorCode::ServerError,
                format!("DPoP storage error: {e}"),
            ),
            // RFC 9449 §12.2
            DpopError::UseDpopNonce { nonce } => OAuthErrorData {
                nonce: Some(nonce.clone()),
                ..OAuthErrorData::new(OAuthErrorCode::UseDpopNonce, "Server requires DPoP nonce")
            },
        };

        OAuthError::new(
            OAuthErrorType::OAuthError(Box::new(oauth_error)),
            err.to_string(),
            Some(err.into()),
        )
    }
}

#[derive(Debug, thiserror::Error)]
pub enum PkceFlowError {
    /// Request is malformed or missing a required PKCE parameter
    #[error("{0}")]
    InvalidRequest(&'static str),

    /// PKCE check failed (e.g., code_verifier doesn't match stored challenge)
    #[error("{0}")]
    InvalidGrant(&'static str),

    /// Server-side (DB/state) problem
    #[error("{0}")]
    ServerError(&'static str),
}

impl From<PkceFlowError> for OAuthError {
    fn from(err: PkceFlowError) -> Self {
        let data = match &err {
            PkceFlowError::InvalidRequest(msg) => {
                OAuthErrorData::new(OAuthErrorCode::InvalidRequest, *msg)
            }
            PkceFlowError::InvalidGrant(msg) => {
                OAuthErrorData::new(OAuthErrorCode::InvalidGrant, *msg)
            }
            PkceFlowError::ServerError(msg) => {
                OAuthErrorData::new(OAuthErrorCode::ServerError, *msg)
            }
        };

        OAuthError::new(
            OAuthErrorType::OAuthError(Box::new(data)),
            err.to_string(),
            Some(anyhow::anyhow!(err)),
        )
    }
}

impl From<crate::domain::oauth::pkce::PkceError> for PkceFlowError {
    fn from(_err: crate::domain::oauth::pkce::PkceError) -> Self {
        // Both BadLength and BadCharset are "invalid_request" per OAuth spec
        PkceFlowError::InvalidRequest("invalid code_verifier")
    }
}

impl From<crate::domain::oauth::pkce::PkceError> for OAuthError {
    fn from(err: crate::domain::oauth::pkce::PkceError) -> Self {
        PkceFlowError::from(err).into()
    }
}

impl From<ModelError> for OAuthError {
    fn from(err: ModelError) -> Self {
        let backtrace: Backtrace =
            match headless_lms_base::error::backend_error::BackendError::backtrace(&err) {
                Some(backtrace) => backtrace.clone(),
                _ => Backtrace::new(),
            };
        let span_trace = err.span_trace().clone();
        match err.error_type() {
            ModelErrorType::RecordNotFound => Self::new_with_traces(
                OAuthErrorType::NotFound,
                err.to_string(),
                Some(err.into()),
                backtrace,
                span_trace,
            ),
            ModelErrorType::NotFound => Self::new_with_traces(
                OAuthErrorType::NotFound,
                err.to_string(),
                Some(err.into()),
                backtrace,
                span_trace,
            ),
            _ => Self::new_with_traces(
                OAuthErrorType::BadRequest,
                err.to_string(),
                Some(err.into()),
                backtrace,
                span_trace,
            ),
        }
    }
}

/// Canonical API error envelope returned for controlled application errors.
#[derive(Debug, Serialize, Deserialize, utoipa::ToSchema)]
pub struct ApiErrorResponse {
    #[serde(rename = "type")]
    pub error_type: String,
    pub message_key: MessageKey,
    pub message: String,
}

impl error::ResponseError for OAuthError {
    fn error_response(&self) -> HttpResponse {
        if let OAuthErrorType::OAuthError(data) = &self.error_type {
            if let Some(location) = data.redirect_uri.as_deref().and_then(|redirect_uri| {
                error_redirect_url(
                    redirect_uri,
                    &data.error,
                    Some(&data.error_description),
                    data.state.as_deref(),
                    data.issuer.as_deref(),
                )
            }) {
                return HttpResponse::Found()
                    .append_header(("Location", location))
                    .finish();
            }

            let status = match data.error.as_str() {
                "invalid_client" => StatusCode::UNAUTHORIZED,     // 401
                "invalid_token" => StatusCode::UNAUTHORIZED,      // 401 (bearer)
                "invalid_dpop_proof" => StatusCode::UNAUTHORIZED, // 401 (dpop)
                "use_dpop_nonce" => StatusCode::UNAUTHORIZED,     // 401 (dpop)
                "insufficient_scope" => StatusCode::FORBIDDEN,    // 403
                _ => StatusCode::BAD_REQUEST,
            };

            let mut res = HttpResponse::build(status);

            match data.error.as_str() {
                // OAuth2 Bearer challenges (RFC 6750 §3)
                "invalid_client" | "invalid_token" | "insufficient_scope" | "invalid_request" => {
                    let err = escape_auth_param(&data.error);
                    let desc = escape_auth_param(&data.error_description);
                    let hdr = format!(r#"Bearer error="{}", error_description="{}""#, err, desc);
                    res.append_header(("WWW-Authenticate", hdr));
                }

                // DPoP auth challenges (RFC 9449 §12.2)
                "invalid_dpop_proof" => {
                    let err = escape_auth_param(&data.error);
                    let desc = escape_auth_param(&data.error_description);
                    let hdr = format!(r#"DPoP error="{}", error_description="{}""#, err, desc);
                    res.append_header(("WWW-Authenticate", hdr));
                }

                "use_dpop_nonce" => {
                    let err = escape_auth_param(&data.error);
                    let desc = escape_auth_param(&data.error_description);
                    let hdr = format!(r#"DPoP error="{}", error_description="{}""#, err, desc);
                    res.append_header(("WWW-Authenticate", hdr));

                    // Provide the server-generated nonce (clients must echo it in the next proof)
                    if let Some(nonce) = &data.nonce {
                        res.append_header(("DPoP-Nonce", nonce.clone()));
                    }
                }

                _ => {}
            }

            // Prevent caching per RFC 6749 §5.1 (common practice for error responses too)
            res.append_header(("Cache-Control", "no-store"))
                .append_header(("Pragma", "no-cache"));

            // OAuth token/introspection semantics are standardized around `error` and
            // `error_description`; keep compatibility for protocol clients.
            return res.json(serde_json::json!({
                "error": data.error,
                "error_description": data.error_description
            }));
        }

        let status = self.status_code();

        let (error_type, message_key) = self.error_type_and_message_key();

        let error_response = ApiErrorResponse {
            error_type: error_type.to_string(),
            message_key,
            message: self.message.clone(),
        };

        let mut response = HttpResponseBuilder::new(status);

        response
            .append_header(ContentType::json())
            .body(serde_json::to_string(&error_response).unwrap_or_else(|e| {
                error!("Error while serialising error response: {e}");
                r#"{"type":"internal_error","message_key":"internal_error","message":"Internal server error"}"#.to_string()
            }))
    }

    fn status_code(&self) -> StatusCode {
        match self.error_type {
            OAuthErrorType::InternalServerError => StatusCode::INTERNAL_SERVER_ERROR,
            OAuthErrorType::BadRequest => StatusCode::UNPROCESSABLE_ENTITY,
            OAuthErrorType::NotFound => StatusCode::NOT_FOUND,
            OAuthErrorType::OAuthError(_) => StatusCode::OK,
        }
    }
}
