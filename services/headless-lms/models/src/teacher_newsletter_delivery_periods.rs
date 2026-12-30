use crate::prelude::*;

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone)]
pub struct TeacherNewsletterDeliveryPeriod {
    pub id: Uuid,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
    pub email_delivery_id: Uuid,
    pub period_start: DateTime<Utc>,
    pub period_end: DateTime<Utc>,
}

pub async fn save_teacher_newsletter_delivery(
    conn: &mut PgConnection,
    email_delivery_id: Uuid,
    period_start: DateTime<Utc>,
    period_end: DateTime<Utc>,
) -> ModelResult<()> {
    sqlx::query!(
        "
INSERT INTO teacher_newsletter_delivery_periods (
    email_delivery_id,
    period_start,
    period_end
  )
VALUES ($1, $2, $3)
        ",
        email_delivery_id,
        period_start,
        period_end
    )
    .execute(conn)
    .await?;
    Ok(())
}

pub async fn get_teacher_newsletter_period_by_email_delivery_id(
    conn: &mut PgConnection,
    email_delivery_id: Uuid,
) -> ModelResult<TeacherNewsletterDeliveryPeriod> {
    let res = sqlx::query_as!(
        TeacherNewsletterDeliveryPeriod,
        "
SELECT *
FROM teacher_newsletter_delivery_periods
WHERE email_delivery_id = $1
        ",
        email_delivery_id
    )
    .fetch_one(conn)
    .await?;
    Ok(res)
}
