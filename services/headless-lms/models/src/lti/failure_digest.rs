//! What the daily failure mail tells: scores that keep failing or were given up in the last day, links
//! without a line item that may be used, and platforms that keep failing.

use super::lti_platform_resource_links::LtiLineItemProblem;
use crate::prelude::*;

/// Shorter trouble needs no mail.
const PAUSE_REPORTED_AFTER: chrono::Duration = chrono::Duration::hours(1);
const FAILURE_REPORTED_AFTER: chrono::Duration = chrono::Duration::days(1);
/// The mail is sent daily. A score given up near a run is told twice rather than never.
const GIVEN_UP_REPORTED_FOR: chrono::Duration = chrono::Duration::hours(25);

/// A link with scores that have not arrived. Learners whom the platform does not count as such are left
/// out, because platforms refuse their scores.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FailingLink {
    pub registration_id: Uuid,
    pub platform_name: String,
    pub resource_link_id: Uuid,
    pub given_up: i64,
    /// Still tried.
    pub failing: i64,
    /// Why no score can be sent at all, if any waits.
    pub problem: Option<LtiLineItemProblem>,
}

/// The links that the mail names, with how many scores failed. `now` ends the day that is looked at.
pub async fn get_failing_links(
    conn: &mut PgConnection,
    now: DateTime<Utc>,
) -> ModelResult<Vec<FailingLink>> {
    let res = sqlx::query_as!(
        FailingLink,
        r#"
WITH links AS (
  SELECT s.lti_platform_resource_link_id AS id,
    COUNT(*) FILTER (
      WHERE s.status = 'given_up'
        AND s.updated_at > $1
    ) AS given_up,
    COUNT(*) FILTER (
      WHERE s.status = 'failing'
        AND s.failing_since <= $2
    ) AS failing,
    BOOL_OR(s.status = 'waiting') AS has_waiting
  FROM lti_scores s
    JOIN lti_platform_resource_links rl ON rl.id = s.lti_platform_resource_link_id
    JOIN lti_platform_link_users lu ON lu.lti_platform_resource_link_id = rl.id
    AND lu.user_id = s.user_id
    AND lu.target = rl.target
    AND lu.deleted_at IS NULL
  WHERE s.status IN ('waiting', 'failing', 'given_up')
    AND lu.is_learner
    AND rl.scores_stopped_at IS NULL
    AND rl.deleted_at IS NULL
  GROUP BY s.lti_platform_resource_link_id
),
told AS (
  SELECT links.*,
    CASE
      WHEN links.has_waiting
      AND rl.line_item_url IS NULL THEN rl.line_item_problem
    END AS problem,
    rl.lti_platform_deployment_id
  FROM links
    JOIN lti_platform_resource_links rl ON rl.id = links.id
)
SELECT pr.id AS registration_id,
  pr.name AS platform_name,
  told.id AS "resource_link_id!",
  told.given_up AS "given_up!",
  told.failing AS "failing!",
  told.problem AS "problem?"
FROM told
  JOIN lti_platform_deployments pd ON pd.id = told.lti_platform_deployment_id
  JOIN lti_platform_registrations pr ON pr.id = pd.lti_platform_registration_id
WHERE pr.state = 'active'
  AND pr.deleted_at IS NULL
  AND pd.deleted_at IS NULL
  AND (
    told.given_up > 0
    OR told.failing > 0
    OR told.problem IS NOT NULL
  )
ORDER BY pr.name,
  pr.id,
  told.id
        "#,
        now - GIVEN_UP_REPORTED_FOR,
        now - FAILURE_REPORTED_AFTER
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

/// A platform, or one link on it, that keeps failing while a score waits to go there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pause {
    pub registration_id: Uuid,
    pub platform_name: String,
    /// `None` for the whole platform.
    pub resource_link_id: Option<Uuid>,
    pub failing_since: DateTime<Utc>,
}

/// The platforms and links that have been failing for so long before `now` that the mail names them.
pub async fn get_long_pauses(
    conn: &mut PgConnection,
    now: DateTime<Utc>,
) -> ModelResult<Vec<Pause>> {
    let res = sqlx::query_as!(
        Pause,
        r#"
SELECT pr.id AS registration_id,
  pr.name AS platform_name,
  p.lti_platform_resource_link_id AS resource_link_id,
  p.failing_since AS "failing_since!"
FROM lti_delivery_pauses p
  JOIN lti_platform_registrations pr ON pr.id = p.lti_platform_registration_id
WHERE p.paused_until IS NOT NULL
  AND p.failing_since <= $1
  AND pr.state = 'active'
  AND pr.deleted_at IS NULL
  AND EXISTS (
    SELECT 1
    FROM lti_scores s
      JOIN lti_platform_resource_links rl ON rl.id = s.lti_platform_resource_link_id
      JOIN lti_platform_deployments pd ON pd.id = rl.lti_platform_deployment_id
    WHERE pd.lti_platform_registration_id = pr.id
      AND (
        p.lti_platform_resource_link_id IS NULL
        OR rl.id = p.lti_platform_resource_link_id
      )
      AND (
        s.status = 'failing'
        OR (
          s.status = 'waiting'
          AND s.due_at <= now()
        )
      )
      AND rl.scores_stopped_at IS NULL
      AND rl.deleted_at IS NULL
      AND pd.deleted_at IS NULL
  )
ORDER BY pr.name,
  pr.id,
  p.lti_platform_resource_link_id NULLS FIRST
        "#,
        now - PAUSE_REPORTED_AFTER
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

#[cfg(test)]
mod tests {
    use chrono::Duration;

    use super::*;
    use crate::lti::lti_score_changes::{self, ScoreChangeKind};
    use crate::lti::lti_scores::{self, ScoreFailure};
    use crate::lti::{
        LtiRegistrationState, lti_delivery_pauses, lti_platform_link_users,
        lti_platform_registrations, lti_platform_resource_links, target::LtiTarget,
    };
    use crate::test_helper::*;

    #[tokio::test]
    async fn links_are_told_of_while_their_trouble_lasts() {
        insert_data!(:tx, :user);
        let conn: &mut PgConnection = tx.as_mut();
        let registration = insert_lti_platform_registration(conn).await.id;
        let exam = LtiTarget::Exam(Uuid::new_v4());
        let link = insert_opened_lti_platform_link(conn, registration, exam, &[user]).await;
        let mut savepoint = conn.begin().await.unwrap();
        lti_platform_resource_links::send_scores_again(&mut savepoint, link, None)
            .await
            .unwrap();
        savepoint.commit().await.unwrap();
        let score = merged_lti_score(conn, registration).await;
        let told = async |conn: &mut PgConnection, now| {
            get_failing_links(conn, now)
                .await
                .unwrap()
                .into_iter()
                .filter(|told| told.registration_id == registration)
                .map(|told| (told.given_up, told.failing, told.problem))
                .collect::<Vec<_>>()
        };
        let now = Utc::now();
        let tomorrow = now + Duration::hours(26);
        assert_eq!(told(conn, tomorrow).await, []);

        let mut failure = ScoreFailure {
            message: "Failed",
            http_status: None,
            failing_since: Some(now),
            retry_at: Some(now),
        };
        lti_scores::failed(conn, score, failure).await.unwrap();
        assert_eq!(told(conn, now).await, []);
        for _ in 0..2 {
            assert_eq!(told(conn, tomorrow).await, [(0, 1, None)]);
        }
        failure.retry_at = None;
        lti_scores::failed(conn, score, failure).await.unwrap();
        assert_eq!(told(conn, now).await, [(1, 0, None)]);
        assert_eq!(told(conn, tomorrow).await, []);

        let waiting = lti_scores::LtiScoreStatus::Waiting;
        lti_scores::rest(conn, score, waiting, tomorrow)
            .await
            .unwrap();
        for (url, expected) in [
            (None, vec![(0, 0, Some(LtiLineItemProblem::NoScope))]),
            (Some("https://platform.example.com/1"), vec![]),
        ] {
            lti_platform_resource_links::edit_for_testing(conn, link, |it| {
                it.line_item_url = url.map(str::to_string);
                it.named_line_item_url = Some("x".to_string());
                it.line_item_problem = Some(LtiLineItemProblem::NoScope);
            })
            .await
            .unwrap();
            assert_eq!(told(conn, now).await, expected);
        }
        // Platforms refuse the scores of those who are not learners.
        lti_platform_link_users::record(conn, link, user, exam, false)
            .await
            .unwrap();
        lti_scores::failed(conn, score, failure).await.unwrap();
        assert_eq!(told(conn, now).await, []);
    }

    /// Why no score waits to be sent.
    #[derive(Debug, Clone, Copy)]
    enum Obstacle {
        StoppedLink,
        InactivePlatform,
        GivenUpScore,
    }

    impl Obstacle {
        async fn set(
            self,
            conn: &mut PgConnection,
            registration: Uuid,
            link: Uuid,
            score: Uuid,
            is_there: bool,
        ) {
            match self {
                Self::StoppedLink => {
                    let mut savepoint = conn.begin().await.unwrap();
                    lti_platform_resource_links::set_scores_stopped(&mut savepoint, link, is_there)
                        .await
                        .unwrap();
                    savepoint.commit().await.unwrap();
                }
                Self::InactivePlatform => {
                    let state = if is_there {
                        LtiRegistrationState::Inactive
                    } else {
                        LtiRegistrationState::Active
                    };
                    lti_platform_registrations::set_state(conn, registration, state)
                        .await
                        .unwrap();
                }
                Self::GivenUpScore => {
                    let failure = ScoreFailure {
                        message: "Failed",
                        http_status: None,
                        failing_since: Some(Utc::now()),
                        retry_at: (!is_there).then(Utc::now),
                    };
                    lti_scores::failed(conn, score, failure).await.unwrap();
                }
            }
        }
    }

    #[tokio::test]
    async fn long_pauses_are_told_of_while_a_score_waits() {
        insert_data!(:tx, :user);
        let conn: &mut PgConnection = tx.as_mut();
        let registration = insert_lti_platform_registration(conn).await.id;
        let exam = LtiTarget::Exam(Uuid::new_v4());
        let link = insert_opened_lti_platform_link(conn, registration, exam, &[user]).await;
        lti_score_changes::link_changed(conn, link, None, ScoreChangeKind::Changed)
            .await
            .unwrap();
        let score = merged_lti_score(conn, registration).await;
        let told = async |conn: &mut PgConnection, now| {
            get_long_pauses(conn, now)
                .await
                .unwrap()
                .into_iter()
                .filter(|pause| pause.registration_id == registration)
                .map(|pause| pause.resource_link_id)
                .collect::<Vec<_>>()
        };
        let now = Utc::now();
        let later = now + Duration::hours(2);
        for link in [None, Some(link)] {
            lti_delivery_pauses::add_failure(conn, registration, link)
                .await
                .unwrap();
        }
        // Not paused yet.
        assert_eq!(told(conn, later).await, []);
        for link in [None, Some(link)] {
            lti_delivery_pauses::pause(conn, registration, link, now)
                .await
                .unwrap();
        }
        assert_eq!(told(conn, now).await, []);
        assert_eq!(told(conn, later).await, [None, Some(link)]);
        for obstacle in [
            Obstacle::StoppedLink,
            Obstacle::InactivePlatform,
            Obstacle::GivenUpScore,
        ] {
            obstacle.set(conn, registration, link, score, true).await;
            assert_eq!(told(conn, later).await, [], "{obstacle:?}");
            obstacle.set(conn, registration, link, score, false).await;
            assert_eq!(told(conn, later).await.len(), 2, "{obstacle:?}");
        }
        lti_delivery_pauses::end(conn, registration, None)
            .await
            .unwrap();
        assert_eq!(told(conn, later).await, [Some(link)]);
        lti_delivery_pauses::end(conn, registration, Some(link))
            .await
            .unwrap();
        assert_eq!(told(conn, later).await, []);
    }
}
