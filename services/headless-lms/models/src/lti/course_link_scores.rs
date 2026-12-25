//! The platform links to a course's content, and how the scores of their learners are doing.

use utoipa::ToSchema;

use super::lti_platform_resource_links::{
    LtiLineItemProblem, LtiLineItemStatus, MAX_SHOWN_TITLE_CHARS,
};
use super::scored_content::get_course_contents;
use super::target::{CourseContent, LtiTarget};
use crate::prelude::*;

/// What a link to a course's content opens, for the teacher's list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type, ToSchema)]
#[sqlx(type_name = "text", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum LtiCourseContentKind {
    Course,
    Chapter,
    Page,
    Exercise,
}

impl LtiCourseContentKind {
    fn with_id(content: CourseContent) -> (Self, Uuid) {
        match content {
            CourseContent::Course { language_group } => (Self::Course, language_group),
            CourseContent::Chapter(id) => (Self::Chapter, id),
            CourseContent::Page(id) => (Self::Page, id),
            CourseContent::Exercise {
                exercise_language_group,
            } => (Self::Exercise, exercise_language_group),
        }
    }
}

/// A link that opens a course or something in it, on a platform that its scores are sent to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct CourseLinkScores {
    pub resource_link_id: Uuid,
    pub kind: LtiCourseContentKind,
    /// What the link opens is called here.
    pub title: String,
    /// Only for a chapter.
    pub chapter_number: Option<i32>,
    /// Only for a chapter or page of another language version than the one asked about.
    pub language_code: Option<String>,
    pub platform_name: String,
    /// The platform's name for its course that the link is in.
    pub context_title: Option<String>,
    /// The platform's name for the link. Anything can be in it.
    pub link_title: Option<String>,
    pub line_item: LtiLineItemStatus,
    pub line_item_problem: Option<LtiLineItemProblem>,
    /// When staff stopped the link's scores.
    pub scores_stopped_at: Option<DateTime<Utc>>,
    /// Learners whose score is still to be sent, or is tried again.
    pub waiting_learners: i64,
    /// Learners whose score was given up.
    pub failed_learners: i64,
    /// The latest reason why a learner's score has not arrived, among those that wait or were given up.
    pub last_error: Option<String>,
    /// What the platform answered then. `None` if it did not answer.
    pub last_http_status: Option<i32>,
}

