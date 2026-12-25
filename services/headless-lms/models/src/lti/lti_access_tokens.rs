//! Access tokens issued to tools, stored as digests.

use crate::library::oauth::Digest;
use crate::prelude::*;

/// Not serializable on purpose: the digest must not reach a client.
#[derive(Debug)]
pub struct LtiAccessToken {
    pub id: Uuid,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
    pub digest: Digest,
    pub lti_tool_registration_id: Uuid,
    pub scopes: Vec<String>,
    pub expires_at: DateTime<Utc>,
}

/// Make the digest with `library::oauth::tokens::token_digest_sha256`.
pub async fn insert(
    conn: &mut PgConnection,
    digest: &Digest,
    tool_registration_id: Uuid,
    scopes: &[String],
    expires_at: DateTime<Utc>,
) -> ModelResult<()> {
    sqlx::query!(
        r#"
INSERT INTO lti_access_tokens (
    digest,
    lti_tool_registration_id,
    scopes,
    expires_at
  )
VALUES ($1, $2, $3, $4)
        "#,
        digest.as_bytes(),
        tool_registration_id,
        scopes,
        expires_at
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// The token if it has not expired and its tool is still active, with the scopes the tool may still
/// use.
pub async fn get_valid(
    conn: &mut PgConnection,
    digest: &Digest,
) -> ModelResult<Option<LtiAccessToken>> {
    let res = sqlx::query_as!(
        LtiAccessToken,
        r#"
SELECT t.id,
  t.created_at,
  t.updated_at,
  t.deleted_at,
  t.digest,
  t.lti_tool_registration_id,
  ARRAY(
    SELECT scope
    FROM UNNEST(t.scopes) AS s(scope)
    WHERE scope = ANY(r.allowed_scopes)
  ) AS "scopes!",
  t.expires_at
FROM lti_access_tokens t
  JOIN lti_tool_registrations r ON r.id = t.lti_tool_registration_id
WHERE t.digest = $1
  AND t.expires_at > now()
  AND t.deleted_at IS NULL
  AND r.deleted_at IS NULL
  AND r.state = 'active'
        "#,
        digest.as_bytes()
    )
    .fetch_optional(conn)
    .await?;
    Ok(res)
}

/// Removes the tokens that no longer work and returns how many there were.
pub async fn delete_expired(conn: &mut PgConnection) -> ModelResult<u64> {
    let res = sqlx::query!(
        r#"
DELETE FROM lti_access_tokens
WHERE expires_at <= now()
        "#
    )
    .execute(conn)
    .await?;
    Ok(res.rows_affected())
}

#[cfg(test)]
mod tests {
    use chrono::Duration;

    use super::*;
    use crate::lti::lti_tool_registrations;
    use crate::test_helper::*;

    async fn allow_scopes(conn: &mut PgConnection, tool: Uuid, scopes: &[&str]) {
        edit_lti_tool_registration(conn, tool, |it| {
            it.allowed_scopes = scopes.iter().map(|scope| scope.to_string()).collect();
        })
        .await;
    }

    #[tokio::test]
    async fn a_token_dies_when_it_expires_or_its_tool_is_removed() {
        insert_data!(:tx);
        let tool = insert_lti_tool_registration(tx.as_mut()).await.id;
        let [live, expired] = [Digest::new([1; 32]), Digest::new([2; 32])];
        let scopes = ["score".to_string(), "result".to_string()];
        allow_scopes(tx.as_mut(), tool, &["result", "score", "other"]).await;
        for (digest, minutes) in [(&live, 5), (&expired, -5)] {
            let expires_at = Utc::now() + Duration::minutes(minutes);
            insert(tx.as_mut(), digest, tool, &scopes, expires_at)
                .await
                .unwrap();
        }
        let token = get_valid(tx.as_mut(), &live).await.unwrap().unwrap();
        assert_eq!(token.lti_tool_registration_id, tool);
        assert_eq!(token.scopes, scopes);

        // Narrowing the registration narrows tokens already issued.
        allow_scopes(tx.as_mut(), tool, &["score"]).await;
        let token = get_valid(tx.as_mut(), &live).await.unwrap().unwrap();
        assert_eq!(token.scopes, ["score"]);
        allow_scopes(tx.as_mut(), tool, &[]).await;
        let token = get_valid(tx.as_mut(), &live).await.unwrap().unwrap();
        assert!(token.scopes.is_empty());
        assert!(get_valid(tx.as_mut(), &expired).await.unwrap().is_none());

        lti_tool_registrations::delete(tx.as_mut(), tool)
            .await
            .unwrap();
        assert!(get_valid(tx.as_mut(), &live).await.unwrap().is_none());
    }
}
