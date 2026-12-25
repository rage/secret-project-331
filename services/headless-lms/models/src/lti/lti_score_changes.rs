//! Notes that scores must be looked at. Write paths that change a score add one in their own transaction,
//! which never waits for another one. The syncer brings them to `lti_scores` with [`merge`].
//!
//! A note may name more links than the change concerns: a score that the platform has already is not sent
//! again.

use std::collections::HashSet;

use super::scored_content::ScoredContent;
use super::target::{CourseContent, LtiTarget};
use crate::prelude::*;

/// What a note asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Type)]
#[sqlx(type_name = "lti_score_change_kind", rename_all = "snake_case")]
pub enum ScoreChangeKind {
    /// The score may differ. Points on the platform stay if there are none here.
    Changed,
    /// As changed, and points that are gone here may be removed from the platform.
    Reset,
    /// As reset, and the score is sent even if the platform has it.
    Resend,
}

/// The learner's state in some exercises changed.
pub async fn exercises_changed(
    conn: &mut PgConnection,
    user_id: Uuid,
    exercise_ids: &[Uuid],
    kind: ScoreChangeKind,
) -> ModelResult<()> {
    if exercise_ids.is_empty() {
        return Ok(());
    }
    let links = sqlx::query!(
        r#"
SELECT DISTINCT rl.id,
  rl.target
FROM lti_platform_link_users lu
  JOIN lti_platform_resource_links rl ON rl.id = lu.lti_platform_resource_link_id
WHERE lu.user_id = $1
  AND lu.deleted_at IS NULL
  AND rl.deleted_at IS NULL
        "#,
        user_id
    )
    .fetch_all(&mut *conn)
    .await?;
    // Runs on every submission, and almost no user has opened an LTI link.
    if links.is_empty() {
        return Ok(());
    }
    let exercises = sqlx::query!(
        "SELECT DISTINCT exam_id, page_id FROM exercises WHERE id = ANY($1)",
        exercise_ids
    )
    .fetch_all(&mut *conn)
    .await?;
    let changed: Vec<_> = exercises
        .into_iter()
        .map(|exercise| match exercise.exam_id {
            Some(id) => LtiTarget::Exam(id),
            None => CourseContent::Page(exercise.page_id).into(),
        })
        .collect();
    // Both at once, or a course that is split off in between would seem to be in two language groups.
    let targets: Vec<_> = links
        .iter()
        .map(|link| link.target)
        .chain(changed.iter().copied())
        .collect();
    let contents = ScoredContent::of_targets(conn, &targets).await?;
    let changed: HashSet<_> = changed
        .iter()
        .filter_map(|target| contents.get(target))
        .collect();
    let link_ids: Vec<_> = links
        .iter()
        .filter(|link| {
            contents
                .get(&link.target)
                .is_some_and(|content| changed.contains(content))
        })
        .map(|link| link.id)
        .collect();
    if link_ids.is_empty() {
        return Ok(());
    }
    sqlx::query!(
        "
INSERT INTO lti_score_changes (lti_platform_resource_link_id, user_id, kind)
SELECT link_id,
  $2,
  $3
FROM UNNEST($1::uuid []) AS link_id
        ",
        &link_ids,
        user_id,
        kind as ScoreChangeKind
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// Completions were created, changed or removed. Only those of the default module count, as in
/// [`super::target_scores::get_course_completions`].
pub async fn completions_changed(
    conn: &mut PgConnection,
    completion_ids: &[Uuid],
) -> ModelResult<()> {
    if completion_ids.is_empty() {
        return Ok(());
    }
    let completed = sqlx::query!(
        "
SELECT DISTINCT cmc.user_id,
  c.course_language_group_id
FROM course_module_completions cmc
  JOIN course_modules cm ON cm.id = cmc.course_module_id
  JOIN courses c ON c.id = cm.course_id
WHERE cmc.id = ANY($1)
  AND cm.name IS NULL
  AND cm.deleted_at IS NULL
        ",
        completion_ids
    )
    .fetch_all(&mut *conn)
    .await?;
    if completed.is_empty() {
        return Ok(());
    }
    let (users, targets): (Vec<_>, Vec<_>) = completed
        .into_iter()
        .map(|row| {
            let language_group = row.course_language_group_id;
            let target = LtiTarget::from(CourseContent::Course { language_group });
            (row.user_id, target)
        })
        .unzip();
    sqlx::query!(
        "
INSERT INTO lti_score_changes (lti_platform_resource_link_id, user_id, kind)
SELECT DISTINCT rl.id,
  lu.user_id,
  'reset'::lti_score_change_kind
FROM UNNEST($1::uuid [], $2::text []) AS completed(user_id, target)
  JOIN lti_platform_link_users lu ON lu.user_id = completed.user_id
  JOIN lti_platform_resource_links rl ON rl.id = lu.lti_platform_resource_link_id
  AND rl.target = completed.target
WHERE lu.deleted_at IS NULL
  AND rl.deleted_at IS NULL
        ",
        &users,
        &targets as &[LtiTarget]
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// The learner's result in the exam changed other than by an answer.
pub async fn exam_result_changed(
    conn: &mut PgConnection,
    exam_id: Uuid,
    user_id: Uuid,
    kind: ScoreChangeKind,
) -> ModelResult<()> {
    sqlx::query!(
        "
INSERT INTO lti_score_changes (lti_platform_resource_link_id, user_id, kind)
SELECT lti_platform_resource_link_id,
  user_id,
  $3
FROM lti_platform_link_users
WHERE user_id = $1
  AND target = $2
  AND deleted_at IS NULL
        ",
        user_id,
        LtiTarget::Exam(exam_id) as LtiTarget,
        kind as ScoreChangeKind
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// The scores of everyone may differ, of one platform or of all.
pub async fn content_changed(
    conn: &mut PgConnection,
    content: ScoredContent,
    registration_id: Option<Uuid>,
    kind: ScoreChangeKind,
) -> ModelResult<()> {
    let targets = content.targets(conn).await?;
    sqlx::query!(
        "
INSERT INTO lti_score_changes (lti_platform_resource_link_id, kind)
SELECT rl.id,
  $3
FROM lti_platform_resource_links rl
  JOIN lti_platform_deployments pd ON pd.id = rl.lti_platform_deployment_id
WHERE rl.target = ANY($1)
  AND rl.deleted_at IS NULL
  AND (
    $2::uuid IS NULL
    OR pd.lti_platform_registration_id = $2
  )
        ",
        &targets as &[LtiTarget],
        registration_id,
        kind as ScoreChangeKind
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// Links to the whole course on the platform report something else now, so what they reported may go.
pub async fn report_mode_changed(
    conn: &mut PgConnection,
    course_language_group_id: Uuid,
    registration_id: Uuid,
) -> ModelResult<()> {
    sqlx::query!(
        "
INSERT INTO lti_score_changes (lti_platform_resource_link_id, kind)
SELECT rl.id,
  'reset'
FROM lti_platform_resource_links rl
  JOIN lti_platform_deployments pd ON pd.id = rl.lti_platform_deployment_id
WHERE rl.target = $1
  AND rl.deleted_at IS NULL
  AND pd.lti_platform_registration_id = $2
        ",
        LtiTarget::Content(CourseContent::Course {
            language_group: course_language_group_id
        }) as LtiTarget,
        registration_id
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// The scores of one learner under the link may differ, or those of everyone.
pub async fn link_changed(
    conn: &mut PgConnection,
    resource_link_id: Uuid,
    user_id: Option<Uuid>,
    kind: ScoreChangeKind,
) -> ModelResult<()> {
    sqlx::query!(
        "
INSERT INTO lti_score_changes (lti_platform_resource_link_id, user_id, kind)
VALUES ($1, $2, $3)
        ",
        resource_link_id,
        user_id,
        kind as ScoreChangeKind
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// Brings the platform's notes to `lti_scores`. A failing score keeps its backoff unless it is to be sent
/// again. Call it only while holding the platform's lock.
pub async fn merge(conn: &mut PgConnection, registration_id: Uuid) -> ModelResult<()> {
    sqlx::query!(
        "
WITH taken AS (
  DELETE FROM lti_score_changes sc USING lti_platform_resource_links rl,
  lti_platform_deployments pd
  WHERE rl.id = sc.lti_platform_resource_link_id
    AND pd.id = rl.lti_platform_deployment_id
    AND pd.lti_platform_registration_id = $1
  RETURNING sc.*
),
wanted AS (
  -- Those who only opened something else through the link before it was pointed here are left out, except
  -- that a reset of everyone lets their old points be cleared once they open it.
  SELECT rl.id AS link_id,
    lu.user_id,
    BOOL_OR(taken.kind <> 'changed') AS may_clear,
    BOOL_OR(taken.kind = 'resend') AS is_resend
  FROM taken
    JOIN lti_platform_resource_links rl ON rl.id = taken.lti_platform_resource_link_id
    AND rl.deleted_at IS NULL
    JOIN lti_platform_link_users lu ON lu.lti_platform_resource_link_id = rl.id
    AND (
      lu.target = rl.target
      OR (
        taken.kind = 'reset'
        AND taken.user_id IS NULL
      )
    )
    AND lu.deleted_at IS NULL
    AND (
      taken.user_id IS NULL
      OR lu.user_id = taken.user_id
    )
  GROUP BY rl.id,
    lu.user_id
),
added AS (
  INSERT INTO lti_scores (lti_platform_resource_link_id, user_id, may_clear)
  SELECT link_id,
    user_id,
    may_clear
  FROM wanted
  ON CONFLICT (lti_platform_resource_link_id, user_id) DO NOTHING
),
known AS (
  SELECT s.id,
    wanted.may_clear,
    wanted.is_resend,
    s.status = 'failing'
    AND NOT wanted.is_resend AS keeps_failing
  FROM wanted
    JOIN lti_scores s ON s.lti_platform_resource_link_id = wanted.link_id
    AND s.user_id = wanted.user_id
)
UPDATE lti_scores s
SET is_changed = TRUE,
  may_clear = s.may_clear
  OR known.may_clear,
  sent_digest = CASE
    WHEN NOT known.is_resend THEN s.sent_digest
  END,
  status = CASE
    WHEN known.keeps_failing THEN s.status
    ELSE 'waiting'
  END,
  due_at = CASE
    WHEN known.keeps_failing THEN s.due_at
    ELSE now()
  END,
  failure_count = CASE
    WHEN known.keeps_failing THEN s.failure_count
    ELSE 0
  END,
  failing_since = CASE
    WHEN known.keeps_failing THEN s.failing_since
  END,
  last_error = CASE
    WHEN known.keeps_failing THEN s.last_error
  END,
  last_http_status = CASE
    WHEN known.keeps_failing THEN s.last_http_status
  END
FROM known
WHERE s.id = known.id
        ",
        registration_id
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// When the oldest note was made. The syncer takes them within minutes, so an old one means that it is not
/// running.
pub async fn get_oldest_time(conn: &mut PgConnection) -> ModelResult<Option<DateTime<Utc>>> {
    let res = sqlx::query_scalar!("SELECT min(created_at) FROM lti_score_changes")
        .fetch_one(conn)
        .await?;
    Ok(res)
}

/// A note that scores under a link may differ from what the platform has.
#[derive(Debug, Clone, PartialEq)]
pub struct LtiScoreChange {
    pub id: Uuid,
    pub created_at: DateTime<Utc>,
    pub lti_platform_resource_link_id: Uuid,
    /// `None` when it is about everyone's scores.
    pub user_id: Option<Uuid>,
    pub kind: ScoreChangeKind,
}

/// Every platform's notes that [`merge`] has not taken yet, the oldest first.
pub async fn get_all(conn: &mut PgConnection) -> ModelResult<Vec<LtiScoreChange>> {
    let res = sqlx::query_as!(
        LtiScoreChange,
        "
SELECT *
FROM lti_score_changes
ORDER BY created_at
        "
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

/// Adds a note as if it had been made at `created_at`.
///
/// Only for test setup: use [`link_changed`] otherwise.
pub async fn insert_for_testing(
    conn: &mut PgConnection,
    resource_link_id: Uuid,
    user_id: Option<Uuid>,
    kind: ScoreChangeKind,
    created_at: DateTime<Utc>,
) -> ModelResult<()> {
    sqlx::query!(
        "
INSERT INTO lti_score_changes (lti_platform_resource_link_id, user_id, kind, created_at)
VALUES ($1, $2, $3, $4)
        ",
        resource_link_id,
        user_id,
        kind as ScoreChangeKind,
        created_at
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// Removes notes without sending the scores they are about.
///
/// Only for tests: the platform would keep old scores until the daily look. [`merge`] takes notes.
pub async fn delete_for_testing(conn: &mut PgConnection, ids: &[Uuid]) -> ModelResult<()> {
    sqlx::query!("DELETE FROM lti_score_changes WHERE id = ANY($1)", ids)
        .execute(conn)
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::language_versions::membership;
    use crate::library::language_versions::types::{
        JoinLanguageVersionRequest, SplitLanguageVersionRequest,
    };
    use crate::lti::exam_scores::test_exam::TestExam;
    use crate::lti::lti_scores::{self, AcceptedScore, DueScore, ScoreFailure};
    use crate::lti::{
        LtiRegistrationState, lti_platform_deployments, lti_platform_link_users,
        lti_platform_registrations, lti_platform_resource_links,
    };
    use crate::test_helper::*;

    async fn due(conn: &mut PgConnection, registration: Uuid) -> Option<DueScore> {
        merge(conn, registration).await.unwrap();
        lti_scores::get_next_due(conn, registration).await.unwrap()
    }

    /// A link to each target, which the user has opened.
    async fn opened(
        conn: &mut PgConnection,
        registration: Uuid,
        user: Uuid,
        targets: &[LtiTarget],
    ) -> HashSet<Uuid> {
        let mut links = HashSet::new();
        for &target in targets {
            let link = insert_opened_lti_platform_link(conn, registration, target, &[user]).await;
            links.insert(link);
        }
        take_noted_lti_links(conn).await;
        links
    }

    async fn exercise_target(conn: &mut PgConnection, exercise: Uuid) -> LtiTarget {
        let exercise = crate::exercises::get_by_id(conn, exercise).await.unwrap();
        let exercise_language_group = exercise.exercise_language_group_id.unwrap();
        CourseContent::Exercise {
            exercise_language_group,
        }
        .into()
    }

    #[tokio::test]
    async fn a_link_of_each_kind_is_found_from_an_exercise_in_it() {
        insert_data!(:tx, :user, :org, :course, instance: _instance, course_module: _module, :chapter, :page, :exercise);
        let conn: &mut PgConnection = tx.as_mut();
        let registration = insert_lti_platform_registration(conn).await.id;
        let language_group = crate::courses::get_course_language_group_id(conn, course)
            .await
            .unwrap();
        let exam = TestExam::insert(conn, org, course, page, chapter).await;

        let in_course = [
            CourseContent::Course { language_group }.into(),
            CourseContent::Chapter(chapter).into(),
            CourseContent::Page(page).into(),
            exercise_target(conn, exercise).await,
        ];
        let in_exam = [LtiTarget::Exam(exam.id)];
        let course_links = opened(conn, registration, user, &in_course).await;
        let exam_links = opened(conn, registration, user, &in_exam).await;

        let course_content = ScoredContent::Course { language_group };
        let exam_content = ScoredContent::Exam(exam.id);
        for (exercise, content, targets, links) in [
            (exercise, course_content, &in_course[..], course_links),
            (exam.exercises[0], exam_content, &in_exam, exam_links),
        ] {
            exercises_changed(conn, user, &[exercise], ScoreChangeKind::Changed)
                .await
                .unwrap();
            assert_eq!(take_noted_lti_links(conn).await, links);
            content_changed(conn, content, None, ScoreChangeKind::Changed)
                .await
                .unwrap();
            assert_eq!(take_noted_lti_links(conn).await, links);
            for &target in targets {
                let found = ScoredContent::of_target(conn, target).await;
                assert_eq!(found.unwrap(), Some(content));
            }
        }
    }

    #[tokio::test]
    async fn a_link_whose_content_is_gone_finds_nothing() {
        insert_data!(:tx, :user, :org, :course, instance: _instance, course_module: _module, chapter: _chapter, page: _page, :exercise);
        let conn: &mut PgConnection = tx.as_mut();
        let registration = insert_lti_platform_registration(conn).await.id;
        let gone = Uuid::new_v4();
        for content in [
            CourseContent::Chapter(gone),
            CourseContent::Page(gone),
            CourseContent::Exercise {
                exercise_language_group: gone,
            },
        ] {
            let target = content.into();
            opened(conn, registration, user, &[target]).await;
            let found = ScoredContent::of_target(conn, target).await;
            assert_eq!(found.unwrap(), None);
            exercises_changed(conn, user, &[exercise], ScoreChangeKind::Changed)
                .await
                .unwrap();
            assert_eq!(take_noted_lti_links(conn).await, HashSet::new());
        }
    }

    #[tokio::test]
    async fn a_link_follows_its_content_when_a_course_is_split_off() {
        insert_data!(:tx, :user, :org, :course);
        insert_data!(tx: tx, user: user, org: org; course: moving, instance: _instance, course_module: _module, chapter: chapter, page: page, exercise: exercise);
        let conn: &mut PgConnection = tx.as_mut();
        crate::courses::edit_for_testing(conn, moving, |it| it.language_code = "fi-FI".to_string())
            .await
            .unwrap();
        let before = crate::courses::get_course_language_group_id(conn, course)
            .await
            .unwrap();
        let registration = insert_lti_platform_registration(conn).await.id;
        let targets = [
            CourseContent::Chapter(chapter).into(),
            CourseContent::Page(page).into(),
            exercise_target(conn, exercise).await,
        ];
        let links = opened(conn, registration, user, &targets).await;

        let preview = membership::join_preview(conn, before, moving)
            .await
            .unwrap();
        let request = JoinLanguageVersionRequest {
            course_id: moving,
            expected_student_count: preview.expected_student_count,
        };
        membership::join_course(conn, before, user, &request)
            .await
            .unwrap();
        take_noted_lti_links(conn).await;
        let in_group = async |conn: &mut PgConnection, language_group| {
            let content = ScoredContent::Course { language_group };
            content_changed(conn, content, None, ScoreChangeKind::Changed)
                .await
                .unwrap();
            take_noted_lti_links(conn).await
        };
        assert_eq!(in_group(conn, before).await, links);

        let preview = membership::split_preview(conn, before, moving)
            .await
            .unwrap();
        let request = SplitLanguageVersionRequest {
            course_id: moving,
            expected_student_count: preview.expected_student_count,
        };
        membership::split_course(conn, before, user, &request)
            .await
            .unwrap();
        take_noted_lti_links(conn).await;
        let after = crate::courses::get_course_language_group_id(conn, moving)
            .await
            .unwrap();
        assert_ne!(after, before);
        assert_eq!(in_group(conn, before).await, HashSet::new());
        assert_eq!(in_group(conn, after).await, links);
        for target in targets {
            let found = ScoredContent::of_target(conn, target).await;
            let language_group = after;
            assert_eq!(
                found.unwrap(),
                Some(ScoredContent::Course { language_group })
            );
        }
    }

    #[tokio::test]
    async fn a_note_reaches_who_opened_what_the_link_opens_now() {
        insert_data!(:tx, :user);
        insert_data!(tx: tx; user: before);
        insert_data!(tx: tx; user: elsewhere);
        let conn: &mut PgConnection = tx.as_mut();
        let exam = Uuid::new_v4();
        let registration = insert_lti_platform_registration(conn).await.id;
        let other = insert_lti_platform_registration(conn).await.id;
        let target = LtiTarget::Exam(exam);
        let opened = [user, before];
        let link = insert_opened_lti_platform_link(conn, registration, target, &opened).await;
        insert_opened_lti_platform_link(conn, other, target, &[elsewhere]).await;
        let other_target = LtiTarget::Exam(Uuid::new_v4());
        lti_platform_link_users::set_target_for_testing(conn, &[before], other_target)
            .await
            .unwrap();

        let content = ScoredContent::Exam(exam);
        content_changed(conn, content, Some(registration), ScoreChangeKind::Changed)
            .await
            .unwrap();
        let score = due(conn, registration).await.unwrap();
        assert_eq!((score.resource_link_id, score.user_id), (link, user));
        let later = Utc::now() + chrono::Duration::days(1);
        lti_scores::rest(conn, score.id, lti_scores::LtiScoreStatus::Nothing, later)
            .await
            .unwrap();
        assert!(due(conn, registration).await.is_none());
        assert!(due(conn, other).await.is_none());
        content_changed(conn, content, None, ScoreChangeKind::Changed)
            .await
            .unwrap();
        assert_eq!(due(conn, other).await.unwrap().user_id, elsewhere);
    }

    #[tokio::test]
    async fn points_of_what_the_link_opened_before_may_be_cleared() {
        insert_data!(:tx, :user);
        let conn: &mut PgConnection = tx.as_mut();
        let registration = insert_lti_platform_registration(conn).await.id;
        let target = LtiTarget::Exam(Uuid::new_v4());
        let link = insert_opened_lti_platform_link(conn, registration, target, &[user]).await;
        let open = async |conn: &mut PgConnection, target: LtiTarget| {
            lti_platform_link_users::set_target_for_testing(conn, &[user], target)
                .await
                .unwrap();
        };
        open(conn, LtiTarget::Exam(Uuid::new_v4())).await;
        link_changed(conn, link, None, ScoreChangeKind::Reset)
            .await
            .unwrap();
        let score = due(conn, registration).await.unwrap();
        assert!(score.sub.is_none());
        assert!(score.may_clear);
        let later = Utc::now() + chrono::Duration::days(1);
        lti_scores::rest(conn, score.id, lti_scores::LtiScoreStatus::Nothing, later)
            .await
            .unwrap();

        open(conn, target).await;
        link_changed(conn, link, Some(user), ScoreChangeKind::Changed)
            .await
            .unwrap();
        assert!(due(conn, registration).await.unwrap().may_clear);
    }

    #[derive(Debug, Clone, Copy)]
    enum Removed {
        Platform,
        Deployment,
        Link,
    }

    /// Notes of platforms and links that get nothing are taken too, or they would pile up.
    #[tokio::test]
    async fn only_active_platforms_and_kept_links_have_due_scores() {
        insert_data!(:tx, :user);
        let conn: &mut PgConnection = tx.as_mut();
        let target = LtiTarget::Exam(Uuid::new_v4());
        for removed in [Removed::Platform, Removed::Deployment, Removed::Link] {
            let registration = insert_lti_platform_registration(conn).await.id;
            let link = insert_opened_lti_platform_link(conn, registration, target, &[user]).await;
            link_changed(conn, link, None, ScoreChangeKind::Changed)
                .await
                .unwrap();
            merge(conn, registration).await.unwrap();
            let with_work = lti_scores::get_registrations_with_work(conn).await.unwrap();
            assert_eq!(with_work, [registration]);

            match removed {
                Removed::Platform => {
                    let inactive = LtiRegistrationState::Inactive;
                    lti_platform_registrations::set_state(conn, registration, inactive)
                        .await
                        .map(|_| ())
                }
                Removed::Deployment => {
                    let link = lti_platform_resource_links::get_by_id(conn, link)
                        .await
                        .unwrap();
                    lti_platform_deployments::delete(conn, link.lti_platform_deployment_id).await
                }
                Removed::Link => lti_platform_resource_links::delete(conn, link).await,
            }
            .unwrap();
            let with_work = lti_scores::get_registrations_with_work(conn).await.unwrap();
            assert!(with_work.is_empty(), "{removed:?}");
            link_changed(conn, link, None, ScoreChangeKind::Changed)
                .await
                .unwrap();
            let with_work = lti_scores::get_registrations_with_work(conn).await.unwrap();
            assert_eq!(with_work, [registration], "{removed:?}");
            merge(conn, registration).await.unwrap();
            assert_eq!(get_oldest_time(conn).await.unwrap(), None);
        }
    }

    #[tokio::test]
    async fn only_sending_again_forgets_failures_and_what_was_sent() {
        insert_data!(:tx, :user);
        let conn: &mut PgConnection = tx.as_mut();
        let registration = insert_lti_platform_registration(conn).await.id;
        let target = LtiTarget::Exam(Uuid::new_v4());
        let link = insert_opened_lti_platform_link(conn, registration, target, &[user]).await;
        let note = async |conn: &mut PgConnection, kind| {
            link_changed(conn, link, Some(user), kind).await.unwrap();
        };
        let now = Utc::now();
        let later = now + chrono::Duration::days(1);
        note(conn, ScoreChangeKind::Changed).await;
        let id = due(conn, registration).await.unwrap().id;
        let score = AcceptedScore {
            digest: "digest",
            timestamp: now,
            has_points: true,
        };
        lti_scores::accepted(conn, id, score, later).await.unwrap();
        assert!(due(conn, registration).await.is_none());
        for (kind, may_clear, sent_digest) in [
            (ScoreChangeKind::Changed, false, Some("digest")),
            (ScoreChangeKind::Reset, true, Some("digest")),
            // Several notes at once leave the strongest.
            (ScoreChangeKind::Resend, true, None),
        ] {
            note(conn, kind).await;
            note(conn, ScoreChangeKind::Changed).await;
            let score = due(conn, registration).await.unwrap();
            assert_eq!(score.may_clear, may_clear, "{kind:?}");
            assert_eq!(score.sent_digest.as_deref(), sent_digest, "{kind:?}");
        }

        let failure = ScoreFailure {
            message: "Failed",
            http_status: None,
            failing_since: Some(now),
            retry_at: Some(later),
        };
        lti_scores::failed(conn, id, failure).await.unwrap();
        note(conn, ScoreChangeKind::Changed).await;
        assert!(due(conn, registration).await.is_none());
        note(conn, ScoreChangeKind::Resend).await;
        assert_eq!(due(conn, registration).await.unwrap().failure_count, 0);

        // A change starts one that was given up over.
        let last = ScoreFailure {
            retry_at: None,
            ..failure
        };
        lti_scores::failed(conn, id, last).await.unwrap();
        assert!(due(conn, registration).await.is_none());
        note(conn, ScoreChangeKind::Changed).await;
        assert_eq!(due(conn, registration).await.unwrap().failure_count, 0);
    }
}
