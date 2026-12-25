//! What a platform has of each learner's score under each link, and when to look at it again. Never holds a
//! score: it is computed when the row is looked at. Only the syncer changes rows, one platform at a time.

use sqlx::PgTransaction;
use utoipa::ToSchema;

use super::target::LtiTarget;
use crate::prelude::*;

/// How a learner's score under a link stands with the platform.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Type, ToSchema)]
#[sqlx(type_name = "lti_score_status", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum LtiScoreStatus {
    /// To be looked at, or held until it may leave.
    Waiting,
    /// The platform has it.
    Sent,
    /// There is no score, or it may not be sent.
    Nothing,
    /// The last request failed, and another follows.
    Failing,
    /// No other request follows without a change.
    GivenUp,
}

/// A score to look at, with what that takes.
#[derive(Debug, Clone)]
pub struct DueScore {
    pub id: Uuid,
    pub resource_link_id: Uuid,
    pub user_id: Uuid,
    /// What the link opens.
    pub target: LtiTarget,
    /// The platform's id for the learner. `None` if the learner has not opened what the link opens now or
    /// is not linked to an account on the platform any more.
    pub sub: Option<DbSecret>,
    pub is_learner: bool,
    pub is_stopped: bool,
    pub may_clear: bool,
    pub sent_digest: Option<String>,
    pub sent_at: Option<DateTime<Utc>>,
    pub may_have_points: bool,
    pub failure_count: i32,
    pub failing_since: Option<DateTime<Utc>>,
}

