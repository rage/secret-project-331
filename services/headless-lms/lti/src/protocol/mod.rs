//! The LTI 1.3 and LTI Advantage wire formats. Pure: no I/O, no database, no models crate.

pub mod ags;
pub mod claims;
mod datetime;
pub mod deep_linking;
pub mod error_code;
pub(crate) mod external_id;
pub mod message_type;
pub(crate) mod redaction;
pub mod roles;
pub mod validation;
