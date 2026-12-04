//! Completions the pull path owned until someone took them over by setting `taken_over_at`, which
//! this pipeline registers once the wait after the takeover has passed.

use chrono::TimeDelta;

use crate::prelude::*;

/// How long after `taken_over_at` the pipeline waits before registering a taken-over completion.
/// Must match the `credit_registration_takeover_starts_at` SQL function.
pub const TAKEOVER_WAIT: TimeDelta = TimeDelta::days(3);

/// Whether a completion with this `taken_over_at` has been taken over by `now`.
pub fn is_taken_over(taken_over_at: Option<DateTime<Utc>>, now: DateTime<Utc>) -> bool {
    taken_over_at.is_some_and(|taken_over_at| taken_over_at <= now)
}

/// While a completion taken over at `taken_over_at` waits for the pipeline, when the pipeline
/// starts registering it; `None` before the takeover and once the wait is over.
pub fn takeover_wait_ends_at(
    taken_over_at: Option<DateTime<Utc>>,
    now: DateTime<Utc>,
) -> Option<DateTime<Utc>> {
    taken_over_at
        .filter(|_| is_taken_over(taken_over_at, now))
        .map(|taken_over_at| taken_over_at + TAKEOVER_WAIT)
        .filter(|starts_at| now < *starts_at)
}
