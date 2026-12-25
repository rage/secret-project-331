//! Sends scores to the platforms that launched the learners. Scores are computed at send time by
//! [`crate::score_sources`]; none is stored.

mod ags_client;
pub mod connection_check;
mod line_items;
pub mod syncer;
pub mod token_client;
