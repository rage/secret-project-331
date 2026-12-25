//! The delivery loop. Looking at a due row of `lti_scores` means: compute the score, compare it with what
//! the platform has, send only a difference, and set when to look again. A settled score is looked at every
//! day, which repairs a change that nothing noted.
//!
//! One syncer at a time serves a platform, one score after another, so a slow platform delays no other and
//! the request limit holds.

use std::sync::Arc;
use std::time::{Duration as StdDuration, Instant};

use chrono::{DateTime, Duration, SubsecRound, Utc};
use futures::StreamExt;
use headless_lms_base::config::LtiConfiguration;
use headless_lms_models::error::TryToOptional;
use headless_lms_models::lti::lti_course_publications::{self, LtiReportMode};
use headless_lms_models::lti::lti_platform_registrations::{self, LtiPlatformRegistration};
use headless_lms_models::lti::lti_score_changes;
use headless_lms_models::lti::lti_scores::{
    self, AcceptedScore, DueScore, LtiScoreStatus, ScoreFailure,
};
use headless_lms_models::lti::scored_content::ScoredContent;
use headless_lms_models::lti::{
    LtiRegistrationState, lti_delivery_pauses, lti_exam_publications, lti_platform_resource_links,
};
use headless_lms_models::secret::DbSecret;
use headless_lms_utils::backoff;
use headless_lms_utils::cache::Cache;
use headless_lms_utils::stable_digest::stable_digest;
use secrecy::ExposeSecret;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::ags_client;
use super::line_items::{self, Column};
use super::token_client::{
    FailureCause, NOT_ON_PLATFORM, PlatformClient, RequestError, RequestFailure,
};
use crate::error::LtiResult;
use crate::keys::LtiSigner;
use crate::protocol::ags::{ActivityProgress, GradingProgress};
use crate::score_sources::{LearnerScore, ScoreOutcome, ScoreSource, TargetScoreSource};
use crate::{CourseContent, LtiTarget};

const BASE_BACKOFF_SECS: i64 = 60;
/// A platform that comes back gets its scores within this time.
const MAX_BACKOFF_SECS: i64 = 6 * 60 * 60;
const JITTER_SECS: i64 = 30;
/// Failures in a row that pause a platform or a link.
const FAILURES_BEFORE_PAUSE: i32 = 5;
const MAX_PAUSE: Duration = Duration::minutes(30);
/// A settled score is looked at again after a day, and up to this much later.
const DAILY_JITTER_SECS: i64 = 2 * 60 * 60;
/// When a pass stops taking new work, so that platforms that got work meanwhile are not kept waiting.
const PASS_DURATION: StdDuration = StdDuration::from_secs(30);
/// Each holds a database connection for its lock.
const PLATFORMS_AT_ONCE: usize = 4;
/// Between the timestamps of two scores of one learner under one link.
const MIN_TIME_BETWEEN_SCORES: StdDuration = StdDuration::from_secs(1);
const INTERNAL_ERROR: &str = "An internal error";

/// How long a platform or link that starts to keep failing is left alone at first.
pub fn first_pause(test_mode: bool) -> Duration {
    if test_mode {
        Duration::seconds(5)
    } else {
        Duration::minutes(5)
    }
}

/// What a pass did, in learners' scores.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncSummary {
    pub sent: u32,
    /// Will be tried again.
    pub failed: u32,
    /// Refused for good, or tried for too long.
    pub given_up: u32,
    /// Nothing to send, or not yet.
    pub rested: u32,
}

impl SyncSummary {
    /// Whether nothing was due, so that there is nothing to log.
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    fn add(&mut self, other: Self) {
        self.sent += other.sent;
        self.failed += other.failed;
        self.given_up += other.given_up;
        self.rested += other.rested;
    }
}

/// How a look at one score ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[must_use]
enum Look {
    Sent,
    Rested,
    Failed,
    GivenUp,
    /// The score stays due: the platform or the link takes no requests now, or its line item is new.
    Postponed,
}

