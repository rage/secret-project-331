//! What a learner's score for a course, chapter, page or exercise is computed from. An exercise is
//! started once it is answered or has points, even zero.

use super::lti_course_publications;
use super::target::CourseContent;
use crate::prelude::*;

/// What the user's states in some exercises add up to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LtiPoints {
    /// `None` when no exercise has points yet, not even zero.
    pub score_given: Option<f64>,
    pub score_maximum: i64,
    pub exercises: i64,
    /// Exercises the user has answered or got points from.
    pub started: i64,
    /// Exercises in which the user has nothing left to do.
    pub finished: i64,
    pub waits_for_teacher: bool,
}

/// Sums what the exercise state updater wrote, so points set by a teacher count as shown to the user.
pub async fn get_points(
    conn: &mut PgConnection,
    user_id: Uuid,
    exercise_ids: &[Uuid],
) -> ModelResult<LtiPoints> {
    let res = sqlx::query_as!(
        LtiPoints,
        r#"
SELECT SUM(ues.score_given::numeric)::double precision AS score_given,
  COALESCE(SUM(e.score_maximum), 0) AS "score_maximum!",
  COUNT(*) AS "exercises!",
  COUNT(*) FILTER (
    WHERE ues.activity_progress <> 'initialized'
      OR ues.score_given IS NOT NULL
  ) AS "started!",
  COUNT(*) FILTER (
    WHERE ues.activity_progress IN ('submitted', 'completed')
  ) AS "finished!",
  COALESCE(
    BOOL_OR(
      ues.reviewing_stage = 'waiting_for_manual_grading'
      OR ues.grading_progress = 'pending-manual'
    ),
    FALSE
  ) AS "waits_for_teacher!"
FROM exercises e
  LEFT JOIN LATERAL (
    SELECT *
    FROM user_exercise_states
    WHERE user_id = $1
      AND exercise_id = e.id
      AND deleted_at IS NULL
    ORDER BY updated_at DESC
    LIMIT 1
  ) ues ON TRUE
WHERE e.id = ANY($2)
  AND e.deleted_at IS NULL
        "#,
        user_id,
        exercise_ids
    )
    .fetch_one(conn)
    .await?;
    Ok(res)
}

/// A completion of the course in one of its language versions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LtiCompletion {
    pub passed: bool,
    pub grade: Option<i32>,
    pub needs_to_be_reviewed: bool,
    pub prerequisite_modules_completed: bool,
    /// Failed by a confirmed cheating suspicion that has not been dismissed.
    pub is_failed_for_cheating: bool,
}

