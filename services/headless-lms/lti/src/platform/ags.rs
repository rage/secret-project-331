//! Line items and scores of a tool's exercises.
//!
//! An exercise that uses a tool has one line item, which has the id of the exercise's link. A tool
//! cannot make its own.

use std::collections::HashMap;

use chrono::{DateTime, TimeDelta, Utc};
use headless_lms_base::config::ApplicationConfiguration;
use headless_lms_models::error::TryToOptional;
use headless_lms_models::exercises::{self, Exercise};
use headless_lms_models::library::grading::ExternalScoreLock;
use headless_lms_models::lti::lti_tool_resource_links::{self, LtiToolResourceLink};
use headless_lms_models::lti::lti_tool_score_log_entries::{self, NewLtiToolScoreLogEntry};
use headless_lms_models::lti::{lti_tool_resource_link_users, lti_tool_user_ids};
use headless_lms_utils::error::util_error::UtilError;
use secrecy::{ExposeSecret, SecretString};
use serde::Deserialize;
use sqlx::{Connection, PgConnection};
use tracing::error;
use url::Url;
use uuid::Uuid;

use super::exercise::{self, ScoredExercise, ToolScoreOutcome, ToolScoreRefusal};
use super::{links, urls};
use crate::error::LtiResult;
use crate::protocol::ags::{LineItem, ReceivedScore};
use crate::protocol::external_id::ExternalId;

/// The largest page, and the size when the tool names none.
const MAX_PAGE_SIZE: u32 = 500;
/// A score dated further ahead is refused, because it would block the scores after it.
const MAX_CLOCK_LEAD: TimeDelta = TimeDelta::minutes(5);

/// One page of a container.
pub struct Page<T> {
    pub items: Vec<T>,
    /// `None` on the last page.
    pub next: Option<Url>,
}

/// The filters and the paging of a request for the line items of a course.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct LineItemQuery {
    pub resource_link_id: Option<String>,
    /// No line item has one, nor a tag: those are for line items that a tool makes itself.
    pub resource_id: Option<String>,
    pub tag: Option<String>,
    pub limit: Option<u32>,
    /// Ours, from the link to the next page.
    pub after: Option<Uuid>,
}

/// One page of the tool's line items in the course. `None` must become a 404: the tool is not in
/// the course, or there is no such course.
pub async fn line_items_page(
    conn: &mut PgConnection,
    app_conf: &ApplicationConfiguration,
    tool_registration_id: Uuid,
    course_id: Uuid,
    query: &LineItemQuery,
) -> LtiResult<Option<Page<LineItem>>> {
    let mut links = links::links_giving_access(conn, tool_registration_id, course_id).await?;
    if links.is_empty() {
        return Ok(None);
    }
    links.retain(|link| {
        let wanted_link = query.resource_link_id.as_ref();
        link.has_line_item()
            && wanted_link.is_none_or(|id| *id == link.id.to_string())
            && query.after.is_none_or(|after| link.id > after)
            && query.resource_id.is_none()
            && query.tag.is_none()
    });
    links.sort_by_key(|link| link.id);

    let size = query.limit.unwrap_or(MAX_PAGE_SIZE).clamp(1, MAX_PAGE_SIZE) as usize;
    let has_more = links.len() > size;
    links.truncate(size);
    let next = match links.last() {
        Some(last) if has_more => Some(next_page_url(app_conf, course_id, query.limit, last.id)?),
        _ => None,
    };
    let ids: Vec<Uuid> = links.iter().filter_map(|link| link.exercise_id).collect();
    let exercises: HashMap<Uuid, Exercise> =
        exercises::get_course_exercises_by_ids(conn, course_id, &ids)
            .await?
            .into_iter()
            .map(|exercise| (exercise.id, exercise))
            .collect();
    let items = links
        .iter()
        .filter_map(|link| {
            let exercise = exercises.get(&link.exercise_id?)?;
            Some(to_message(app_conf, link, exercise))
        })
        .collect();
    Ok(Some(Page { items, next }))
}