/// The links to every language version of the course, in the order of platforms and content. Links to
/// deleted content are listed too, because the deletion may change what they report. Only learners whose
/// scores a resend would reach are counted.
pub async fn get_by_course(
    conn: &mut PgConnection,
    course_id: Uuid,
    course_language_group_id: Uuid,
) -> ModelResult<Vec<CourseLinkScores>> {
    let contents = get_course_contents(conn, course_language_group_id).await?;
    let targets: Vec<_> = contents.iter().copied().map(LtiTarget::Content).collect();
    let (kinds, ids): (Vec<_>, Vec<_>) = contents
        .into_iter()
        .map(LtiCourseContentKind::with_id)
        .unzip();
    let links = sqlx::query_as!(
        CourseLinkScores,
        r#"
WITH links AS (
  SELECT rl.*,
    content.kind,
    content.id AS content_id
  FROM UNNEST($3::text [], $4::text [], $5::uuid []) AS content(target, kind, id)
    JOIN lti_platform_resource_links rl ON rl.target = content.target
  WHERE rl.deleted_at IS NULL
),
learners AS (
  -- Without those who only opened something else through the link before it was pointed here.
  SELECT lu.lti_platform_resource_link_id AS link_id,
    s.*,
    EXISTS (
      SELECT 1
      FROM lti_score_changes sc
      WHERE sc.lti_platform_resource_link_id = rl.id
        AND (
          sc.user_id IS NULL
          OR sc.user_id = lu.user_id
        )
    ) AS has_change
  FROM links rl
    JOIN lti_platform_link_users lu ON lu.lti_platform_resource_link_id = rl.id
    AND lu.target = rl.target
    AND lu.deleted_at IS NULL
    LEFT JOIN lti_scores s ON s.lti_platform_resource_link_id = rl.id
    AND s.user_id = lu.user_id
),
totals AS (
  SELECT link_id,
    COUNT(*) FILTER (
      WHERE status IN ('waiting', 'failing')
        OR has_change
    ) AS waiting,
    COUNT(*) FILTER (
      WHERE status = 'given_up'
        AND NOT has_change
    ) AS failed,
    (
      ARRAY_AGG(
        last_error
        ORDER BY updated_at DESC
      ) FILTER (
        WHERE last_error IS NOT NULL
      )
    ) [1] AS last_error,
    (
      ARRAY_AGG(
        last_http_status
        ORDER BY updated_at DESC
      ) FILTER (
        WHERE last_error IS NOT NULL
      )
    ) [1] AS last_http_status
  FROM learners
  GROUP BY link_id
)
SELECT rl.id AS "resource_link_id!",
  rl.kind AS "kind!: LtiCourseContentKind",
  COALESCE(ch.name, p.title, e.title, asked.name) AS "title!",
  ch.chapter_number AS "chapter_number?",
  version.language_code AS "language_code?",
  pr.name AS "platform_name!",
  rl.context_title AS "context_title?",
  LEFT(NULLIF(TRIM(rl.title), ''), $6) AS "link_title?",
  CASE
    WHEN rl.line_item_url IS NOT NULL THEN 'confirmed'
    WHEN rl.named_line_item_url IS NOT NULL THEN 'named'
    ELSE 'missing'
  END AS "line_item!: LtiLineItemStatus",
  rl.line_item_problem AS "line_item_problem?",
  rl.scores_stopped_at AS "scores_stopped_at?",
  COALESCE(totals.waiting, 0) AS "waiting_learners!",
  COALESCE(totals.failed, 0) AS "failed_learners!",
  totals.last_error AS "last_error?",
  totals.last_http_status AS "last_http_status?"
FROM links rl
  JOIN lti_platform_deployments pd ON pd.id = rl.lti_platform_deployment_id
  JOIN lti_platform_registrations pr ON pr.id = pd.lti_platform_registration_id
  JOIN lti_course_publications cp ON cp.lti_platform_registration_id = pr.id
  AND cp.course_language_group_id = $2
  JOIN courses asked ON asked.id = $1
  LEFT JOIN chapters ch ON rl.kind = 'chapter'
  AND ch.id = rl.content_id
  LEFT JOIN pages p ON rl.kind = 'page'
  AND p.id = rl.content_id
  LEFT JOIN courses version ON version.id = COALESCE(ch.course_id, p.course_id)
  AND version.id <> asked.id
  LEFT JOIN LATERAL (
    -- Called as in the version asked about if it has the exercise.
    SELECT COALESCE(NULLIF(TRIM(e.name), ''), p.title) AS title
    FROM exercises e
      JOIN pages p ON p.id = e.page_id
    WHERE rl.kind = 'exercise'
      AND e.exercise_language_group_id = rl.content_id
    ORDER BY e.deleted_at IS NULL DESC,
      COALESCE(e.course_id = asked.id, FALSE) DESC,
      e.created_at,
      e.id
    LIMIT 1
  ) e ON TRUE
  LEFT JOIN totals ON totals.link_id = rl.id
WHERE pd.deleted_at IS NULL
  AND pr.deleted_at IS NULL
  AND cp.deleted_at IS NULL
  AND cp.grade_sync
  -- Without groups that have no exercise in any version, not even a deleted one to name them by.
  AND (
    rl.kind <> 'exercise'
    OR e.title IS NOT NULL
  )
ORDER BY pr.name,
  array_position(ARRAY ['course', 'chapter', 'page', 'exercise'], rl.kind),
  version.language_code NULLS FIRST,
  ch.chapter_number,
  "title!",
  rl.context_title,
  rl.title,
  rl.id
        "#,
        course_id,
        course_language_group_id,
        &targets as &[LtiTarget],
        &kinds as &[LtiCourseContentKind],
        &ids,
        MAX_SHOWN_TITLE_CHARS
    )
    .fetch_all(conn)
    .await?;
    Ok(links)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lti::lti_scores::{self, AcceptedScore, LtiScoreStatus, ScoreFailure};
    use crate::lti::{
        lti_course_publications, lti_platform_link_users, lti_platform_resource_links,
        lti_score_changes,
    };
    use crate::test_helper::*;

    /// A platform that the course's scores are sent to.
    async fn sending_platform(conn: &mut PgConnection, group: Uuid) -> Uuid {
        let registration = insert_lti_platform_registration(conn).await.id;
        lti_course_publications::publish(conn, group, registration, true)
            .await
            .unwrap();
        registration
    }

    async fn group_of(conn: &mut PgConnection, course: Uuid) -> Uuid {
        crate::courses::get_course_language_group_id(conn, course)
            .await
            .unwrap()
    }

    /// The course's only link.
    async fn listed(conn: &mut PgConnection, course: Uuid) -> CourseLinkScores {
        let group = group_of(conn, course).await;
        let mut links = get_by_course(conn, course, group).await.unwrap();
        assert_eq!(links.len(), 1);
        links.remove(0)
    }

    #[tokio::test]
    async fn learners_are_counted_by_what_became_of_their_score() {
        insert_data!(:tx, user: waiting, :org, :course);
        let conn: &mut PgConnection = tx.as_mut();
        let mut users = vec![waiting];
        for _ in 0..4 {
            let email = format!("{}@example.com", Uuid::new_v4());
            let user = crate::users::insert(conn, PKeyPolicy::Generate, &email, None, None);
            users.push(user.await.unwrap());
        }
        let group = group_of(conn, course).await;
        let registration = sending_platform(conn, group).await;
        let target = LtiTarget::Content(CourseContent::Course {
            language_group: group,
        });
        let link = insert_opened_lti_platform_link(conn, registration, target, &users).await;
        let counts = async |conn: &mut PgConnection| {
            let link = listed(conn, course).await;
            (link.waiting_learners, link.failed_learners)
        };
        assert_eq!(counts(conn).await, (0, 0));

        let mut savepoint = conn.begin().await.unwrap();
        lti_platform_resource_links::send_scores_again(&mut savepoint, link, None)
            .await
            .unwrap();
        savepoint.commit().await.unwrap();
        lti_score_changes::merge(conn, registration).await.unwrap();
        assert_eq!(counts(conn).await, (5, 0));

        let later = Utc::now() + chrono::Duration::hours(1);
        let failure = ScoreFailure {
            message: "The platform answered 403",
            http_status: Some(403),
            failing_since: Some(Utc::now()),
            retry_at: Some(later),
        };
        let accepted = AcceptedScore {
            digest: "digest",
            timestamp: Utc::now(),
            has_points: true,
        };
        for became in ["failing", "given up", "sent", "nothing"] {
            let id = lti_scores::get_next_due(conn, registration)
                .await
                .unwrap()
                .unwrap()
                .id;
            match became {
                "failing" => lti_scores::failed(conn, id, failure).await,
                "given up" => {
                    let last = ScoreFailure {
                        retry_at: None,
                        ..failure
                    };
                    lti_scores::failed(conn, id, last).await
                }
                "sent" => lti_scores::accepted(conn, id, accepted, later).await,
                _ => lti_scores::rest(conn, id, LtiScoreStatus::Nothing, later).await,
            }
            .unwrap();
        }
        let link = listed(conn, course).await;
        assert_eq!((link.waiting_learners, link.failed_learners), (2, 1));
        assert_eq!(link.last_http_status, Some(403));

        // What the link opened before counts no more.
        let other_target = LtiTarget::Exam(Uuid::new_v4());
        lti_platform_link_users::set_target_for_testing(conn, &users, other_target)
            .await
            .unwrap();
        assert_eq!(counts(conn).await, (0, 0));
    }

    #[tokio::test]
    async fn only_links_that_send_scores_of_the_course_are_listed() {
        insert_data!(:tx, :user, :org, :course, instance: _instance, course_module: _module, :chapter, :page, :exercise);
        insert_data!(tx: tx, user: user, org: org; course: translation, instance: _instance, course_module: _module, chapter: translated_chapter);
        insert_data!(tx: tx, user: user, org: org; course: other_course, instance: _instance, course_module: _module, chapter: other_chapter);
        let conn: &mut PgConnection = tx.as_mut();
        let group = make_language_version(conn, course, translation, "fi").await;
        let exercise_group =
            crate::exercise_language_groups::insert(conn, PKeyPolicy::Generate, group)
                .await
                .unwrap();
        crate::exercises::edit_for_testing(conn, exercise, |it| {
            it.exercise_language_group_id = Some(exercise_group);
            it.name = "Sums".to_string();
        })
        .await
        .unwrap();
        let other_group = group_of(conn, other_course).await;
        let exam = insert_lti_test_exam(conn, org).await;

        let sending = sending_platform(conn, group).await;
        lti_course_publications::publish(conn, other_group, sending, true)
            .await
            .unwrap();
        let silent = insert_lti_platform_registration(conn).await.id;
        lti_course_publications::publish(conn, group, silent, false)
            .await
            .unwrap();
        let unpublished = insert_lti_platform_registration(conn).await.id;

        let mut expected = Vec::new();
        for (target, kind) in [
            (
                LtiTarget::Content(CourseContent::Course {
                    language_group: group,
                }),
                LtiCourseContentKind::Course,
            ),
            (
                LtiTarget::Content(CourseContent::Chapter(chapter)),
                LtiCourseContentKind::Chapter,
            ),
            (
                LtiTarget::Content(CourseContent::Chapter(translated_chapter)),
                LtiCourseContentKind::Chapter,
            ),
            (
                LtiTarget::Content(CourseContent::Page(page)),
                LtiCourseContentKind::Page,
            ),
            (
                LtiTarget::Content(CourseContent::Exercise {
                    exercise_language_group: exercise_group,
                }),
                LtiCourseContentKind::Exercise,
            ),
        ] {
            let link = insert_lti_platform_resource_link(conn, sending, target).await;
            expected.push((link.id, kind));
            for registration in [silent, unpublished] {
                insert_lti_platform_resource_link(conn, registration, target).await;
            }
        }
        for target in [
            LtiTarget::Content(CourseContent::Course {
                language_group: other_group,
            }),
            LtiTarget::Content(CourseContent::Chapter(other_chapter)),
            LtiTarget::Exam(exam),
        ] {
            insert_lti_platform_resource_link(conn, sending, target).await;
        }
        lti_platform_resource_links::edit_for_testing(conn, expected[0].0, |it| {
            it.line_item_url = None;
            it.named_line_item_url = Some("x".to_string());
            it.line_item_problem = Some(LtiLineItemProblem::Gone);
            it.title = Some(" Week 1 ".to_string());
        })
        .await
        .unwrap();

        let links = get_by_course(conn, course, group).await.unwrap();
        let found: Vec<_> = links
            .iter()
            .map(|link| (link.resource_link_id, link.kind))
            .collect();
        assert_eq!(found, expected);
        let languages: Vec<_> = links
            .iter()
            .map(|link| link.language_code.as_deref())
            .collect();
        assert_eq!(languages, [None, None, Some("fi"), None, None]);
        assert_eq!(links[0].line_item, LtiLineItemStatus::Named);
        for link in &links[1..] {
            assert_eq!(link.line_item, LtiLineItemStatus::Confirmed);
        }
        assert_eq!(links[0].line_item_problem, Some(LtiLineItemProblem::Gone));
        assert_eq!(links[4].title, "Sums");
        assert_eq!(links[0].link_title.as_deref(), Some("Week 1"));
        assert_eq!(links[1].link_title, None);

        // The other version lists the same links.
        let from_translation = get_by_course(conn, translation, group).await.unwrap();
        assert_eq!(from_translation.len(), links.len());
    }
}
