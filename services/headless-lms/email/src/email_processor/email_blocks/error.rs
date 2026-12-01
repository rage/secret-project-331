/*!
Contains error and result types for all email block functions.
*/

use std::fmt::Display;
use std::panic::Location;

use backtrace::Backtrace;
use headless_lms_base::error::backend_error::BackendError;
use headless_lms_models::ModelError;
use headless_lms_models::prelude::anyhow;
use tracing_error::SpanTrace;

/**
Used as the result types for all email blocks functions.
*/
pub type EmailBlockResult<T> = Result<T, EmailBlockError>;

/// The type of [EmailBlockError] that occured.
#[derive(Debug, PartialEq, Eq)]
pub enum EmailBlockErrorType {
    LoadingDataError,
}

/**
Error type used by the email blocks.
 */
pub struct EmailBlockError {
    error_type: EmailBlockErrorType,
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

// Generate the clean developer `Debug`/`clean_string` and a cause resolver.
headless_lms_base::impl_clean_debug!(EmailBlockError, [EmailBlockError, ModelError]);

impl std::error::Error for EmailBlockError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.source
            .as_deref()
            .map(|e| e as &(dyn std::error::Error + 'static))
    }

    fn cause(&self) -> Option<&dyn std::error::Error> {
        self.source()
    }
}

impl Display for EmailBlockError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "EmailBlockError {:?} {:?}",
            self.error_type, self.message
        )
    }
}

impl BackendError for EmailBlockError {
    type ErrorType = EmailBlockErrorType;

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

impl From<ModelError> for EmailBlockError {
    fn from(err: ModelError) -> Self {
        let message = err.message().to_string();
        Self::new(
            EmailBlockErrorType::LoadingDataError,
            message,
            Some(err.into()),
        )
    }
}