/// The next page keeps the limit. No filter leaves more than one line item.
fn next_page_url(
    app_conf: &ApplicationConfiguration,
    course_id: Uuid,
    limit: Option<u32>,
    after: Uuid,
) -> LtiResult<Url> {
    let mut url = Url::parse(&urls::ags_lineitems(app_conf, course_id)).map_err(UtilError::from)?;
    url.query_pairs_mut()
        .extend_pairs(limit.map(|limit| ("limit", limit.to_string())))
        .append_pair("after", &after.to_string());
    Ok(url)
}

/// The line item. `None` must become a 404.
pub async fn line_item(
    conn: &mut PgConnection,
    app_conf: &ApplicationConfiguration,
    tool_registration_id: Uuid,
    line_item_id: Uuid,
) -> LtiResult<Option<LineItem>> {
    let Some(link) = own_link(conn, tool_registration_id, line_item_id).await? else {
        return Ok(None);
    };
    if !links::gives_access(conn, &link).await? {
        return Ok(None);
    }
    let Some(scored) = ScoredExercise::of_link(conn, link).await? else {
        return Ok(None);
    };
    Ok(Some(to_message(app_conf, &scored.link, &scored.exercise)))
}

/// Applies a score message unless a newer one has come. `now` is the time of receipt. Answer
/// `NotFound`, `UnknownLearner`, `NotLaunched` and `NotInCourse` alike, so that a tool cannot find out
/// who exists.
pub async fn receive_score(
    conn: &mut PgConnection,
    tool_registration_id: Uuid,
    line_item_id: Uuid,
    score: &ReceivedScore,
    now: DateTime<Utc>,
) -> LtiResult<ToolScoreOutcome> {
    use ToolScoreOutcome::*;

    let Some(link) = own_link(conn, tool_registration_id, line_item_id).await? else {
        return Ok(Refused(ToolScoreRefusal::NotFound));
    };
    let is_plausible_time =
        score.timestamp <= now + MAX_CLOCK_LEAD && score.timestamp >= DateTime::UNIX_EPOCH;
    let user_id = user_for(conn, tool_registration_id, &score.user_id).await?;
    let outcome = match user_id {
        // Alike for known and unknown learners.
        _ if !is_plausible_time => Refused(ToolScoreRefusal::InvalidTimestamp),
        None => Refused(ToolScoreRefusal::UnknownLearner),
        Some(user_id) => receive_for_learner(conn, link, user_id, score, now).await?,
    };
    let is_logged = match outcome {
        Recorded | Unchanged => false,
        NotFinal => exercise::is_submitted(score),
        Cleared | OverriddenByTeacher | NotNewer | DroppedByReset | Refused(_) => true,
    };
    if is_logged {
        let entry = NewLtiToolScoreLogEntry {
            lti_tool_resource_link_id: line_item_id,
            user_id,
            outcome: outcome.as_str(),
            tool_timestamp: score.timestamp.max(DateTime::UNIX_EPOCH),
            score_given: score.score_given,
            score_maximum: score.score_maximum,
            received_at: now,
        };
        log(conn, entry).await;
    }
    Ok(outcome)
}

