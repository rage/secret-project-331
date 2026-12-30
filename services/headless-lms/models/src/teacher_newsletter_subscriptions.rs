use crate::prelude::*;

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone)]
pub struct TeacherNewsletterSubscription {
    pub id: Uuid,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
    pub user_id: Uuid,
    pub subscribed: bool,
}

pub async fn get_user_ids_subscribed_to_teacher_newsletter(
    conn: &mut PgConnection,
) -> ModelResult<Vec<Uuid>> {
    let res = sqlx::query_scalar!(
        "
SELECT tns.user_id
FROM teacher_newsletter_subscriptions AS tns
  JOIN users AS u ON u.id = tns.user_id
WHERE tns.subscribed = 't'
  AND tns.deleted_at IS NULL
  AND u.deleted_at IS NULL
        ",
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}
