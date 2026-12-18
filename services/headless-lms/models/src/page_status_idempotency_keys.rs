use crate::prelude::*;

/**
 * If returns true, this batch has not been inserted yet, and we are allowed to insert it.
 */
pub async fn try_insert_idempotency_key(
    conn: &mut PgConnection,
    idempotency_key: Uuid,
    user_id: Uuid,
    page_id: Uuid,
) -> ModelResult<bool> {
    let inserted = sqlx::query!(
        r#"
        INSERT INTO page_status_idempotency_keys (
            idempotency_key,
            user_id,
            page_id
        )
        VALUES ($1, $2, $3)
        ON CONFLICT DO NOTHING
        RETURNING idempotency_key
        "#,
        idempotency_key,
        user_id,
        page_id
    )
    .fetch_optional(conn)
    .await?;

    Ok(inserted.is_some())
}

pub async fn delete_expired_idempotency_keys(conn: &mut PgConnection) -> ModelResult<u64> {
    let result = sqlx::query!(
        r#"
DELETE FROM page_status_idempotency_keys
WHERE created_at <= NOW() - INTERVAL '7 days'
        "#,
    )
    .execute(conn)
    .await?;
    Ok(result.rows_affected())
}