async fn receive_for_learner(
    conn: &mut PgConnection,
    link: LtiToolResourceLink,
    user_id: Uuid,
    score: &ReceivedScore,
    now: DateTime<Utc>,
) -> LtiResult<ToolScoreOutcome> {
    let Some(scored) = ScoredExercise::of_link(conn, link).await? else {
        return Ok(ToolScoreOutcome::Refused(ToolScoreRefusal::NotFound));
    };
    if let Some(refusal) = scored.refusal_for(conn, user_id).await? {
        return Ok(ToolScoreOutcome::Refused(refusal));
    }
    let link_id = scored.link.id;
    let time = score.timestamp;
    // The tool's word, as long as it is possible. Some tools send the start of an epoch for no time.
    let claimed_submission = score
        .submitted_at
        .filter(|submitted| *submitted > DateTime::UNIX_EPOCH && *submitted <= time.min(now));
    if !exercise::is_final(score) {
        let submitted_at =
            exercise::is_submitted(score).then_some(claimed_submission.unwrap_or(now));
        let is_current = lti_tool_resource_link_users::set_submitted_at(
            conn,
            link_id,
            user_id,
            submitted_at,
            time,
        )
        .await?;
        return Ok(if is_current {
            ToolScoreOutcome::NotFinal
        } else {
            ToolScoreOutcome::NotNewer
        });
    }

    let mut tx = conn.begin().await?;
    // First, or a score that waits behind another one would miss a reset that ends meanwhile.
    let lock = scored.lock_state(&mut tx, user_id).await?;
    let Some(submitted_at) =
        lti_tool_resource_link_users::take_newer_score(&mut tx, link_id, user_id, time).await?
    else {
        tx.rollback().await?;
        return Ok(ToolScoreOutcome::NotNewer);
    };
    let outcome = match lock {
        ExternalScoreLock::ResetMeanwhile => ToolScoreOutcome::DroppedByReset,
        ExternalScoreLock::Held(state) => {
            let submitted_at = claimed_submission.or(submitted_at).unwrap_or(now);
            scored
                .apply(&mut tx, user_id, state, score, submitted_at)
                .await?
        }
    };
    // Only a refused score may count when it is sent again.
    if let ToolScoreOutcome::Refused(_) = outcome {
        tx.rollback().await?;
    } else {
        lti_tool_score_log_entries::delete_not_final(&mut tx, link_id, user_id).await?;
        if score.score_given.is_none() {
            // The attempt that was handed in is gone.
            lti_tool_resource_link_users::set_submitted_at(&mut tx, link_id, user_id, None, time)
                .await?;
        }
        tx.commit().await?;
    }
    Ok(outcome)
}

/// Lets staff see that the tool sent something that is not a score message.
pub async fn log_unreadable_score(
    conn: &mut PgConnection,
    tool_registration_id: Uuid,
    line_item_id: Uuid,
    now: DateTime<Utc>,
) -> LtiResult<()> {
    if own_link(conn, tool_registration_id, line_item_id)
        .await?
        .is_some()
    {
        let entry = NewLtiToolScoreLogEntry {
            lti_tool_resource_link_id: line_item_id,
            user_id: None,
            outcome: "unreadable",
            tool_timestamp: now,
            score_given: None,
            score_maximum: None,
            received_at: now,
        };
        log(conn, entry).await;
    }
    Ok(())
}

/// Lets staff see why a learner has no points. A failure here must not make the tool send again.
async fn log(conn: &mut PgConnection, entry: NewLtiToolScoreLogEntry<'_>) {
    let NewLtiToolScoreLogEntry {
        lti_tool_resource_link_id: link_id,
        outcome,
        ..
    } = entry;
    if let Err(error) = lti_tool_score_log_entries::record(conn, entry).await {
        error!(%link_id, outcome, "Logging a tool's score failed: {error}");
    }
}

/// The exercise link that has the line item. `None` must become a 404, whatever the reason.
async fn own_link(
    conn: &mut PgConnection,
    tool_registration_id: Uuid,
    line_item_id: Uuid,
) -> LtiResult<Option<LtiToolResourceLink>> {
    let link = lti_tool_resource_links::get_by_id(conn, line_item_id)
        .await
        .optional()?;
    Ok(link.filter(|link| {
        link.lti_tool_registration_id == tool_registration_id && link.has_line_item()
    }))
}

