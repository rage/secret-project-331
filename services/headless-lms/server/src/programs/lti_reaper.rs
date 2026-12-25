//! Removes LTI data that has outlived its purpose. Runs once and exits.

use chrono::{DateTime, Duration, Utc};
use headless_lms_base::config::ApplicationConfiguration;
use headless_lms_models::lti::{
    lti_access_tokens, lti_launches, lti_score_changes, lti_scores, lti_service_calls,
    lti_tool_score_log_entries, lti_user_links,
};
use sqlx::PgConnection;

use crate::config::{database_pool::DatabasePoolConfig, program_config::ProgramConfig};
use crate::setup_tracing;

/// Small enough that one delete never holds its locks for long.
const BATCH_SIZE: i64 = 1000;

/// The syncer takes changes within seconds, so an older one means that it is not running.
const MAX_CHANGE_AGE: Duration = Duration::hours(1);

/// The tables deleted in batches after `LTI_RETENTION_DAYS`: a new one is a variant here and in
/// `delete_batch`. A table whose own query removes everything at once is one call in `reap`.
#[derive(Debug, Clone, Copy)]
enum Retained {
    Launches,
    ServiceCalls,
    ToolScoreLog,
}

impl Retained {
    const ALL: [Self; 3] = [Self::Launches, Self::ServiceCalls, Self::ToolScoreLog];

    async fn delete_batch(
        self,
        conn: &mut PgConnection,
        cutoff: DateTime<Utc>,
        limit: i64,
    ) -> anyhow::Result<u64> {
        Ok(match self {
            Self::Launches => lti_launches::delete_older_than(conn, cutoff, limit).await?,
            Self::ServiceCalls => lti_service_calls::delete_older_than(conn, cutoff, limit).await?,
            Self::ToolScoreLog => {
                lti_tool_score_log_entries::delete_older_than(conn, cutoff, limit).await?
            }
        })
    }
}

/// Removes what has expired. Also runs with LTI disabled.
pub async fn main() -> anyhow::Result<()> {
    ProgramConfig::ensure_default_rust_log_for_workers();
    setup_tracing()?;
    // Runs with LTI disabled too: what was stored while it was on still expires.
    let config = ApplicationConfiguration::try_from_env()?.lti_configuration;
    let pool = DatabasePoolConfig::WORKER
        .connect(&ProgramConfig::database_url_with_default())
        .await?;
    let mut conn = pool.acquire().await?;
    reap(&mut conn, config.retention, BATCH_SIZE).await
}

/// When the oldest score change that has waited too long was recorded. Such changes are only reported,
/// because the syncer still needs them.
async fn get_overdue_change_time(conn: &mut PgConnection) -> anyhow::Result<Option<DateTime<Utc>>> {
    let oldest = lti_score_changes::get_oldest_time(conn).await?;
    Ok(oldest.filter(|oldest| Utc::now() - *oldest > MAX_CHANGE_AGE))
}

