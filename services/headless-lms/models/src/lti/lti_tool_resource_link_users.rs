//! Which users have launched which placement of a tool, and what the tool has sent for them. It may send
//! scores only for them, also long after the launch, so the rows outlive the launch log.

use utoipa::ToSchema;

use crate::prelude::*;

/// One user's use of one placement of a tool.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct LtiToolResourceLinkUser {
    pub id: Uuid,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
    pub lti_tool_resource_link_id: Uuid,
    pub user_id: Uuid,
    pub last_launched_at: DateTime<Utc>,
    /// The tool's time of the last final score.
    pub last_score_at: Option<DateTime<Utc>>,
    /// When the work was handed in, by a message that came before its final score.
    pub submitted_at: Option<DateTime<Utc>>,
}

/// Records a successful launch: the first one adds a row, later ones move `last_launched_at`.
pub async fn record(
    conn: &mut PgConnection,
    resource_link_id: Uuid,
    user_id: Uuid,
) -> ModelResult<LtiToolResourceLinkUser> {
    let res = sqlx::query_as!(
        LtiToolResourceLinkUser,
        r#"
INSERT INTO lti_tool_resource_link_users (lti_tool_resource_link_id, user_id)
VALUES ($1, $2)
ON CONFLICT (lti_tool_resource_link_id, user_id, deleted_at) DO UPDATE
SET last_launched_at = now()
RETURNING *
        "#,
        resource_link_id,
        user_id
    )
    .fetch_one(conn)
    .await?;
    Ok(res)
}

/// Whether the user has launched the placement. True after the launch log has been purged.
pub async fn has_launched(
    conn: &mut PgConnection,
    resource_link_id: Uuid,
    user_id: Uuid,
) -> ModelResult<bool> {
    let res = sqlx::query_scalar!(
        r#"
SELECT EXISTS (
    SELECT 1
    FROM lti_tool_resource_link_users
    WHERE lti_tool_resource_link_id = $1
      AND user_id = $2
      AND deleted_at IS NULL
  ) AS "exists!"
        "#,
        resource_link_id,
        user_id
    )
    .fetch_one(conn)
    .await?;
    Ok(res)
}

/// Notes a final score of this time and returns `submitted_at`. The outer `None` means that the last
/// score is not older, so this one must be ignored.
///
/// Locks the row until the end of the transaction, so that a learner's scores are applied one at a
/// time. A score that is rolled back can be sent again.
pub async fn take_newer_score(
    tx: &mut PgConnection,
    resource_link_id: Uuid,
    user_id: Uuid,
    scored_at: DateTime<Utc>,
) -> ModelResult<Option<Option<DateTime<Utc>>>> {
    let res = sqlx::query_scalar!(
        r#"
UPDATE lti_tool_resource_link_users
SET last_score_at = $3
WHERE lti_tool_resource_link_id = $1
  AND user_id = $2
  AND deleted_at IS NULL
  AND (
    last_score_at IS NULL
    OR last_score_at < $3
  )
RETURNING submitted_at
        "#,
        resource_link_id,
        user_id,
        scored_at
    )
    .fetch_optional(tx)
    .await?;
    Ok(res)
}

/// Notes when the work was handed in, unless an earlier time is known. `None` forgets the time: the
/// learner goes on working. A message that was overtaken changes nothing. False if a score with a later
/// time than the message's has come. A reset by staff keeps the time, so work redone late can count.
pub async fn set_submitted_at(
    conn: &mut PgConnection,
    resource_link_id: Uuid,
    user_id: Uuid,
    submitted_at: Option<DateTime<Utc>>,
    message_at: DateTime<Utc>,
) -> ModelResult<bool> {
    let res = sqlx::query!(
        r#"
UPDATE lti_tool_resource_link_users
SET submitted_at = CASE
    WHEN $3::timestamptz IS NOT NULL THEN COALESCE(submitted_at, $3)
    WHEN submitted_at > $4 THEN submitted_at
  END
WHERE lti_tool_resource_link_id = $1
  AND user_id = $2
  AND deleted_at IS NULL
  AND (
    last_score_at IS NULL
    OR last_score_at <= $4
  )
        "#,
        resource_link_id,
        user_id,
        submitted_at,
        message_at
    )
    .execute(conn)
    .await?;
    Ok(res.rows_affected() > 0)
}

/// Changes when the user launched the link and handed in the work, or deletes or restores the row, as
/// `edit` does. Changes to other fields are ignored.
///
/// Only for test setup: launches and scores set these times.
pub async fn edit_for_testing(
    conn: &mut PgConnection,
    id: Uuid,
    edit: impl FnOnce(&mut LtiToolResourceLinkUser),
) -> ModelResult<()> {
    let mut row = sqlx::query_as!(
        LtiToolResourceLinkUser,
        "
SELECT *
FROM lti_tool_resource_link_users
WHERE id = $1
        ",
        id
    )
    .fetch_one(&mut *conn)
    .await?;
    edit(&mut row);
    sqlx::query!(
        "
UPDATE lti_tool_resource_link_users
SET deleted_at = $2,
  last_launched_at = $3,
  submitted_at = $4
WHERE id = $1
        ",
        id,
        row.deleted_at,
        row.last_launched_at,
        row.submitted_at
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// The user's launches and scores under the link, if they have launched it.
pub async fn get(
    conn: &mut PgConnection,
    resource_link_id: Uuid,
    user_id: Uuid,
) -> ModelResult<Option<LtiToolResourceLinkUser>> {
    let res = sqlx::query_as!(
        LtiToolResourceLinkUser,
        "
SELECT *
FROM lti_tool_resource_link_users
WHERE lti_tool_resource_link_id = $1
  AND user_id = $2
  AND deleted_at IS NULL
        ",
        resource_link_id,
        user_id
    )
    .fetch_optional(conn)
    .await?;
    Ok(res)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_helper::*;

    #[tokio::test]
    async fn a_second_launch_moves_the_time() {
        insert_data!(:tx, :user, :org, :course);
        let tool = insert_lti_tool_registration(tx.as_mut()).await.id;
        let link = insert_lti_tool_resource_link(tx.as_mut(), tool, course)
            .await
            .id;
        let first = record(tx.as_mut(), link, user).await.unwrap();
        // `now()` stands still within a transaction, so move the first launch back.
        edit_for_testing(tx.as_mut(), first.id, |it| {
            it.last_launched_at -= chrono::Duration::days(1);
        })
        .await
        .unwrap();

        let second = record(tx.as_mut(), link, user).await.unwrap();
        assert_eq!(second.id, first.id);
        assert_eq!(second.last_launched_at, first.last_launched_at);
    }

    #[tokio::test]
    async fn a_launch_counts_only_for_its_own_user_and_link() {
        insert_data!(:tx, :user, :org, :course);
        insert_data!(tx: tx; user: other_user);
        let tool = insert_lti_tool_registration(tx.as_mut()).await.id;
        let link = insert_lti_tool_resource_link(tx.as_mut(), tool, course)
            .await
            .id;
        let other_tool = insert_lti_tool_registration(tx.as_mut()).await.id;
        let other_link = insert_lti_tool_resource_link(tx.as_mut(), other_tool, course)
            .await
            .id;
        assert!(!has_launched(tx.as_mut(), link, user).await.unwrap());
        record(tx.as_mut(), link, user).await.unwrap();
        for (link, who, expected) in [
            (link, user, true),
            (link, other_user, false),
            (other_link, user, false),
        ] {
            assert_eq!(
                has_launched(tx.as_mut(), link, who).await.unwrap(),
                expected
            );
        }
    }
}
