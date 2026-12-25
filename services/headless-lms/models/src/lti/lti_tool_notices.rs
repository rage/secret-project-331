//! What each learner has been shown about the data a tool receives. A row is not a consent.

use crate::prelude::*;

/// What a tool receives beyond what every tool does.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LtiToolNoticeContent {
    pub shows_name: bool,
    pub shows_email: bool,
    /// The title and the page of the opened link, which a content picker does not get.
    pub shows_link: bool,
}

/// Records that the user continued past the notice. Replaces what an earlier notice said.
pub async fn record(
    conn: &mut PgConnection,
    user_id: Uuid,
    tool_registration_id: Uuid,
    content: LtiToolNoticeContent,
) -> ModelResult<()> {
    sqlx::query!(
        r#"
INSERT INTO lti_tool_notices (
    lti_tool_registration_id,
    user_id,
    shows_name,
    shows_email,
    shows_link
  )
VALUES ($1, $2, $3, $4, $5)
ON CONFLICT (lti_tool_registration_id, user_id, deleted_at) DO UPDATE
SET shows_name = EXCLUDED.shows_name,
  shows_email = EXCLUDED.shows_email,
  shows_link = EXCLUDED.shows_link
        "#,
        tool_registration_id,
        user_id,
        content.shows_name,
        content.shows_email,
        content.shows_link
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// What the last notice said; `None` if the user has not continued past one.
pub async fn get(
    conn: &mut PgConnection,
    user_id: Uuid,
    tool_registration_id: Uuid,
) -> ModelResult<Option<LtiToolNoticeContent>> {
    let res = sqlx::query_as!(
        LtiToolNoticeContent,
        r#"
SELECT shows_name,
  shows_email,
  shows_link
FROM lti_tool_notices
WHERE lti_tool_registration_id = $1
  AND user_id = $2
  AND deleted_at IS NULL
        "#,
        tool_registration_id,
        user_id
    )
    .fetch_optional(conn)
    .await?;
    Ok(res)
}

/// Forgets the notice, so that the user sees it again before the next launch of the tool.
pub async fn delete(
    conn: &mut PgConnection,
    user_id: Uuid,
    tool_registration_id: Uuid,
) -> ModelResult<()> {
    sqlx::query!(
        "
UPDATE lti_tool_notices
SET deleted_at = now()
WHERE lti_tool_registration_id = $1
  AND user_id = $2
  AND deleted_at IS NULL
        ",
        tool_registration_id,
        user_id
    )
    .execute(conn)
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_helper::*;

    #[tokio::test]
    async fn the_newest_notice_of_each_tool_and_user_counts() {
        insert_data!(:tx, :user);
        insert_data!(tx: tx; user: other_user);
        let tool = insert_lti_tool_registration(tx.as_mut()).await.id;
        let other_tool = insert_lti_tool_registration(tx.as_mut()).await.id;
        assert_eq!(get(tx.as_mut(), user, tool).await.unwrap(), None);

        let first = LtiToolNoticeContent {
            shows_name: true,
            ..Default::default()
        };
        let second = LtiToolNoticeContent {
            shows_email: true,
            ..Default::default()
        };
        let third = LtiToolNoticeContent {
            shows_link: true,
            ..Default::default()
        };
        for content in [first, second, third] {
            record(tx.as_mut(), user, tool, content).await.unwrap();
            assert_eq!(get(tx.as_mut(), user, tool).await.unwrap(), Some(content));
        }
        assert_eq!(get(tx.as_mut(), other_user, tool).await.unwrap(), None);
        assert_eq!(get(tx.as_mut(), user, other_tool).await.unwrap(), None);

        delete(tx.as_mut(), user, tool).await.unwrap();
        assert_eq!(get(tx.as_mut(), user, tool).await.unwrap(), None);
        record(tx.as_mut(), user, tool, first).await.unwrap();
        assert_eq!(get(tx.as_mut(), user, tool).await.unwrap(), Some(first));
    }
}
