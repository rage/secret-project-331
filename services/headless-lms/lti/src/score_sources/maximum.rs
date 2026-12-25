//! The most points that course content can give, for the line item that a platform creates before anyone has a score.

use headless_lms_models::lti::target_scores;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::CourseContent;
use crate::error::LtiResult;

/// The maximum that the content's score source sends with points from the version `course_id`. A chapter
/// or page has that of its own version. `None` if nothing in it gives points.
pub async fn score_maximum(
    conn: &mut PgConnection,
    content: CourseContent,
    course_id: Uuid,
) -> LtiResult<Option<f64>> {
    let version_id = match content {
        CourseContent::Course { .. } | CourseContent::Exercise { .. } => course_id,
        CourseContent::Chapter(id) | CourseContent::Page(id) => id,
    };
    let exercises = target_scores::get_exercises_of_content(conn, content).await?;
    let ids: Vec<Uuid> = exercises
        .iter()
        .filter(|exercise| exercise.version_id == version_id)
        .map(|exercise| exercise.exercise_id)
        .collect();
    // The maximum does not depend on the user, so this is the sum that anyone's score is sent with.
    let points = target_scores::get_points(conn, Uuid::nil(), &ids)
        .await?
        .score_maximum;
    Ok((points > 0).then_some(points as f64))
}