/// What a learner's score comes to, before the line item and the platform's state are known.
#[derive(Debug, Clone, PartialEq)]
#[must_use]
enum Decision {
    /// Unless the platform has it.
    Send(LearnerScore),
    /// No score of the learner goes through the link.
    NotSending,
    /// Scores are sent, but this one not now.
    Rest {
        status: LtiScoreStatus,
        until: DateTime<Utc>,
    },
}

/// Sends the scores that are due. Several can run at once: a lock leaves each platform to one of them.
#[derive(Clone)]
pub struct ScoreSyncer {
    pool: PgPool,
    client: Arc<PlatformClient>,
    source: Arc<dyn ScoreSource>,
    give_up_after: Duration,
    first_pause: Duration,
}

impl ScoreSyncer {
    /// A syncer of this app's real scores.
    pub fn new(
        pool: PgPool,
        cache: Cache,
        signer: Arc<LtiSigner>,
        config: &LtiConfiguration,
    ) -> Self {
        Self {
            client: Arc::new(PlatformClient::new(pool.clone(), cache, signer, config)),
            pool,
            source: Arc::new(TargetScoreSource),
            give_up_after: config.syncer_give_up_after,
            first_pause: first_pause(false),
        }
    }

    /// Asks `source` for every score. For tests.
    pub fn with_source(mut self, source: Arc<dyn ScoreSource>) -> Self {
        self.source = source;
        self
    }

    /// See [`first_pause`].
    pub fn with_first_pause(mut self, pause: Duration) -> Self {
        self.first_pause = pause;
        self
    }

    /// One pass over the scores that are due, of one platform or of all. Takes about [`PASS_DURATION`] at most
    /// and leaves the rest for the next pass.
    pub async fn run_once(&self, registration_id: Option<Uuid>) -> LtiResult<SyncSummary> {
        let registration_ids = match registration_id {
            Some(id) => vec![id],
            None => {
                let mut conn = self.pool.acquire().await?;
                lti_scores::get_registrations_with_work(&mut conn).await?
            }
        };
        let mut platforms = futures::stream::iter(registration_ids)
            .map(|id| async move { (id, self.serve_platform(id).await) })
            .buffer_unordered(PLATFORMS_AT_ONCE);
        let mut summary = SyncSummary::default();
        while let Some((registration_id, result)) = platforms.next().await {
            match result {
                Ok(of_platform) => summary.add(of_platform),
                Err(err) => {
                    tracing::error!(%registration_id, "Sending scores to a platform failed: {err}");
                }
            }
        }
        Ok(summary)
    }

    async fn serve_platform(&self, registration_id: Uuid) -> LtiResult<SyncSummary> {
        let mut summary = SyncSummary::default();
        // Open for the whole pass, because it holds the lock.
        let mut lock = self.pool.begin().await?;
        if !lti_scores::try_lock_platform(&mut lock, registration_id).await? {
            lock.rollback().await?;
            return Ok(summary);
        }
        let started = Instant::now();
        while started.elapsed() < PASS_DURATION {
            let mut conn = self.pool.acquire().await?;
            lti_score_changes::merge(&mut conn, registration_id).await?;
            // One that is deleted or not active has only its notes taken.
            let Some(registration) =
                lti_platform_registrations::get_by_id(&mut conn, registration_id)
                    .await
                    .optional()?
                    .filter(|registration| registration.state == LtiRegistrationState::Active)
            else {
                break;
            };
            if self
                .client
                .blocked_until(&mut conn, registration_id)
                .await?
                .is_some()
            {
                break;
            }
            let Some(due) = lti_scores::get_next_due(&mut conn, registration_id).await? else {
                break;
            };
            drop(conn);
            match self.look_isolated(registration, due).await? {
                Look::Sent => summary.sent += 1,
                Look::Rested => summary.rested += 1,
                Look::Failed => summary.failed += 1,
                Look::GivenUp => summary.given_up += 1,
                Look::Postponed => {}
            }
        }
        lock.rollback().await?;
        Ok(summary)
    }

