//! The error of LTI code that could not do its job.

use std::fmt::Display;
use std::panic::Location;

use backtrace::Backtrace;
use headless_lms_authorization::error::AuthorizationError;
use headless_lms_base::error::backend_error::BackendError;
use headless_lms_models::ModelError;
use headless_lms_models::lti::target::InvalidLtiTarget;
use headless_lms_utils::error::util_error::UtilError;
use tracing_error::SpanTrace;

use crate::protocol::error_code::LtiErrorCode;
use crate::protocol::external_id::UnusableId;

/// The result of anything that can fail with a [`LtiError`].
pub type LtiResult<T> = Result<T, LtiError>;

/// The type of [`LtiError`] that occurred.
#[derive(Debug, PartialEq, Eq)]
pub enum LtiErrorType {
    /// A models call failed. The [`ModelError`] is the source; see [`LtiError::into_model_error`].
    Model,
    /// The pool, or a transaction's begin or commit.
    Database,
    /// A utils call failed: Redis, or a request to the other system.
    Util,
    /// This server's own LTI keys or settings are unusable.
    Configuration,
    /// The other side's message was refused. The code goes to the launch log and the error page.
    Rejected(LtiErrorCode),
}

/// Why an LTI operation, or a controller calling into one, could not finish.
pub struct LtiError {
    error_type: <LtiError as BackendError>::ErrorType,
    message: String,
    detail: Option<String>,
    source: Option<anyhow::Error>,
    span_trace: Box<SpanTrace>,
    backtrace: Box<Backtrace>,
    location: Option<&'static Location<'static>>,
}

impl std::error::Error for LtiError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.source
            .as_deref()
            .map(|e| e as &(dyn std::error::Error + 'static))
    }

    fn cause(&self) -> Option<&dyn std::error::Error> {
        self.source()
    }
}

headless_lms_base::impl_clean_debug!(LtiError, [LtiError, ModelError, UtilError]);

impl Display for LtiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "LtiError {:?} {:?}", self.error_type, self.message)
    }
}

impl BackendError for LtiError {
    type ErrorType = LtiErrorType;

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
            detail: None,
            source: source_error.into(),
            span_trace: Box::new(span_trace),
            backtrace: Box::new(backtrace),
            location,
        }
    }
}

impl LtiError {
    /// Unwraps a [`LtiErrorType::Model`] error into its [`ModelError`], so a
    /// controller maps it as it maps any other, and a missing course still answers 404. Any other
    /// error is handed back unchanged.
    pub fn into_model_error(mut self) -> Result<ModelError, Self> {
        if self.error_type != LtiErrorType::Model {
            return Err(self);
        }
        match self.source.take().map(|source| source.downcast()) {
            Some(Ok(model_error)) => Ok(model_error),
            Some(Err(source)) => {
                self.source = Some(source);
                Err(self)
            }
            None => Err(self),
        }
    }

    /// The rejection code, if the other side's message was refused.
    pub fn rejection(&self) -> Option<LtiErrorCode> {
        match self.error_type {
            LtiErrorType::Rejected(code) => Some(code),
            _ => None,
        }
    }

    /// Why the other side's message was refused, for the launch log. For operators only: it is not part of
    /// [`Self::message`] or of any formatting, so that no answer to a client can hold it.
    pub(crate) fn detail(&self) -> Option<&str> {
        self.detail.as_deref()
    }
}

impl LtiErrorCode {
    /// Refuses a message with a reason for the launch log. Never pass a claim that identifies a person.
    #[track_caller]
    pub fn because(self, detail: impl Into<String>) -> LtiError {
        let mut error = LtiError::from(self);
        error.detail = Some(detail.into());
        error
    }
}

impl From<ModelError> for LtiError {
    #[track_caller]
    fn from(err: ModelError) -> Self {
        Self::new(LtiErrorType::Model, err.to_string(), Some(err.into()))
    }
}

impl From<sqlx::Error> for LtiError {
    #[track_caller]
    fn from(err: sqlx::Error) -> Self {
        Self::new(LtiErrorType::Database, err.to_string(), Some(err.into()))
    }
}

impl From<UtilError> for LtiError {
    #[track_caller]
    fn from(err: UtilError) -> Self {
        Self::new(LtiErrorType::Util, err.to_string(), Some(err.into()))
    }
}

impl From<LtiErrorCode> for LtiError {
    #[track_caller]
    fn from(code: LtiErrorCode) -> Self {
        Self::new(LtiErrorType::Rejected(code), code.to_string(), None)
    }
}

impl From<InvalidLtiTarget> for LtiErrorCode {
    fn from(_: InvalidLtiTarget) -> Self {
        Self::InvalidTarget
    }
}

impl From<UnusableId> for LtiError {
    #[track_caller]
    fn from(err: UnusableId) -> Self {
        LtiErrorCode::InvalidClaims.because(err.to_string())
    }
}

/// For checks that could not be made. [`is_allowed`] turns a denial into an answer.
impl From<AuthorizationError> for LtiError {
    #[track_caller]
    fn from(err: AuthorizationError) -> Self {
        match err.into_model_error() {
            Ok(err) => err.into(),
            Err(err) => Self::new(
                LtiErrorType::Database,
                "Checking the user's permissions failed",
                Some(err.into()),
            ),
        }
    }
}

/// Whether an authorization check passed. A check that could not be made is an error.
pub(crate) fn is_allowed<T>(result: Result<T, AuthorizationError>) -> LtiResult<bool> {
    match result {
        Ok(_) => Ok(true),
        Err(error) if error.is_denial() => Ok(false),
        Err(error) => Err(error.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_detail_is_only_in_its_own_field() {
        let error = LtiErrorCode::InvalidClaims.because("for operators");
        assert_eq!(error.rejection(), Some(LtiErrorCode::InvalidClaims));
        assert_eq!(error.detail(), Some("for operators"));
        assert_eq!(error.message(), "invalid_claims");
        assert!(!format!("{error} {error:?} {error:#?}").contains("for operators"));
    }
}