/// Active platforms with a due score, and any platform with a note to take.
pub async fn get_registrations_with_work(conn: &mut PgConnection) -> ModelResult<Vec<Uuid>> {
    let res = sqlx::query_scalar!(
        r#"
SELECT pd.lti_platform_registration_id AS "id!"
FROM lti_score_changes sc
  JOIN lti_platform_resource_links rl ON rl.id = sc.lti_platform_resource_link_id
  JOIN lti_platform_deployments pd ON pd.id = rl.lti_platform_deployment_id
UNION
SELECT pr.id
FROM lti_scores s
  JOIN lti_platform_resource_links rl ON rl.id = s.lti_platform_resource_link_id
  JOIN lti_platform_deployments pd ON pd.id = rl.lti_platform_deployment_id
  JOIN lti_platform_registrations pr ON pr.id = pd.lti_platform_registration_id
WHERE s.due_at <= now()
  AND pr.state = 'active'
  AND rl.deleted_at IS NULL
  AND pd.deleted_at IS NULL
  AND pr.deleted_at IS NULL
        "#
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

/// Takes the right to send scores to the platform until the transaction ends. `false` if another syncer has
/// it.
pub async fn try_lock_platform(
    tx: &mut PgTransaction<'_>,
    registration_id: Uuid,
) -> ModelResult<bool> {
    let res = sqlx::query_scalar!(
        r#"SELECT pg_try_advisory_xact_lock(hashtextextended('lti_scores:' || $1::uuid::text, 0)) AS "locked!""#,
        registration_id
    )
    .fetch_one(&mut **tx)
    .await?;
    Ok(res)
}

/// The platform's next due score, without those of paused links. Exams go first, and changed scores before
/// daily looks.
pub async fn get_next_due(
    conn: &mut PgConnection,
    registration_id: Uuid,
) -> ModelResult<Option<DueScore>> {
    let res = sqlx::query_as!(
        DueScore,
        r#"
SELECT s.id,
  rl.id AS resource_link_id,
  s.user_id,
  rl.target,
  ul.sub AS "sub?",
  COALESCE(lu.is_learner, TRUE) AS "is_learner!",
  rl.scores_stopped_at IS NOT NULL AS "is_stopped!",
  s.may_clear,
  s.sent_digest,
  s.sent_at,
  s.may_have_points,
  s.failure_count,
  s.failing_since
FROM lti_scores s
  JOIN lti_platform_resource_links rl ON rl.id = s.lti_platform_resource_link_id
  JOIN lti_platform_deployments pd ON pd.id = rl.lti_platform_deployment_id
  LEFT JOIN lti_platform_link_users lu ON lu.lti_platform_resource_link_id = rl.id
  AND lu.user_id = s.user_id
  AND lu.target = rl.target
  AND lu.deleted_at IS NULL
  LEFT JOIN lti_user_links ul ON ul.lti_platform_registration_id = pd.lti_platform_registration_id
  AND ul.user_id = lu.user_id
  AND ul.deleted_at IS NULL
WHERE pd.lti_platform_registration_id = $1
  AND s.due_at <= now()
  AND rl.deleted_at IS NULL
  AND pd.deleted_at IS NULL
  AND NOT EXISTS (
    SELECT 1
    FROM lti_delivery_pauses p
    WHERE p.lti_platform_resource_link_id = rl.id
      AND p.paused_until > now()
  )
ORDER BY starts_with(rl.target, $2) DESC,
  s.is_changed DESC,
  s.due_at
LIMIT 1
        "#,
        registration_id,
        LtiTarget::EXAM_PREFIX
    )
    .fetch_optional(conn)
    .await?;
    Ok(res)
}

/// Nothing is sent now. Points that may be cleared stay so until the platform has what is here.
pub async fn rest(
    conn: &mut PgConnection,
    id: Uuid,
    status: LtiScoreStatus,
    until: DateTime<Utc>,
) -> ModelResult<()> {
    sqlx::query!(
        "
UPDATE lti_scores
SET status = $2,
  due_at = $3,
  is_changed = FALSE,
  may_clear = may_clear
  AND $2 <> 'sent'::lti_score_status,
  failure_count = 0,
  failing_since = NULL,
  last_error = NULL,
  last_http_status = NULL
WHERE id = $1
        ",
        id,
        status as LtiScoreStatus,
        until
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// Call before the request: whatever comes of it, what the platform has is unknown until it accepts a
/// score. Returns `false` if the row is gone with its account.
#[must_use = "a score without a row must not be sent"]
pub async fn expect_send(conn: &mut PgConnection, id: Uuid, has_points: bool) -> ModelResult<bool> {
    let res = sqlx::query!(
        "
UPDATE lti_scores
SET sent_digest = NULL,
  may_have_points = may_have_points
  OR $2
WHERE id = $1
        ",
        id,
        has_points
    )
    .execute(conn)
    .await?;
    Ok(res.rows_affected() > 0)
}

/// What the platform accepted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AcceptedScore<'a> {
    pub digest: &'a str,
    pub timestamp: DateTime<Utc>,
    pub has_points: bool,
}

/// Records that the platform took the score, and when to look at the learner again.
pub async fn accepted(
    conn: &mut PgConnection,
    id: Uuid,
    score: AcceptedScore<'_>,
    next_look: DateTime<Utc>,
) -> ModelResult<()> {
    sqlx::query!(
        "
UPDATE lti_scores
SET status = 'sent',
  due_at = $5,
  is_changed = FALSE,
  may_clear = FALSE,
  sent_digest = $2,
  sent_at = $3,
  may_have_points = $4,
  failure_count = 0,
  failing_since = NULL,
  last_error = NULL,
  last_http_status = NULL
WHERE id = $1
        ",
        id,
        score.digest,
        score.timestamp,
        score.has_points,
        next_look
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// Why a score did not arrive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScoreFailure<'a> {
    pub message: &'a str,
    pub http_status: Option<u16>,
    /// The first of the failures in a row that count towards giving up.
    pub failing_since: Option<DateTime<Utc>>,
    /// `None` gives up.
    pub retry_at: Option<DateTime<Utc>>,
}

/// Records that sending the score failed, and when to try again or that it was given up.
pub async fn failed(
    conn: &mut PgConnection,
    id: Uuid,
    failure: ScoreFailure<'_>,
) -> ModelResult<()> {
    sqlx::query!(
        "
UPDATE lti_scores
SET status = CASE
    WHEN $5::timestamptz IS NULL THEN 'given_up'::lti_score_status
    ELSE 'failing'
  END,
  due_at = $5,
  is_changed = FALSE,
  failure_count = failure_count + 1,
  failing_since = $4,
  last_error = $2,
  last_http_status = $3
WHERE id = $1
        ",
        id,
        failure.message,
        failure.http_status.map(i32::from),
        failure.failing_since,
        failure.retry_at
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// A learner's score as staff see it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct LtiScoreOverview {
    pub id: Uuid,
    pub resource_link_id: Uuid,
    pub user_id: Uuid,
    pub first_name: Option<String>,
    pub last_name: Option<String>,
    pub email: Option<String>,
    pub status: LtiScoreStatus,
    /// `None` if the platform has accepted none.
    pub sent_at: Option<DateTime<Utc>>,
    pub last_error: Option<String>,
    /// What the platform answered to the request that failed last. `None` if it did not answer.
    pub last_http_status: Option<i32>,
    /// `false` if the platform last said that this is not a learner. Platforms refuse such scores.
    pub is_learner: bool,
}

/// Everyone who has opened the exam through a link that opens it now, once per link. The links are those of
/// [`super::exam_scores::get_links`].
pub async fn get_by_exam(
    conn: &mut PgConnection,
    exam_id: Uuid,
) -> ModelResult<Vec<LtiScoreOverview>> {
    let res = sqlx::query_as!(
        LtiScoreOverview,
        r#"
SELECT s.id,
  s.lti_platform_resource_link_id AS resource_link_id,
  s.user_id,
  ud.first_name,
  ud.last_name,
  ud.email AS "email?",
  s.status,
  s.sent_at,
  s.last_error,
  s.last_http_status,
  lu.is_learner
FROM lti_scores s
  JOIN lti_platform_resource_links rl ON rl.id = s.lti_platform_resource_link_id
  JOIN lti_platform_deployments pd ON pd.id = rl.lti_platform_deployment_id
  JOIN lti_platform_registrations pr ON pr.id = pd.lti_platform_registration_id
  JOIN lti_platform_link_users lu ON lu.lti_platform_resource_link_id = rl.id
  AND lu.user_id = s.user_id
  AND lu.target = rl.target
  LEFT JOIN user_details ud ON ud.user_id = s.user_id
WHERE rl.target = $1
  AND rl.deleted_at IS NULL
  AND pd.deleted_at IS NULL
  AND pr.deleted_at IS NULL
  AND lu.deleted_at IS NULL
ORDER BY ud.last_name,
  ud.first_name,
  s.id
        "#,
        LtiTarget::Exam(exam_id) as LtiTarget
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

/// Rows that the syncer added while the account was being deleted. Returns how many there were.
pub async fn delete_of_deleted_users(conn: &mut PgConnection) -> ModelResult<u64> {
    let res = sqlx::query!(
        "
DELETE FROM lti_scores s USING users u
WHERE u.id = s.user_id
  AND u.deleted_at IS NOT NULL
        "
    )
    .execute(conn)
    .await?;
    Ok(res.rows_affected())
}

/// Changes when the score is due.
///
/// Only for test setup: [`rest`] also changes its status.
pub async fn set_due_at_for_testing(
    conn: &mut PgConnection,
    id: Uuid,
    due_at: DateTime<Utc>,
) -> ModelResult<()> {
    sqlx::query!(
        "UPDATE lti_scores SET due_at = $2 WHERE id = $1",
        id,
        due_at
    )
    .execute(conn)
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lti::lti_score_changes::{self, ScoreChangeKind};
    use crate::lti::target::CourseContent;
    use crate::test_helper::*;

    #[tokio::test]
    async fn an_exam_goes_before_a_course_that_has_waited_longer() {
        insert_data!(:tx, :user);
        let conn: &mut PgConnection = tx.as_mut();
        let registration = insert_lti_platform_registration(conn).await.id;
        let course = CourseContent::Course {
            language_group: Uuid::new_v4(),
        };
        let exam = LtiTarget::Exam(Uuid::new_v4());
        for (target, waited) in [(course.into(), 2), (exam, 1)] {
            let link = insert_opened_lti_platform_link(conn, registration, target, &[user]).await;
            lti_score_changes::link_changed(conn, link, None, ScoreChangeKind::Changed)
                .await
                .unwrap();
            lti_score_changes::merge(conn, registration).await.unwrap();
            let score = get_next_due(conn, registration).await.unwrap().unwrap();
            set_due_at_for_testing(conn, score.id, Utc::now() - chrono::Duration::hours(waited))
                .await
                .unwrap();
        }
        assert_eq!(
            get_next_due(conn, registration)
                .await
                .unwrap()
                .unwrap()
                .target,
            exam
        );
    }
}
