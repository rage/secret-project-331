use crate::prelude::*;

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone)]
pub struct TeacherNewsletterItem {
    pub id: Uuid,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
    pub course_id: Uuid,
    pub period_start: DateTime<Utc>,
    pub period_end: DateTime<Utc>,
    pub exercise_submitters_count_period: i32,
    pub completed_course_count_period: i32,
    pub started_course_count_period: i32,
    pub flagged_cheaters_count_period: i32,
    pub flagged_cheaters_count_total: i32,
    pub unread_feedback_count_period: i32,
    pub unread_feedback_count_total: i32,
    pub proposal_count_period: i32,
    pub proposal_count_total: i32,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone)]
pub struct CourseStats {
    pub exercise_submitters_count_period: i32,
    pub completed_course_count_period: i32,
    pub started_course_count_period: i32,
    pub flagged_cheaters_count_period: i32,
    pub flagged_cheaters_count_total: i32,
    pub unread_feedback_count_period: i32,
    pub unread_feedback_count_total: i32,
    pub proposal_count_period: i32,
    pub proposal_count_total: i32,
}

pub async fn create_newsletter_item(
    conn: &mut PgConnection,
    course_id: Uuid,
    period_start: DateTime<Utc>,
    period_end: DateTime<Utc>,
    course_stats: CourseStats,
) -> ModelResult<()> {
    sqlx::query!(
        "
INSERT INTO teacher_newsletter_items (
    course_id,
    period_start,
    period_end,
    exercise_submitters_count_period,
    completed_course_count_period,
    started_course_count_period,
    flagged_cheaters_count_period,
    flagged_cheaters_count_total,
    unread_feedback_count_period,
    unread_feedback_count_total,
    proposal_count_period,
    proposal_count_total
  )
VALUES (
    $1,
    $2,
    $3,
    $4,
    $5,
    $6,
    $7,
    $8,
    $9,
    $10,
    $11,
    $12
  )",
        course_id,
        period_start,
        period_end,
        course_stats.exercise_submitters_count_period,
        course_stats.completed_course_count_period,
        course_stats.started_course_count_period,
        course_stats.flagged_cheaters_count_period,
        course_stats.flagged_cheaters_count_total,
        course_stats.unread_feedback_count_period,
        course_stats.unread_feedback_count_total,
        course_stats.proposal_count_period,
        course_stats.proposal_count_total
    )
    .execute(conn)
    .await?;
    Ok(())
}

pub async fn get_newsletter_items(
    conn: &mut PgConnection,
    course_ids: &[Uuid],
    period_start: DateTime<Utc>,
    period_end: DateTime<Utc>,
) -> ModelResult<Vec<TeacherNewsletterItem>> {
    let res = sqlx::query_as!(
        TeacherNewsletterItem,
        "
SELECT *
FROM teacher_newsletter_items
WHERE course_id = ANY($1)
  AND period_start >= $2
  AND period_end <= $3
  AND deleted_at IS NULL
        ",
        course_ids,
        period_start,
        period_end,
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}
