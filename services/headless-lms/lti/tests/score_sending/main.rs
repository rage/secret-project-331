//! What a platform gets and what staff see, whatever the engine in between does. Everything goes in
//! through the hooks of the app, launches and the syncer, and is checked at a stub platform.

#![allow(clippy::unwrap_used, reason = "only tests are here")]

use chrono::{DateTime, Duration, Utc};
use headless_lms_lti::CourseContent;
use headless_lms_models::PKeyPolicy;
use headless_lms_models::exercises::GradingProgress;
use sqlx::{Connection, PgConnection, PgPool};
use uuid::Uuid;

mod columns;
mod course;
mod engine;
mod exam;
mod failures;
mod harness;
mod repair;
mod reports;
mod requests;

use engine::Seen;
use harness::{Answer, Link, Received, World, sub_of};

/// Enough for a retry, however often the score has failed.
const LONG: Duration = Duration::hours(7);
const SHORT: Duration = Duration::minutes(2);