    /// Runs in a task of its own, so that a panic fails this score and not the whole syncer.
    async fn look_isolated(
        &self,
        registration: LtiPlatformRegistration,
        due: DueScore,
    ) -> LtiResult<Look> {
        let (syncer, looked_at) = (self.clone(), due.clone());
        let result =
            tokio::spawn(async move { syncer.look(&registration, &looked_at).await }).await;
        let error = match result {
            Ok(Ok(look)) => return Ok(look),
            Ok(Err(err)) => err.to_string(),
            Err(err) => err.to_string(),
        };
        tracing::error!(score_id = %due.id, "Sending an LTI score failed: {error}");
        let failure = RequestFailure {
            cause: FailureCause::Request,
            message: INTERNAL_ERROR.to_string(),
            http_status: None,
        };
        self.fail(&due, &failure).await
    }

    async fn look(
        &self,
        registration: &LtiPlatformRegistration,
        due: &DueScore,
    ) -> LtiResult<Look> {
        let mut conn = self.pool.acquire().await?;
        let score = match self.decide(&mut conn, registration, due).await? {
            Decision::Send(score) => score,
            Decision::NotSending => {
                let until = next_day(Utc::now());
                return rest(&mut conn, due, LtiScoreStatus::Nothing, until).await;
            }
            Decision::Rest { status, until } => {
                drop(conn);
                return self.check_early(registration, due, status, until).await;
            }
        };
        let link = lti_platform_resource_links::get_by_id(&mut conn, due.resource_link_id).await?;
        // Not held during a request, which may take long.
        drop(conn);
        let column = match line_items::ensure(&self.pool, &self.client, registration, &link).await {
            Ok(column) => column,
            Err(error) => return self.wait_for_check(registration, due, error).await,
        };
        let mut conn = self.pool.acquire().await?;
        let now = Utc::now().trunc_subsecs(6);
        let (url, sub) = match (column, &due.sub) {
            (Column::Usable { url }, Some(sub)) => (url, sub),
            // Merged after the score is sent, the note about the line item would undo the result.
            (Column::JustConfirmed, _) => return Ok(Look::Postponed),
            // Everyone's scores are looked at when one is found.
            (Column::Unusable, _) => {
                return rest(&mut conn, due, LtiScoreStatus::Waiting, next_day(now)).await;
            }
            (Column::Missing, _) | (_, None) => {
                return rest(&mut conn, due, LtiScoreStatus::Nothing, next_day(now)).await;
            }
        };
        let digest = digest(&url, sub, &score);
        if due.sent_digest.as_ref() == Some(&digest) {
            return rest(&mut conn, due, LtiScoreStatus::Sent, next_day(now)).await;
        }
        let has_points = score.points.is_some();
        if !lti_scores::expect_send(&mut conn, due.id, has_points).await? {
            return Ok(Look::Rested);
        }
        drop(conn);
        let time = score_time(due.sent_at, now);
        // Platforms may refuse a time that is still ahead.
        if let Ok(ahead) = (time - Utc::now()).to_std() {
            tokio::time::sleep(ahead.min(MIN_TIME_BETWEEN_SCORES)).await;
        }
        let message = score.into_message(sub.clone().into(), time);
        let result =
            ags_client::post_score(&self.client, registration, due.id, &url, &message).await;

        let mut conn = self.pool.acquire().await?;
        let failure = match result {
            Ok(()) => {
                let accepted = AcceptedScore {
                    digest: &digest,
                    timestamp: message.timestamp,
                    has_points,
                };
                lti_scores::accepted(&mut conn, due.id, accepted, next_day(now)).await?;
                lti_delivery_pauses::end(&mut conn, registration.id, Some(link.id)).await?;
                return Ok(Look::Sent);
            }
            Err(RequestError::Postponed { .. }) => return Ok(Look::Postponed),
            Err(RequestError::Internal(err)) => return Err(err),
            Err(RequestError::Failed(failure)) => failure,
            Err(RequestError::NotOnPlatform) => not_on_platform(),
        };
        if failure.cause == FailureCause::NotFound {
            lti_platform_resource_links::doubt_line_item(&mut conn, link.id, &url).await?;
        }
        if failure.cause != FailureCause::Platform && failure.answer_to_score().is_some() {
            // It works, whatever it thinks of this score.
            lti_delivery_pauses::end(&mut conn, registration.id, None).await?;
        }
        match failure.cause {
            FailureCause::Platform => {
                self.count_failure(&mut conn, registration.id, None, FAILURES_BEFORE_PAUSE)
                    .await?;
            }
            // Staff who try a course before it opens must not hold back learners.
            FailureCause::NotFound | FailureCause::Request | FailureCause::Final => {
                if due.is_learner {
                    self.count_failure(
                        &mut conn,
                        registration.id,
                        Some(link.id),
                        FAILURES_BEFORE_PAUSE,
                    )
                    .await?;
                }
            }
        }
        drop(conn);
        self.fail(due, &failure).await
    }