/// The user behind the tool's id for them.
async fn user_for(
    conn: &mut PgConnection,
    tool_registration_id: Uuid,
    sub: &SecretString,
) -> LtiResult<Option<Uuid>> {
    if ExternalId::try_from(sub.expose_secret()).is_err() {
        return Ok(None);
    }
    Ok(lti_tool_user_ids::user_for(conn, tool_registration_id, sub).await?)
}

fn to_message(
    app_conf: &ApplicationConfiguration,
    link: &LtiToolResourceLink,
    exercise: &Exercise,
) -> LineItem {
    let label = if exercise.name.trim().is_empty() {
        &link.title
    } else {
        &exercise.name
    };
    LineItem {
        id: Some(urls::ags_lineitem(app_conf, link.id)),
        label: label.clone(),
        // Tools may refuse a maximum of 0.
        score_maximum: f64::from(exercise.score_maximum.max(1)),
        resource_link_id: Some(link.id.to_string()),
        resource_id: None,
        tag: None,
        start_date_time: None,
        end_date_time: None,
        grades_released: None,
    }
}

#[cfg(test)]
mod tests {
    use headless_lms_models::exercises;
    use headless_lms_models::test_helper::{
        backend_pid, exercise_points, recreate_isolated_database, run_until_blocked,
    };

    use super::exercise::tests::{Fixture, fixture, receive, score};
    use super::*;

    /// A fixture in a database of its own: elsewhere, the locks of other tests get in the way.
    struct Setup {
        url: String,
        conn: PgConnection,
        f: Fixture,
        start: DateTime<Utc>,
    }

    impl Setup {
        async fn new(database: &str) -> Self {
            let url = recreate_isolated_database(database).await;
            let mut conn = PgConnection::connect(&url).await.unwrap();
            let f = fixture(&mut conn).await;
            // In whole microseconds, as the database keeps times.
            let now = DateTime::from_timestamp_micros(Utc::now().timestamp_micros()).unwrap();
            Self {
                url,
                conn,
                f,
                start: now - TimeDelta::minutes(10),
            }
        }

        /// A connection and its backend's id.
        async fn connect(&self) -> (PgConnection, i32) {
            let mut conn = PgConnection::connect(&self.url).await.unwrap();
            let pid = backend_pid(&mut conn).await;
            (conn, pid)
        }

        fn time(&self, minutes: i64) -> DateTime<Utc> {
            self.start + TimeDelta::minutes(minutes)
        }

        /// A score of so many percent, dated `minutes` after the start.
        fn message(&self, percent: f64, minutes: i64) -> ReceivedScore {
            ReceivedScore {
                timestamp: self.time(minutes),
                ..score(percent, 100.0)
            }
        }

        async fn send(&self, conn: &mut PgConnection, message: &ReceivedScore) -> ToolScoreOutcome {
            receive(conn, &self.f, message).await
        }

        /// The points, the stored time and the number of dropped scores in the log.
        async fn result(&mut self) -> (Option<f32>, Option<DateTime<Utc>>, i32) {
            let (conn, f) = (&mut self.conn, &self.f);
            let points = exercise_points(conn, f.user, f.exercise).await;
            let launches = lti_tool_resource_link_users::get(conn, f.link.id, f.user)
                .await
                .unwrap()
                .unwrap();
            let log = lti_tool_score_log_entries::get_page(conn, f.course, f.link.id, 10, 0)
                .await
                .unwrap()
                .unwrap();
            let dropped = log.iter().find(|row| row.outcome == "dropped_by_reset");
            (
                points,
                launches.last_score_at,
                dropped.map_or(0, |row| row.times_received),
            )
        }
    }

    const RECORDED: ToolScoreOutcome = ToolScoreOutcome::Recorded;