/// The user's completions of the default module, which stands for the course, in every language version.
pub async fn get_course_completions(
    conn: &mut PgConnection,
    user_id: Uuid,
    course_language_group_id: Uuid,
) -> ModelResult<Vec<LtiCompletion>> {
    let res = sqlx::query_as!(
        LtiCompletion,
        r#"
SELECT cmc.passed,
  cmc.grade,
  cmc.needs_to_be_reviewed,
  cmc.prerequisite_modules_completed,
  EXISTS (
    SELECT 1
    FROM cheating_confirmation_grade_snapshots s
    WHERE s.course_module_completion_id = cmc.id
      AND s.deleted_at IS NULL
  ) AS "is_failed_for_cheating!"
FROM course_module_completions cmc
  JOIN course_modules cm ON cm.id = cmc.course_module_id
  JOIN courses c ON c.id = cm.course_id
WHERE cmc.user_id = $1
  AND c.course_language_group_id = $2
  AND cm.name IS NULL
  AND cmc.deleted_at IS NULL
  AND cm.deleted_at IS NULL
  AND c.deleted_at IS NULL
        "#,
        user_id,
        course_language_group_id
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

/// An exercise that counts for a target in one of its language versions. Never one of an exam, even if
/// it has a chapter or is on a page of the course.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VersionExercise {
    /// The course, chapter or page that is the version. An exercise has its course.
    pub version_id: Uuid,
    pub exercise_id: Uuid,
}

/// The exercises that count for the content, as in its score source.
pub async fn get_exercises_of_content(
    conn: &mut PgConnection,
    content: CourseContent,
) -> ModelResult<Vec<VersionExercise>> {
    match content {
        CourseContent::Course { language_group } => {
            get_exercises_of_course_versions(conn, language_group).await
        }
        CourseContent::Chapter(id) => get_exercises_of_chapter_versions(conn, id).await,
        CourseContent::Page(id) => get_exercises_of_page_versions(conn, id).await,
        CourseContent::Exercise {
            exercise_language_group,
        } => get_exercise_versions(conn, exercise_language_group).await,
    }
}

/// The exercises of the course's language versions. Those outside chapters are in no module and give no
/// course points here either.
pub async fn get_exercises_of_course_versions(
    conn: &mut PgConnection,
    course_language_group_id: Uuid,
) -> ModelResult<Vec<VersionExercise>> {
    let res = sqlx::query_as!(
        VersionExercise,
        r#"
SELECT c.id AS version_id,
  e.id AS exercise_id
FROM courses c
  JOIN exercises e ON e.course_id = c.id
WHERE c.course_language_group_id = $1
  AND e.chapter_id IS NOT NULL
  AND e.deleted_at IS NULL
  AND c.deleted_at IS NULL
ORDER BY e.id
        "#,
        course_language_group_id
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

/// The exercise that a launch opens in each language version, one per course.
async fn get_exercise_versions(
    conn: &mut PgConnection,
    exercise_language_group_id: Uuid,
) -> ModelResult<Vec<VersionExercise>> {
    let mut versions =
        lti_course_publications::get_exercise_versions(conn, exercise_language_group_id).await?;
    // Ordered by course, and a launch takes the first of one.
    versions.dedup_by_key(|version| version.course_id);
    Ok(versions
        .into_iter()
        .filter_map(|version| {
            version.exercise_id.map(|exercise_id| VersionExercise {
                version_id: version.course_id,
                exercise_id,
            })
        })
        .collect())
}

/// The exercises of the chapter and of its counterparts in other language versions of the course: the
/// chapters whose front page is the same page in another language.
async fn get_exercises_of_chapter_versions(
    conn: &mut PgConnection,
    chapter_id: Uuid,
) -> ModelResult<Vec<VersionExercise>> {
    // Of several counterparts in one course, always the same one.
    let res = sqlx::query_as!(
        VersionExercise,
        r#"
WITH counterparts AS (
  SELECT DISTINCT ON (ch.course_id) ch.id
  FROM chapters named
    JOIN courses named_course ON named_course.id = named.course_id
    JOIN pages named_front ON named_front.id = named.front_page_id
    JOIN pages front ON front.page_language_group_id = named_front.page_language_group_id
    JOIN courses c ON c.id = front.course_id
    AND c.course_language_group_id = named_course.course_language_group_id
    JOIN chapters ch ON ch.course_id = c.id
    AND ch.front_page_id = front.id
  WHERE named.id = $1
    AND c.id <> named.course_id
    AND front.deleted_at IS NULL
    AND c.deleted_at IS NULL
    AND ch.deleted_at IS NULL
  ORDER BY ch.course_id,
    ch.created_at,
    ch.id
)
SELECT e.chapter_id AS "version_id!",
  e.id AS exercise_id
FROM exercises e
WHERE (
    e.chapter_id = $1
    OR e.chapter_id IN (
      SELECT id
      FROM counterparts
    )
  )
  AND e.exam_id IS NULL
  AND e.deleted_at IS NULL
ORDER BY e.id
        "#,
        chapter_id
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

/// The exercises of the page and of the same page in other language versions of the course.
async fn get_exercises_of_page_versions(
    conn: &mut PgConnection,
    page_id: Uuid,
) -> ModelResult<Vec<VersionExercise>> {
    // Of several counterparts in one course, always the same one.
    let res = sqlx::query_as!(
        VersionExercise,
        r#"
WITH counterparts AS (
  SELECT DISTINCT ON (p.course_id) p.id
  FROM pages named
    JOIN courses named_course ON named_course.id = named.course_id
    JOIN pages p ON p.page_language_group_id = named.page_language_group_id
    JOIN courses c ON c.id = p.course_id
    AND c.course_language_group_id = named_course.course_language_group_id
  WHERE named.id = $1
    AND c.id <> named.course_id
    AND p.deleted_at IS NULL
    AND c.deleted_at IS NULL
  ORDER BY p.course_id,
    p.created_at,
    p.id
)
SELECT e.page_id AS version_id,
  e.id AS exercise_id
FROM exercises e
WHERE (
    e.page_id = $1
    OR e.page_id IN (
      SELECT id
      FROM counterparts
    )
  )
  AND e.exam_id IS NULL
  AND e.deleted_at IS NULL
ORDER BY e.id
        "#,
        page_id
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

/// The version whose points count: the one in the language the user studies in if anything is started
/// there, else the one with the user's newest submission, else the one started last. `None` if nothing is
/// started in any.
pub async fn get_scored_version(
    conn: &mut PgConnection,
    user_id: Uuid,
    exercises: &[VersionExercise],
) -> ModelResult<Option<Uuid>> {
    let (version_ids, exercise_ids): (Vec<Uuid>, Vec<Uuid>) = exercises
        .iter()
        .map(|exercise| (exercise.version_id, exercise.exercise_id))
        .unzip();
    // Started as in get_points. Not by updated_at of the states, which every regrade changes. Submissions
    // are read by user only, because an index on the exercise would read everyone's.
    let res = sqlx::query_scalar!(
        r#"
WITH submitted AS MATERIALIZED (
  SELECT exercise_id,
    MAX(created_at) AS last_at
  FROM exercise_slide_submissions
  WHERE user_id = $1
    AND deleted_at IS NULL
  GROUP BY exercise_id
)
SELECT v.version_id AS "version_id!"
FROM UNNEST($2::uuid [], $3::uuid []) AS v(version_id, exercise_id)
  JOIN exercises e ON e.id = v.exercise_id
  JOIN user_exercise_states ues ON ues.exercise_id = e.id
  AND ues.user_id = $1
  AND ues.deleted_at IS NULL
  LEFT JOIN user_course_settings ucs ON ucs.current_course_id = e.course_id
  AND ucs.user_id = $1
  AND ucs.deleted_at IS NULL
  LEFT JOIN submitted ON submitted.exercise_id = e.id
WHERE ues.activity_progress <> 'initialized'
  OR ues.score_given IS NOT NULL
GROUP BY v.version_id
ORDER BY BOOL_OR(ucs.user_id IS NOT NULL) DESC,
  MAX(submitted.last_at) DESC NULLS LAST,
  MAX(ues.created_at) DESC,
  v.version_id
LIMIT 1
        "#,
        user_id,
        &version_ids,
        &exercise_ids
    )
    .fetch_optional(conn)
    .await?;
    Ok(res)
}