    /// Checks the line item although no score is ready, so that staff see a wrong one early. Every launch
    /// makes a score due, so this follows soon after one.
    async fn check_early(
        &self,
        registration: &LtiPlatformRegistration,
        due: &DueScore,
        status: LtiScoreStatus,
        until: DateTime<Utc>,
    ) -> LtiResult<Look> {
        let mut conn = self.pool.acquire().await?;
        let link = lti_platform_resource_links::get_by_id(&mut conn, due.resource_link_id).await?;
        if !line_items::is_check_due(&link, Utc::now()) {
            return rest(&mut conn, due, status, until).await;
        }
        // Not held during a request, which may take long.
        drop(conn);
        let checked = line_items::ensure(&self.pool, &self.client, registration, &link).await;
        let mut conn = self.pool.acquire().await?;
        let is_down = match checked {
            // The note about the new line item makes this score due again anyway.
            Ok(Column::JustConfirmed) => return Ok(Look::Postponed),
            Ok(Column::Usable { .. } | Column::Unusable | Column::Missing) => {
                return rest(&mut conn, due, status, until).await;
            }
            Err(RequestError::Postponed { .. }) => return Ok(Look::Postponed),
            Err(RequestError::Internal(err)) => {
                tracing::error!(resource_link_id = %link.id, "Checking an LTI line item early failed: {err}");
                false
            }
            Err(RequestError::Failed(failure)) => failure.cause == FailureCause::Platform,
            Err(RequestError::NotOnPlatform) => false,
        };
        // The link is not paused, because that would hold back a score that becomes ready.
        if is_down {
            self.count_failure(&mut conn, registration.id, None, FAILURES_BEFORE_PAUSE)
                .await?;
        }
        // A little later than the wait, or the clocks could make the look come too early for a check.
        let recheck_at = Utc::now() + line_items::UNANSWERED_RECHECKED_AFTER + Duration::minutes(1);
        rest(&mut conn, due, status, until.min(recheck_at)).await
    }

    /// Computes the score and decides whether the platform should have it. Makes no requests.
    /// A score without points is sent only once, because each one clears a grade that staff have typed.
    async fn decide(
        &self,
        conn: &mut PgConnection,
        registration: &LtiPlatformRegistration,
        due: &DueScore,
    ) -> LtiResult<Decision> {
        let now = Utc::now();
        let nothing = Decision::Rest {
            status: LtiScoreStatus::Nothing,
            until: next_day(now),
        };
        if due.sub.is_none() || due.is_stopped {
            return Ok(Decision::NotSending);
        }
        let Some(report_mode) = get_report_mode(conn, due.target, registration.id).await? else {
            return Ok(Decision::NotSending);
        };
        let outcome = self
            .source
            .score(conn, &due.target, report_mode, due.user_id)
            .await?;
        // Points on the platform go only if something happened here that removes them.
        let may_clear = due.may_clear && due.may_have_points;
        Ok(match outcome {
            // Whatever else ends the hold is noted.
            ScoreOutcome::Hold { until } => Decision::Rest {
                status: LtiScoreStatus::Waiting,
                until: until.map_or(next_day(now), |until| until.min(next_day(now))),
            },
            ScoreOutcome::Nothing if may_clear => Decision::Send(LearnerScore {
                points: None,
                activity_progress: ActivityProgress::Initialized,
                grading_progress: GradingProgress::NotReady,
            }),
            ScoreOutcome::Nothing if due.sent_at.is_none() => nothing,
            ScoreOutcome::KeepOr(score) if !has_been_told(due) => Decision::Send(score),
            // Staff may have typed a grade since the platform was told that there are no points.
            ScoreOutcome::Send(score)
                if score.points.is_some() || may_clear || !has_been_told(due) =>
            {
                Decision::Send(score)
            }
            ScoreOutcome::Nothing | ScoreOutcome::Send(_) | ScoreOutcome::KeepOr(_) => {
                Decision::Rest {
                    status: LtiScoreStatus::Sent,
                    until: next_day(now),
                }
            }
        })
    }