    /// Two connections: the older score arrives first, but the newer one gets the lock first.
    #[tokio::test]
    async fn an_older_score_that_waited_for_a_newer_one_changes_nothing_unless_that_fails() {
        let mut setup = Setup::new("lti_score_order").await;
        let (mut other, holder_pid) = setup.connect().await;
        let (mut waiting_conn, waiting_pid) = setup.connect().await;
        let (mut observer, _) = setup.connect().await;
        let first = setup.message(10.0, 0);
        assert_eq!(setup.send(&mut waiting_conn, &first).await, RECORDED);

        for (minutes, newer_commits) in [(1, true), (3, false)] {
            let newer = setup.time(minutes + 1);
            let mut holder = other.begin().await.unwrap();
            let link = setup.f.link.id;
            let is_newer = lti_tool_resource_link_users::take_newer_score(
                &mut holder,
                link,
                setup.f.user,
                newer,
            )
            .await
            .unwrap()
            .is_some();
            assert!(is_newer);

            let older = setup.message(50.0, minutes);
            let receipt = {
                let mut waiting = Box::pin(setup.send(&mut waiting_conn, &older));
                run_until_blocked(&mut observer, &mut waiting, waiting_pid, holder_pid).await;
                if newer_commits {
                    holder.commit().await.unwrap();
                } else {
                    holder.rollback().await.unwrap();
                }
                waiting.await
            };
            let (expected, points, stored) = if newer_commits {
                // The other connection took its score without applying it.
                (ToolScoreOutcome::NotNewer, 1.0, newer)
            } else {
                (RECORDED, 5.0, older.timestamp)
            };
            assert_eq!(receipt, expected);
            assert_eq!(setup.result().await, (Some(points), Some(stored), 0));
        }
    }

    #[tokio::test]
    async fn scores_that_waited_for_a_reset_do_not_undo_it() {
        const DROPPED: ToolScoreOutcome = ToolScoreOutcome::DroppedByReset;
        let mut setup = Setup::new("lti_score_reset").await;
        let (mut resetting_conn, resetting_pid) = setup.connect().await;
        let (mut conn, pid) = setup.connect().await;
        let (mut next_conn, next_pid) = setup.connect().await;
        let (mut observer, _) = setup.connect().await;
        let mut dropped = 0;
        // The minutes of the scores in the order in which they reach the lock. The later one stores its
        // time in either order, and an older one after it is not newer.
        for (order, next_receipt) in [([1, 2], DROPPED), ([9, 8], ToolScoreOutcome::NotNewer)] {
            let latest = order[0].max(order[1]);
            let before = setup.message(50.0, latest - 2);
            assert_eq!(setup.send(&mut conn, &before).await, RECORDED);

            let mut resetting = resetting_conn.begin().await.unwrap();
            exercises::reset_exercises_for_selected_users(
                &mut resetting,
                &[(setup.f.user, vec![setup.f.exercise])],
                None,
                setup.f.course,
                None,
            )
            .await
            .unwrap();
            let [message, next_message] = order.map(|minutes| setup.message(80.0, minutes));
            let receipts = {
                let mut waiting = Box::pin(setup.send(&mut conn, &message));
                run_until_blocked(&mut observer, &mut waiting, pid, resetting_pid).await;
                let mut next_waiting = Box::pin(setup.send(&mut next_conn, &next_message));
                run_until_blocked(&mut observer, &mut next_waiting, next_pid, pid).await;
                resetting.commit().await.unwrap();
                tokio::join!(waiting, next_waiting)
            };
            dropped += if next_receipt == DROPPED { 2 } else { 1 };
            let expected = (None, Some(setup.time(latest)), dropped);
            assert_eq!(setup.result().await, expected, "{order:?}");
            assert_eq!(receipts, (DROPPED, next_receipt), "{order:?}");

            // The time was kept, so a retry is not newer.
            for message in [&message, &next_message] {
                assert_eq!(
                    setup.send(&mut conn, message).await,
                    ToolScoreOutcome::NotNewer
                );
            }
            assert_eq!(setup.result().await, expected, "{order:?}");

            let newer = setup.message(25.0, latest + 1);
            assert_eq!(setup.send(&mut conn, &newer).await, RECORDED);
        }
    }
}
