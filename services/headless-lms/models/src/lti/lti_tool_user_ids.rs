//! The pseudonymous `sub` each tool knows a user by. Written by launches.

use secrecy::{ExposeSecret, SecretString};

use crate::error::missing_model_error;
use crate::prelude::*;

/// The `sub` the tool knows the user by, created on first use. Two first uses at the same moment get the
/// same one.
pub async fn sub_for(
    conn: &mut PgConnection,
    tool_registration_id: Uuid,
    user_id: Uuid,
) -> ModelResult<DbSecret> {
    let added = sqlx::query_scalar!(
        "
INSERT INTO lti_tool_user_ids (lti_tool_registration_id, user_id)
VALUES ($1, $2)
ON CONFLICT (lti_tool_registration_id, user_id, deleted_at) DO NOTHING
RETURNING sub
        ",
        tool_registration_id,
        user_id
    )
    .fetch_optional(&mut *conn)
    .await?;
    if let Some(sub) = added {
        return Ok(sub);
    }
    // A statement of its own, because the insert does not see a row that it waited for.
    get_sub(conn, tool_registration_id, user_id)
        .await?
        .ok_or_else(missing_model_error(
            ModelErrorType::RecordNotFound,
            "The user's id for the tool was removed at the same moment",
        ))
}

/// The user the tool means by `sub`, or `None` if the tool was never given it.
pub async fn user_for(
    conn: &mut PgConnection,
    tool_registration_id: Uuid,
    sub: &SecretString,
) -> ModelResult<Option<Uuid>> {
    let res = sqlx::query_scalar!(
        r#"
SELECT user_id
FROM lti_tool_user_ids
WHERE lti_tool_registration_id = $1
  AND sub = $2
  AND deleted_at IS NULL
        "#,
        tool_registration_id,
        sub.expose_secret()
    )
    .fetch_optional(conn)
    .await?;
    Ok(res)
}

/// Makes `sub` the tool's id for a user who has none yet. [`sub_for`] makes up one.
pub async fn insert(
    conn: &mut PgConnection,
    tool_registration_id: Uuid,
    user_id: Uuid,
    sub: &SecretString,
) -> ModelResult<()> {
    sqlx::query!(
        "
INSERT INTO lti_tool_user_ids (lti_tool_registration_id, user_id, sub)
VALUES ($1, $2, $3)
        ",
        tool_registration_id,
        user_id,
        sub.expose_secret()
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// The `sub` the tool knows the user by, or `None` if it was never given one. Unlike [`sub_for`],
/// creates nothing.
pub async fn get_sub(
    conn: &mut PgConnection,
    tool_registration_id: Uuid,
    user_id: Uuid,
) -> ModelResult<Option<DbSecret>> {
    let res = sqlx::query_scalar!(
        "
SELECT sub
FROM lti_tool_user_ids
WHERE lti_tool_registration_id = $1
  AND user_id = $2
  AND deleted_at IS NULL
        ",
        tool_registration_id,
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
    async fn a_sub_is_stable_per_tool_and_unknown_to_others() {
        insert_data!(:tx, :user);
        insert_data!(tx: tx; user: other_user);
        let tool = insert_lti_tool_registration(tx.as_mut()).await.id;
        let other_tool = insert_lti_tool_registration(tx.as_mut()).await.id;

        let sub_of = async |conn: &mut PgConnection, tool, user| -> SecretString {
            sub_for(conn, tool, user).await.unwrap().into()
        };
        let sub = sub_of(tx.as_mut(), tool, user).await;
        let again = sub_of(tx.as_mut(), tool, user).await;
        assert_eq!(again.expose_secret(), sub.expose_secret());
        let elsewhere = sub_of(tx.as_mut(), other_tool, user).await;
        assert_ne!(elsewhere.expose_secret(), sub.expose_secret());
        assert_ne!(sub.expose_secret(), user.to_string());

        let other_sub = sub_of(tx.as_mut(), tool, other_user).await;
        assert_eq!(
            user_for(tx.as_mut(), tool, &other_sub).await.unwrap(),
            Some(other_user)
        );
        assert_eq!(user_for(tx.as_mut(), other_tool, &sub).await.unwrap(), None);
    }
}