    /// The link has no line item in use, and the one that a launch named could not be checked. None of its
    /// scores can go anywhere, so the link waits and not only this score.
    async fn wait_for_check(
        &self,
        registration: &LtiPlatformRegistration,
        due: &DueScore,
        error: RequestError,
    ) -> LtiResult<Look> {
        let failure = match error {
            RequestError::Postponed { .. } => return Ok(Look::Postponed),
            RequestError::Internal(err) => return Err(err),
            RequestError::Failed(failure) => failure,
            RequestError::NotOnPlatform => not_on_platform(),
        };
        tracing::warn!(resource_link_id = %due.resource_link_id, "Checking an LTI line item failed: {}", failure.message);
        let mut conn = self.pool.acquire().await?;
        if failure.cause == FailureCause::Platform {
            self.count_failure(&mut conn, registration.id, None, FAILURES_BEFORE_PAUSE)
                .await?;
        }
        let link_id = Some(due.resource_link_id);
        self.count_failure(&mut conn, registration.id, link_id, 1)
            .await?;
        Ok(Look::Postponed)
    }

    /// Pauses the link, or the platform without one, from the `threshold`th failure in a row on.
    async fn count_failure(
        &self,
        conn: &mut PgConnection,
        registration_id: Uuid,
        link_id: Option<Uuid>,
        threshold: i32,
    ) -> LtiResult<()> {
        let failures = lti_delivery_pauses::add_failure(conn, registration_id, link_id).await?;
        if let Some(pause) = pause_after(failures, threshold, self.first_pause) {
            tracing::warn!(%registration_id, ?link_id, failures, "Paused sending scores to a platform or link that keeps failing.");
            lti_delivery_pauses::pause(conn, registration_id, link_id, Utc::now() + pause).await?;
        }
        Ok(())
    }

    /// Schedules the next attempt or gives up.
    async fn fail(&self, due: &DueScore, failure: &RequestFailure) -> LtiResult<Look> {
        let retry = plan_retry(due, failure.cause, Utc::now(), self.give_up_after);
        if retry.at.is_none() {
            tracing::warn!(score_id = %due.id, "Gave up on an LTI score: {}", failure.message);
        }
        let mut conn = self.pool.acquire().await?;
        let failed = ScoreFailure {
            message: &failure.message,
            http_status: failure.answer_to_score(),
            failing_since: retry.failing_since,
            retry_at: retry.at,
        };
        lti_scores::failed(&mut conn, due.id, failed).await?;
        Ok(match retry.at {
            Some(_) => Look::Failed,
            None => Look::GivenUp,
        })
    }
}

async fn rest(
    conn: &mut PgConnection,
    due: &DueScore,
    status: LtiScoreStatus,
    until: DateTime<Utc>,
) -> LtiResult<Look> {
    lti_scores::rest(conn, due.id, status, until).await?;
    Ok(Look::Rested)
}

/// The address is checked again before the next score, but this one is not on the platform's site now.
fn not_on_platform() -> RequestFailure {
    RequestFailure {
        cause: FailureCause::NotFound,
        message: NOT_ON_PLATFORM.to_string(),
        http_status: None,
    }
}

/// Whether the platform has accepted anything about the learner, or may have.
fn has_been_told(due: &DueScore) -> bool {
    due.sent_at.is_some() || due.may_have_points
}