/// Outside a transaction every batch commits by itself.
async fn reap(conn: &mut PgConnection, retention: Duration, batch_size: i64) -> anyhow::Result<()> {
    if let Some(oldest) = get_overdue_change_time(conn).await? {
        warn!(%oldest, "LTI score changes are not being taken. Is LTI off or the syncer stopped?");
    }
    let removed = lti_scores::delete_of_deleted_users(conn).await?;
    info!(removed, "Removed LTI scores of deleted accounts.");
    let cutoff = Utc::now() - retention;
    for table in Retained::ALL {
        let mut removed = 0;
        loop {
            let batch = table.delete_batch(conn, cutoff, batch_size).await?;
            removed += batch;
            if batch < batch_size.unsigned_abs() {
                break;
            }
        }
        info!(?table, removed, "Removed expired LTI rows.");
    }
    let removed = lti_access_tokens::delete_expired(conn).await?;
    info!(removed, "Removed expired LTI access tokens.");
    let retention_days = i32::try_from(retention.num_days())?;
    let removed = lti_user_links::delete_expired(conn, retention_days).await?;
    info!(removed, "Removed expired LTI account links.");
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use headless_lms_models::lti::lti_launches::{
        LtiLaunchFilters, LtiLaunchOutcome, NewLtiLaunch,
    };
    use headless_lms_models::lti::lti_score_changes::ScoreChangeKind;
    use headless_lms_models::lti::lti_service_calls::{LtiPlatformService, NewLtiServiceCall};
    use headless_lms_models::lti::lti_tool_score_log_entries::NewLtiToolScoreLogEntry;
    use headless_lms_models::lti::{LtiRole, target::LtiTarget, user_data};
    use headless_lms_models::test_helper::*;
    use uuid::Uuid;

    use super::*;

    #[tokio::test]
    async fn removes_what_has_expired_and_keeps_the_rest() {
        insert_data!(:tx, :user);
        let registration = insert_lti_platform_registration(tx.as_mut()).await.id;
        let now = Utc::now();
        let cutoff = now - Duration::days(180);
        let old = cutoff - Duration::days(1);

        let launch = NewLtiLaunch {
            role: LtiRole::Tool,
            registration_id: Some(registration),
            deployment_id: None,
            message_type: None,
            target: None,
            outcome: LtiLaunchOutcome::Succeeded,
            error_code: None,
            error_detail: None,
            user_id: Some(user),
            claims: None,
        };
        let mut old_launches = Vec::new();
        for _ in 0..3 {
            old_launches.push(lti_launches::record(tx.as_mut(), launch).await.unwrap());
        }
        let fresh_launch = lti_launches::record(tx.as_mut(), launch).await.unwrap();
        for id in &old_launches {
            lti_launches::set_created_at_for_testing(tx.as_mut(), *id, old)
                .await
                .unwrap();
        }

        let mut calls = Vec::new();
        for started_at in [old, now] {
            let call = NewLtiServiceCall {
                lti_platform_registration_id: registration,
                lti_score_id: None,
                service: LtiPlatformService::Token,
                http_method: "POST",
                url: "https://moodle.example.com/token",
                http_status: Some(200),
                duration_ms: 5,
                succeeded: true,
                error_message: None,
                started_at,
            };
            calls.push(
                lti_service_calls::insert(tx.as_mut(), call)
                    .await
                    .unwrap()
                    .id,
            );
        }

        reap(tx.as_mut(), Duration::days(180), 2).await.unwrap();
        let filters = LtiLaunchFilters {
            registration_id: Some(registration),
            ..Default::default()
        };
        let kept = lti_launches::get_page(tx.as_mut(), &filters, 10, 0).await;
        let kept: Vec<Uuid> = kept.unwrap().iter().map(|launch| launch.id).collect();
        assert_eq!(kept, [fresh_launch]);
        let kept = lti_service_calls::get_page(tx.as_mut(), Some(registration), false, 10, 0).await;
        let kept: Vec<Uuid> = kept.unwrap().iter().map(|call| call.id).collect();
        assert_eq!(kept, [calls[1]]);
    }

    #[tokio::test]
    async fn an_old_removal_of_a_link_expires() {
        insert_data!(:tx, :user);
        let registration = insert_lti_platform_registration(tx.as_mut()).await.id;
        let mut links = Vec::new();
        for (sub, days_ago) in [("1", 181), ("2", 179)] {
            let link = lti_user_links::insert(tx.as_mut(), registration, &sub.into(), user).await;
            let id = link.unwrap().id;
            let deleted_at = Utc::now() - Duration::days(days_ago);
            lti_user_links::set_deleted_at_for_testing(tx.as_mut(), id, deleted_at)
                .await
                .unwrap();
            links.push(id);
        }
        let live = lti_user_links::insert(tx.as_mut(), registration, &"3".into(), user).await;
        links.push(live.unwrap().id);

        reap(tx.as_mut(), Duration::days(180), BATCH_SIZE)
            .await
            .unwrap();
        let kept =
            lti_user_links::get_by_registration_including_removed(tx.as_mut(), registration).await;
        let kept: HashSet<Uuid> = kept.unwrap().iter().map(|link| link.id).collect();
        assert_eq!(kept, HashSet::from([links[1], links[2]]));
    }

    #[tokio::test]
    async fn only_scores_of_deleted_accounts_go() {
        insert_data!(:tx, user: deleted);
        insert_data!(tx: tx; user: other);
        let registration = insert_lti_platform_registration(tx.as_mut()).await.id;
        let users = [deleted, other];
        let link = insert_opened_lti_platform_link(
            tx.as_mut(),
            registration,
            LtiTarget::Exam(Uuid::new_v4()),
            &users,
        )
        .await;
        let changed = ScoreChangeKind::Changed;
        lti_score_changes::link_changed(tx.as_mut(), link, None, changed)
            .await
            .unwrap();
        lti_score_changes::merge(tx.as_mut(), registration)
            .await
            .unwrap();
        headless_lms_models::users::mark_deleted_for_testing(tx.as_mut(), deleted)
            .await
            .unwrap();
        reap(tx.as_mut(), Duration::days(-1), BATCH_SIZE)
            .await
            .unwrap();
        for (user, expected) in [(deleted, 0), (other, 1)] {
            let rows = user_data::count_rows_by_table(tx.as_mut(), user)
                .await
                .unwrap();
            assert!(rows.contains(&("lti_scores".to_string(), expected)));
        }
    }

    #[tokio::test]
    async fn changes_that_wait_too_long_are_reported_and_kept() {
        insert_data!(:tx, :user);
        let registration = insert_lti_platform_registration(tx.as_mut()).await.id;
        let link = insert_lti_platform_resource_link(
            tx.as_mut(),
            registration,
            LtiTarget::Exam(Uuid::new_v4()),
        )
        .await
        .id;
        for (minutes, is_overdue) in [(50, false), (70, true)] {
            let created_at = Utc::now() - Duration::minutes(minutes);
            let (user, kind) = (Some(user), ScoreChangeKind::Changed);
            lti_score_changes::insert_for_testing(tx.as_mut(), link, user, kind, created_at)
                .await
                .unwrap();
            let overdue = get_overdue_change_time(tx.as_mut()).await.unwrap();
            assert_eq!(overdue.is_some(), is_overdue);
        }
        reap(tx.as_mut(), Duration::days(-1), BATCH_SIZE)
            .await
            .unwrap();
        let kept = lti_score_changes::get_all(tx.as_mut()).await.unwrap();
        assert_eq!(kept.len(), 2);
    }

    #[tokio::test]
    async fn the_log_of_tool_scores_expires() {
        insert_data!(:tx, :user, :org, :course, instance: _instance, course_module: _module, chapter: _chapter, page: _page, :exercise);
        let tool = insert_lti_tool_registration(tx.as_mut()).await.id;
        let placement = insert_lti_tool_exercise_link(tx.as_mut(), tool, course, Some(exercise))
            .await
            .id;
        let old = Utc::now() - Duration::days(181);
        for (outcome, received_at) in [("locked", old), ("too_late", Utc::now())] {
            let entry = NewLtiToolScoreLogEntry {
                lti_tool_resource_link_id: placement,
                user_id: Some(user),
                outcome,
                tool_timestamp: old,
                score_given: Some(1.0),
                score_maximum: Some(1.0),
                received_at,
            };
            lti_tool_score_log_entries::record(tx.as_mut(), entry)
                .await
                .unwrap();
        }
        reap(tx.as_mut(), Duration::days(180), BATCH_SIZE)
            .await
            .unwrap();
        let log = lti_tool_score_log_entries::get_page(tx.as_mut(), course, placement, 10, 0)
            .await
            .unwrap()
            .unwrap();
        let outcomes: Vec<String> = log.into_iter().map(|row| row.outcome).collect();
        assert_eq!(outcomes, ["too_late"]);
    }
}
