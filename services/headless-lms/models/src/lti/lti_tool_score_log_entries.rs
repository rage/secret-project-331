//! Tool scores that gave no points or took them away, so that staff can see why.

use utoipa::ToSchema;

use crate::prelude::*;

/// One score message of a tool, and what became of it.
#[derive(Debug, Clone, Copy)]
pub struct NewLtiToolScoreLogEntry<'a> {
    pub lti_tool_resource_link_id: Uuid,
    /// `None` if the message could not be read or names nobody we know.
    pub user_id: Option<Uuid>,
    pub outcome: &'a str,
    pub tool_timestamp: DateTime<Utc>,
    pub score_given: Option<f64>,
    pub score_maximum: Option<f64>,
    pub received_at: DateTime<Utc>,
}

/// Records the score in the one row of its link, learner and outcome, so that a tool that keeps
/// sending a refused score adds no rows.
pub async fn record(
    conn: &mut PgConnection,
    entry: NewLtiToolScoreLogEntry<'_>,
) -> ModelResult<()> {
    sqlx::query!(
        r#"
INSERT INTO lti_tool_score_log_entries (
    lti_tool_resource_link_id,
    user_id,
    outcome,
    tool_timestamp,
    score_given,
    score_maximum,
    first_received_at,
    last_received_at
  )
VALUES ($1, $2, $3, $4, $5, $6, $7, $7)
ON CONFLICT (lti_tool_resource_link_id, user_id, outcome, deleted_at) DO UPDATE
SET tool_timestamp = excluded.tool_timestamp,
  score_given = excluded.score_given,
  score_maximum = excluded.score_maximum,
  times_received = lti_tool_score_log_entries.times_received + 1,
  last_received_at = excluded.last_received_at
        "#,
        entry.lti_tool_resource_link_id,
        entry.user_id,
        entry.outcome,
        entry.tool_timestamp,
        entry.score_given,
        entry.score_maximum,
        entry.received_at,
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// Removes the entry that says that a learner's score waits for its grading: a final one came.
pub async fn delete_not_final(
    conn: &mut PgConnection,
    link_id: Uuid,
    user_id: Uuid,
) -> ModelResult<()> {
    sqlx::query!(
        r#"
DELETE FROM lti_tool_score_log_entries
WHERE lti_tool_resource_link_id = $1
  AND user_id = $2
  AND outcome = 'not_final'
        "#,
        link_id,
        user_id
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// The line item of an exercise, as staff see it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct LtiCourseLineItem {
    /// The id of the exercise's link.
    pub id: Uuid,
    pub link_title: String,
    pub score_maximum: i32,
    pub tool_name: String,
    /// `None` if the exercise has been removed.
    pub exercise_id: Option<Uuid>,
    pub exercise_name: String,
    /// How many rows its log has. A score that came many times counts once.
    pub log_entry_count: i64,
}

/// The line items of the course's exercises, whichever tool they belong to.
pub async fn get_course_line_items(
    conn: &mut PgConnection,
    course_id: Uuid,
) -> ModelResult<Vec<LtiCourseLineItem>> {
    let res = sqlx::query_as!(
        LtiCourseLineItem,
        r#"
SELECT rl.id,
  rl.title AS link_title,
  e.score_maximum,
  t.name AS tool_name,
  CASE
    WHEN e.deleted_at IS NULL THEN e.id
  END AS "exercise_id?",
  e.name AS exercise_name,
  (
    SELECT COUNT(*)
    FROM lti_tool_score_log_entries l
    WHERE l.lti_tool_resource_link_id = rl.id
      AND l.deleted_at IS NULL
  ) AS "log_entry_count!"
FROM lti_tool_resource_links rl
  JOIN lti_tool_registrations t ON t.id = rl.lti_tool_registration_id
  JOIN exercises e ON e.id = rl.exercise_id
WHERE rl.course_id = $1
  AND rl.deleted_at IS NULL
ORDER BY rl.created_at,
  rl.id
        "#,
        course_id
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

/// Scores of one learner that ended the same way.
#[derive(Debug, Clone, PartialEq)]
pub struct LtiToolScoreLogRow {
    pub id: Uuid,
    /// `None`, like the name and email, for a user who neither takes the course nor has launched the
    /// link: a tool may send any user it knows from elsewhere. Also when the user is not known.
    pub user_id: Option<Uuid>,
    pub first_name: Option<String>,
    pub last_name: Option<String>,
    pub email: Option<String>,
    pub outcome: String,
    pub score_given: Option<f64>,
    pub score_maximum: Option<f64>,
    pub times_received: i32,
    pub first_received_at: DateTime<Utc>,
    pub last_received_at: DateTime<Utc>,
    /// The rows on all pages.
    pub total_count: i64,
}

/// One page of a line item's log, the latest first. `None` if the course has no such line item.
pub async fn get_page(
    conn: &mut PgConnection,
    course_id: Uuid,
    link_id: Uuid,
    limit: i64,
    offset: i64,
) -> ModelResult<Option<Vec<LtiToolScoreLogRow>>> {
    let exists = sqlx::query_scalar!(
        r#"
SELECT EXISTS (
    SELECT 1
    FROM lti_tool_resource_links
    WHERE id = $1
      AND course_id = $2
      AND exercise_id IS NOT NULL
      AND deleted_at IS NULL
  ) AS "exists!"
        "#,
        link_id,
        course_id
    )
    .fetch_one(&mut *conn)
    .await?;
    if !exists {
        return Ok(None);
    }
    let res = sqlx::query_as!(
        LtiToolScoreLogRow,
        r#"
SELECT l.id,
  ud.user_id AS "user_id?",
  ud.first_name AS "first_name?",
  ud.last_name AS "last_name?",
  ud.email AS "email?",
  l.outcome,
  l.score_given,
  l.score_maximum,
  l.times_received,
  l.first_received_at,
  l.last_received_at,
  COUNT(*) OVER () AS "total_count!"
FROM lti_tool_score_log_entries l
  LEFT JOIN user_details ud ON ud.user_id = l.user_id
  AND (
    EXISTS (
      SELECT 1
      FROM user_course_settings ucs
      WHERE ucs.user_id = l.user_id
        AND ucs.current_course_id = $2
        AND ucs.deleted_at IS NULL
    )
    OR EXISTS (
      SELECT 1
      FROM lti_tool_resource_link_users lu
      WHERE lu.user_id = l.user_id
        AND lu.lti_tool_resource_link_id = l.lti_tool_resource_link_id
        AND lu.deleted_at IS NULL
    )
  )
WHERE l.lti_tool_resource_link_id = $1
  AND l.deleted_at IS NULL
ORDER BY l.last_received_at DESC,
  l.id
LIMIT $3 OFFSET $4
        "#,
        link_id,
        course_id,
        limit,
        offset
    )
    .fetch_all(conn)
    .await?;
    Ok(Some(res))
}

/// Removes up to `limit` rows whose latest score came before `cutoff`.
pub async fn delete_older_than(
    conn: &mut PgConnection,
    cutoff: DateTime<Utc>,
    limit: i64,
) -> ModelResult<u64> {
    let res = sqlx::query!(
        r#"
DELETE FROM lti_tool_score_log_entries
WHERE id IN (
    SELECT id
    FROM lti_tool_score_log_entries
    WHERE last_received_at < $1
    LIMIT $2 FOR UPDATE SKIP LOCKED
  )
        "#,
        cutoff,
        limit
    )
    .execute(conn)
    .await?;
    Ok(res.rows_affected())
}

#[cfg(test)]
mod tests {
    use chrono::Duration;

    use super::*;
    use crate::course_instance_enrollments::{self, NewCourseInstanceEnrollment};
    use crate::exercises;
    use crate::lti::lti_tool_resource_link_users;
    use crate::lti::lti_tool_resource_links::{self, LtiToolPlacement};
    use crate::test_helper::*;

    #[tokio::test]
    async fn repeats_share_a_row_that_expires_after_the_last_one() {
        insert_data!(:tx, :user, :org, :course, instance: _i, :course_module, :chapter, :page, :exercise);
        let tool = insert_lti_tool_registration(tx.as_mut()).await.id;
        let link = insert_lti_tool_exercise_link(tx.as_mut(), tool, course, Some(exercise))
            .await
            .id;
        let start = Utc::now();
        let entry = NewLtiToolScoreLogEntry {
            lti_tool_resource_link_id: link,
            user_id: Some(user),
            outcome: "deadline_passed",
            tool_timestamp: start,
            score_given: Some(1.0),
            score_maximum: Some(2.0),
            received_at: start,
        };
        record(tx.as_mut(), entry).await.unwrap();
        for hours in [1, 2] {
            let later = NewLtiToolScoreLogEntry {
                score_given: Some(2.0),
                received_at: start + Duration::hours(hours),
                ..entry
            };
            record(tx.as_mut(), later).await.unwrap();
        }
        let other = NewLtiToolScoreLogEntry {
            outcome: "locked",
            ..entry
        };
        record(tx.as_mut(), other).await.unwrap();

        let rows = get_page(tx.as_mut(), course, link, 10, 0)
            .await
            .unwrap()
            .unwrap();
        let rows: Vec<_> = rows
            .iter()
            .map(|row| (row.outcome.as_str(), row.times_received, row.score_given))
            .collect();
        assert_eq!(
            rows,
            [("deadline_passed", 3, Some(2.0)), ("locked", 1, Some(1.0)),]
        );

        let cutoff = start + Duration::minutes(90);
        for expected in [1, 0] {
            let deleted = delete_older_than(tx.as_mut(), cutoff, 10).await.unwrap();
            assert_eq!(deleted, expected);
        }
    }

    #[tokio::test]
    async fn staff_read_the_log_of_an_exercise_in_its_course() {
        insert_data!(:tx, :user, :org, :course, :instance, :course_module, :chapter, :page, :exercise);
        insert_data!(tx: tx; user: launched);
        insert_data!(tx: tx; user: stranger);
        insert_data!(tx: tx, user: user, org: org; course: other_course);
        let conn: &mut PgConnection = tx.as_mut();
        course_instance_enrollments::insert_enrollment_and_set_as_current(
            conn,
            NewCourseInstanceEnrollment {
                user_id: user,
                course_id: course,
                course_instance_id: instance.id,
            },
        )
        .await
        .unwrap();
        let tool = insert_lti_tool_registration(conn).await;
        let placed = insert_lti_tool_resource_link(conn, tool.id, course).await;
        let link = placed.id;
        lti_tool_resource_links::edit_for_testing(conn, link, |it| {
            it.placement = LtiToolPlacement::Exercise;
            it.exercise_id = Some(exercise);
        })
        .await
        .unwrap();
        lti_tool_resource_link_users::record(conn, link, launched)
            .await
            .unwrap();
        let start = Utc::now();
        for (minutes, user_id) in [(0, user), (1, launched), (2, stranger)] {
            let entry = NewLtiToolScoreLogEntry {
                lti_tool_resource_link_id: link,
                user_id: Some(user_id),
                outcome: "not_launched",
                tool_timestamp: start,
                score_given: None,
                score_maximum: None,
                received_at: start + Duration::minutes(minutes),
            };
            record(conn, entry).await.unwrap();
        }

        let row = exercises::get_by_id(conn, exercise).await.unwrap();
        let expected = LtiCourseLineItem {
            id: link,
            link_title: placed.title,
            score_maximum: row.score_maximum,
            tool_name: tool.name,
            exercise_id: Some(exercise),
            exercise_name: row.name,
            log_entry_count: 3,
        };
        let items = get_course_line_items(conn, course).await.unwrap();
        assert_eq!(items, std::slice::from_ref(&expected));
        assert_eq!(get_course_line_items(conn, other_course).await.unwrap(), []);

        // The latest first. The course has nothing to do with the stranger, so they stay unnamed.
        let mut shown = Vec::new();
        for offset in 0..3 {
            let rows = get_page(conn, course, link, 1, offset).await.unwrap();
            let [row] = &rows.unwrap()[..] else {
                panic!("one row a page");
            };
            assert_eq!(row.total_count, 3);
            assert_eq!(row.email.is_some(), row.user_id.is_some());
            shown.push(row.user_id);
        }
        assert_eq!(shown, [None, Some(launched), Some(user)]);
        let elsewhere = get_page(conn, other_course, link, 10, 0).await;
        assert_eq!(elsewhere.unwrap(), None);
        let unsaved = insert_lti_tool_exercise_link(conn, tool.id, course, None).await;
        let page = get_page(conn, course, unsaved.id, 10, 0).await;
        assert_eq!(page.unwrap(), None);

        exercises::edit_for_testing(conn, exercise, |it| it.deleted_at = Some(Utc::now()))
            .await
            .unwrap();
        let removed = LtiCourseLineItem {
            exercise_id: None,
            ..expected
        };
        let items = get_course_line_items(conn, course).await.unwrap();
        assert_eq!(items, [removed]);

        lti_tool_resource_links::delete(conn, link).await.unwrap();
        assert_eq!(get_course_line_items(conn, course).await.unwrap(), []);
        let deleted = get_page(conn, course, link, 10, 0).await.unwrap();
        assert_eq!(deleted, None);
    }
}