fn next_day(now: DateTime<Utc>) -> DateTime<Utc> {
    backoff::next_attempt_at(now, Duration::days(1).num_seconds(), DAILY_JITTER_SECS)
}

/// Some platforms keep whole seconds and refuse a score whose second is not later than the last one's.
fn score_time(last_accepted: Option<DateTime<Utc>>, now: DateTime<Utc>) -> DateTime<Utc> {
    last_accepted.map_or(now, |last| now.max(last + MIN_TIME_BETWEEN_SCORES))
}

/// Everything that makes the platform's grade another one. Never of the request's body, which a release can
/// change without changing any score.
fn digest(line_item_url: &str, sub: &DbSecret, score: &LearnerScore) -> String {
    let parts = json!([
        line_item_url,
        sub.expose_secret(),
        score.points.map(|points| [points.given, points.maximum]),
        score.activity_progress,
        score.grading_progress,
    ]);
    stable_digest(&[parts.to_string().as_bytes()])
}

/// The pause after this many failures in a row, doubling from the `threshold`th on.
fn pause_after(failures: i32, threshold: i32, first_pause: Duration) -> Option<Duration> {
    if failures < threshold {
        return None;
    }
    let secs = backoff::exponential_backoff_secs(
        first_pause.num_seconds(),
        MAX_PAUSE.num_seconds(),
        failures - threshold,
    );
    Some(Duration::seconds(secs))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Retry {
    /// `None` gives up.
    at: Option<DateTime<Utc>>,
    failing_since: Option<DateTime<Utc>>,
}

/// A score is given up when an attempt fails `give_up_after` its first failure. Failures of the whole
/// platform do not count towards that, so an outage gives up nothing.
fn plan_retry(
    due: &DueScore,
    cause: FailureCause,
    now: DateTime<Utc>,
    give_up_after: Duration,
) -> Retry {
    let delay =
        backoff::exponential_backoff_secs(BASE_BACKOFF_SECS, MAX_BACKOFF_SECS, due.failure_count);
    let backed_off = backoff::next_attempt_at(now, delay, JITTER_SECS);
    let since = due.failing_since.unwrap_or(now);
    let give_up_at = since + give_up_after;
    // Platforms refuse the scores of anyone who is not a learner, and always will.
    let is_hopeless = match cause {
        FailureCause::Platform => {
            return Retry {
                at: Some(backed_off),
                failing_since: due.failing_since,
            };
        }
        FailureCause::Final => true,
        FailureCause::Request => !due.is_learner,
        FailureCause::NotFound => false,
    };
    Retry {
        at: (!is_hopeless && now < give_up_at).then(|| backed_off.min(give_up_at)),
        failing_since: Some(since),
    }
}

/// What the publication that covers the target sends to the platform, or `None` if it sends no scores.
async fn get_report_mode(
    conn: &mut PgConnection,
    target: LtiTarget,
    registration_id: Uuid,
) -> LtiResult<Option<LtiReportMode>> {
    // An exam's page belongs to neither, so its points cannot leave through a page link.
    let Some(content) = ScoredContent::of_target(conn, target).await? else {
        return Ok(None);
    };
    Ok(match content {
        ScoredContent::Exam(exam_id) => {
            lti_exam_publications::get_by_exam_and_registration(conn, exam_id, registration_id)
                .await?
                .filter(|publication| publication.grade_sync)
                .map(|_| LtiReportMode::Points)
        }
        ScoredContent::Course { language_group } => {
            lti_course_publications::get_by_course_language_group_and_registration(
                conn,
                language_group,
                registration_id,
            )
            .await?
            .filter(|publication| publication.grade_sync)
            .map(|publication| match target {
                LtiTarget::Content(CourseContent::Course { .. }) => publication.report_mode,
                LtiTarget::Exam(_)
                | LtiTarget::Content(
                    CourseContent::Chapter(_)
                    | CourseContent::Page(_)
                    | CourseContent::Exercise { .. },
                ) => LtiReportMode::Points,
            })
        }
    })
}

#[cfg(test)]
mod tests;
