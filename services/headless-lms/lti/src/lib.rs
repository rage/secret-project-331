//! LTI 1.3 in both roles: other platforms launching this app (tool role) and this app launching
//! external tools (platform role). `docs/lti.md` says where each part is.
//!
//! Modules:
//! - `protocol`: claims, message types, validation and service types. No database and no models.
//! - `keys`, `state`, `audit`: signing and remote keys, Redis stores, the launch log. Both roles.
//! - `tool`: a launch into this app.
//! - `delivery`, `score_sources`: scores sent to the platform that launched the learner.
//! - `platform`: launching external tools, and the services they call back.
//!
//! HTTP lives in the server crate's controllers and SQL in `headless_lms_models::lti`.

pub mod audit;
pub mod delivery;
mod error;
pub mod keys;
pub mod platform;
pub mod protocol;
pub mod score_sources;
pub mod state;
pub mod tool;

pub use error::{LtiError, LtiErrorType, LtiResult};
pub use headless_lms_models::lti::target::{CourseContent, LtiTarget};
pub use protocol::error_code::LtiErrorCode;
pub use protocol::external_id::ExternalId;
