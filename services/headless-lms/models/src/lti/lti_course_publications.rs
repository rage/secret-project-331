//! Courses published to a platform registration.

use utoipa::ToSchema;

use super::LtiRegistrationState;
use super::target::{CourseContent, LtiTarget};
use crate::prelude::*;

/// What a link to the whole course reports to the platform.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type, ToSchema)]
#[sqlx(type_name = "lti_report_mode", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum LtiReportMode {
    Points,
    /// Whether the course module is completed.
    Completion,
    /// The grade of the completion.
    Grade,
}

/// Lets a platform open the course and everything in it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct LtiCoursePublication {
    pub id: Uuid,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
    /// Covers every language version of the course.
    pub course_language_group_id: Uuid,
    pub lti_platform_registration_id: Uuid,
    pub grade_sync: bool,
    pub report_mode: LtiReportMode,
}

/// A platform that the course is or can be published to.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct CoursePublicationPlatform {
    pub registration_id: Uuid,
    pub name: String,
    pub state: LtiRegistrationState,
    /// Whether scores are sent to the platform. `None` when the course is not published to it.
    pub grade_sync: Option<bool>,
    /// What a link to the whole course reports. `None` when the course is not published to it.
    pub report_mode: Option<LtiReportMode>,
    /// How many learners have opened the whole course from the platform.
    pub learner_count: i64,
}

/// Where a launch target is in one language version of its course.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CourseTargetVersion {
    pub course_id: Uuid,
    pub course_language_group_id: Uuid,
    pub language_code: String,
    pub is_draft: bool,
    pub course_slug: String,
    pub organization_slug: String,
    /// `None` when the target is the course itself.
    pub page_path: Option<String>,
    /// `None` when the target is not an exercise.
    pub exercise_id: Option<Uuid>,
}

/// A language version that a platform can open. Its organization is there for checking permissions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublishedCourseVersion {
    pub course_id: Uuid,
    pub course_language_group_id: Uuid,
    pub organization_id: Uuid,
    pub name: String,
    pub language_code: String,
}

/// A chapter that a teacher can pick in the platform.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickableChapter {
    pub id: Uuid,
    pub chapter_number: i32,
    pub name: String,
    /// `None` if there is none that learners can see. A launch cannot open the chapter then.
    pub front_page_id: Option<Uuid>,
}

/// A page that a teacher can pick in the platform. Never a chapter's front page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickablePage {
    pub id: Uuid,
    /// `None` for a page outside the chapters.
    pub chapter_id: Option<Uuid>,
    pub title: String,
}

/// An exercise that a teacher can pick in the platform.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickableExercise {
    pub exercise_language_group_id: Uuid,
    pub page_id: Uuid,
    pub name: String,
}

/// Publishes the course to the platform, or changes whether scores are sent if it already is. What
/// is reported stays as it was, points at first.
pub async fn publish(
    conn: &mut PgConnection,
    course_language_group_id: Uuid,
    registration_id: Uuid,
    grade_sync: bool,
) -> ModelResult<LtiCoursePublication> {
    let res = sqlx::query_as!(
        LtiCoursePublication,
        r#"
INSERT INTO lti_course_publications (
    course_language_group_id,
    lti_platform_registration_id,
    grade_sync
  )
VALUES ($1, $2, $3)
ON CONFLICT (course_language_group_id, lti_platform_registration_id, deleted_at) DO UPDATE
SET grade_sync = EXCLUDED.grade_sync
RETURNING *
        "#,
        course_language_group_id,
        registration_id,
        grade_sync
    )
    .fetch_one(conn)
    .await?;
    Ok(res)
}

/// Publishes the course to the platform, or changes the settings if it already is.
pub async fn upsert(
    conn: &mut PgConnection,
    course_language_group_id: Uuid,
    registration_id: Uuid,
    grade_sync: bool,
    report_mode: LtiReportMode,
) -> ModelResult<LtiCoursePublication> {
    let res = sqlx::query_as!(
        LtiCoursePublication,
        r#"
INSERT INTO lti_course_publications (
    course_language_group_id,
    lti_platform_registration_id,
    grade_sync,
    report_mode
  )
VALUES ($1, $2, $3, $4)
ON CONFLICT (course_language_group_id, lti_platform_registration_id, deleted_at) DO UPDATE
SET grade_sync = EXCLUDED.grade_sync,
  report_mode = EXCLUDED.report_mode
RETURNING *
        "#,
        course_language_group_id,
        registration_id,
        grade_sync,
        report_mode as LtiReportMode
    )
    .fetch_one(conn)
    .await?;
    Ok(res)
}

/// `None` means a launch from the platform into the course must be refused.
pub async fn get_by_course_language_group_and_registration(
    conn: &mut PgConnection,
    course_language_group_id: Uuid,
    registration_id: Uuid,
) -> ModelResult<Option<LtiCoursePublication>> {
    let res = sqlx::query_as!(
        LtiCoursePublication,
        r#"
SELECT *
FROM lti_course_publications
WHERE course_language_group_id = $1
  AND lti_platform_registration_id = $2
  AND deleted_at IS NULL
        "#,
        course_language_group_id,
        registration_id
    )
    .fetch_optional(conn)
    .await?;
    Ok(res)
}

/// The publication, locked until the transaction ends, so that changes to it come one after another.
pub async fn get_for_update(
    conn: &mut PgConnection,
    course_language_group_id: Uuid,
    registration_id: Uuid,
) -> ModelResult<Option<LtiCoursePublication>> {
    let res = sqlx::query_as!(
        LtiCoursePublication,
        r#"
SELECT *
FROM lti_course_publications
WHERE course_language_group_id = $1
  AND lti_platform_registration_id = $2
  AND deleted_at IS NULL FOR
UPDATE
        "#,
        course_language_group_id,
        registration_id
    )
    .fetch_optional(conn)
    .await?;
    Ok(res)
}

/// Changes what links to the whole course report. Queues no scores: call
/// [`super::lti_score_changes::report_mode_changed`] in the same transaction.
pub async fn update_report_mode(
    conn: &mut PgConnection,
    id: Uuid,
    report_mode: LtiReportMode,
) -> ModelResult<()> {
    sqlx::query!(
        "
UPDATE lti_course_publications
SET report_mode = $2
WHERE id = $1
  AND deleted_at IS NULL
        ",
        id,
        report_mode as LtiReportMode
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// Whether the course is published to any platform, also a deactivated one.
pub async fn is_published(
    conn: &mut PgConnection,
    course_language_group_id: Uuid,
) -> ModelResult<bool> {
    let res = sqlx::query_scalar!(
        r#"
SELECT EXISTS (
    SELECT 1
    FROM lti_course_publications publications
      JOIN lti_platform_registrations registrations ON registrations.id = publications.lti_platform_registration_id
    WHERE publications.course_language_group_id = $1
      AND publications.deleted_at IS NULL
      AND registrations.deleted_at IS NULL
  ) AS "exists!"
        "#,
        course_language_group_id
    )
    .fetch_one(conn)
    .await?;
    Ok(res)
}

/// The active platforms, and any other the course is published to.
pub async fn get_platforms_for_course(
    conn: &mut PgConnection,
    course_language_group_id: Uuid,
) -> ModelResult<Vec<CoursePublicationPlatform>> {
    let res = sqlx::query_as!(
        CoursePublicationPlatform,
        r#"
SELECT registrations.id AS registration_id,
  registrations.name,
  registrations.state,
  publications.grade_sync AS "grade_sync?",
  publications.report_mode AS "report_mode?",
  (
    SELECT COUNT(DISTINCT lu.user_id)
    FROM lti_platform_resource_links rl
      JOIN lti_platform_deployments pd ON pd.id = rl.lti_platform_deployment_id
      JOIN lti_platform_link_users lu ON lu.lti_platform_resource_link_id = rl.id
      AND lu.target = rl.target
    WHERE pd.lti_platform_registration_id = registrations.id
      AND rl.target = $2
      AND rl.deleted_at IS NULL
      AND pd.deleted_at IS NULL
      AND lu.deleted_at IS NULL
  ) AS "learner_count!"
FROM lti_platform_registrations registrations
  LEFT JOIN lti_course_publications publications ON publications.course_language_group_id = $1
  AND publications.lti_platform_registration_id = registrations.id
  AND publications.deleted_at IS NULL
WHERE registrations.deleted_at IS NULL
  AND (
    registrations.state = 'active'
    OR publications.id IS NOT NULL
  )
ORDER BY registrations.name,
  registrations.id
        "#,
        course_language_group_id,
        LtiTarget::from(CourseContent::Course {
            language_group: course_language_group_id
        }) as LtiTarget
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

/// The course's language versions, oldest first.
pub async fn get_course_versions(
    conn: &mut PgConnection,
    course_language_group_id: Uuid,
) -> ModelResult<Vec<CourseTargetVersion>> {
    let res = sqlx::query_as!(
        CourseTargetVersion,
        r#"
SELECT courses.id AS course_id,
  courses.course_language_group_id,
  courses.language_code,
  courses.is_draft,
  courses.slug AS course_slug,
  organizations.slug AS organization_slug,
  NULL::text AS page_path,
  NULL::uuid AS exercise_id
FROM courses
  JOIN organizations ON organizations.id = courses.organization_id
WHERE courses.course_language_group_id = $1
  AND courses.deleted_at IS NULL
  AND organizations.deleted_at IS NULL
ORDER BY courses.created_at,
  courses.id
        "#,
        course_language_group_id
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

/// The page and its counterparts in the course's other language versions, the page itself first.
/// Empty if the page or its course is gone, or if the page is not in a course.
pub async fn get_page_versions(
    conn: &mut PgConnection,
    page_id: Uuid,
) -> ModelResult<Vec<CourseTargetVersion>> {
    let res = sqlx::query_as!(
        CourseTargetVersion,
        r#"
SELECT courses.id AS course_id,
  courses.course_language_group_id,
  courses.language_code,
  courses.is_draft,
  courses.slug AS course_slug,
  organizations.slug AS organization_slug,
  pages.url_path AS "page_path?",
  NULL::uuid AS exercise_id
FROM pages named
  JOIN courses named_course ON named_course.id = named.course_id
  JOIN pages ON pages.id = named.id
  OR pages.page_language_group_id = named.page_language_group_id
  JOIN courses ON courses.id = pages.course_id
  AND courses.course_language_group_id = named_course.course_language_group_id
  JOIN organizations ON organizations.id = courses.organization_id
WHERE named.id = $1
  AND named.deleted_at IS NULL
  AND named_course.deleted_at IS NULL
  AND pages.deleted_at IS NULL
  AND courses.deleted_at IS NULL
  AND organizations.deleted_at IS NULL
ORDER BY pages.id = named.id DESC,
  courses.created_at,
  courses.id
        "#,
        page_id
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

/// The exercise in each language version that has it, oldest course first.
pub async fn get_exercise_versions(
    conn: &mut PgConnection,
    exercise_language_group_id: Uuid,
) -> ModelResult<Vec<CourseTargetVersion>> {
    let res = sqlx::query_as!(
        CourseTargetVersion,
        r#"
SELECT courses.id AS course_id,
  courses.course_language_group_id,
  courses.language_code,
  courses.is_draft,
  courses.slug AS course_slug,
  organizations.slug AS organization_slug,
  pages.url_path AS "page_path?",
  exercises.id AS "exercise_id?"
FROM exercises
  JOIN pages ON pages.id = exercises.page_id
  JOIN exercise_language_groups groups ON groups.id = exercises.exercise_language_group_id
  JOIN courses ON courses.id = exercises.course_id
  AND courses.course_language_group_id = groups.course_language_group_id
  JOIN organizations ON organizations.id = courses.organization_id
WHERE exercises.exercise_language_group_id = $1
  AND exercises.deleted_at IS NULL
  AND pages.deleted_at IS NULL
  AND groups.deleted_at IS NULL
  AND courses.deleted_at IS NULL
  AND organizations.deleted_at IS NULL
ORDER BY courses.created_at,
  courses.id,
  exercises.id
        "#,
        exercise_language_group_id
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

/// The language versions published to the platform, drafts left out, oldest first.
pub async fn get_published_course_versions(
    conn: &mut PgConnection,
    registration_id: Uuid,
) -> ModelResult<Vec<PublishedCourseVersion>> {
    let res = sqlx::query_as!(
        PublishedCourseVersion,
        r#"
SELECT courses.id AS course_id,
  courses.course_language_group_id,
  courses.organization_id,
  courses.name,
  courses.language_code
FROM lti_course_publications publications
  JOIN courses ON courses.course_language_group_id = publications.course_language_group_id
  JOIN organizations ON organizations.id = courses.organization_id
WHERE publications.lti_platform_registration_id = $1
  AND publications.deleted_at IS NULL
  AND courses.deleted_at IS NULL
  AND NOT courses.is_draft
  AND organizations.deleted_at IS NULL
ORDER BY courses.created_at,
  courses.id
        "#,
        registration_id
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

/// The course's chapters, in the order of the material.
pub async fn get_pickable_chapters(
    conn: &mut PgConnection,
    course_id: Uuid,
) -> ModelResult<Vec<PickableChapter>> {
    let res = sqlx::query_as!(
        PickableChapter,
        r#"
SELECT chapters.id,
  chapters.chapter_number,
  chapters.name,
  pages.id AS "front_page_id?"
FROM chapters
  LEFT JOIN pages ON pages.id = chapters.front_page_id
  AND pages.deleted_at IS NULL
  AND NOT pages.hidden
WHERE chapters.course_id = $1
  AND chapters.deleted_at IS NULL
ORDER BY chapters.chapter_number,
  chapters.id
        "#,
        course_id
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

/// The pages that learners can see, in the order of the material. Leaves out the front pages of
/// chapters, because the chapters open them.
pub async fn get_pickable_pages(
    conn: &mut PgConnection,
    course_id: Uuid,
) -> ModelResult<Vec<PickablePage>> {
    let res = sqlx::query_as!(
        PickablePage,
        r#"
SELECT pages.id,
  pages.chapter_id,
  pages.title
FROM pages
  LEFT JOIN chapters ON chapters.id = pages.chapter_id
WHERE pages.course_id = $1
  AND pages.deleted_at IS NULL
  AND NOT pages.hidden
  AND chapters.deleted_at IS NULL
  AND chapters.front_page_id IS DISTINCT FROM pages.id
ORDER BY chapters.chapter_number NULLS FIRST,
  pages.order_number,
  pages.id
        "#,
        course_id
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

/// The exercises that a launch opens on a page that learners can see, in the order of the material.
/// Each language group once.
pub async fn get_pickable_exercises(
    conn: &mut PgConnection,
    course_id: Uuid,
) -> ModelResult<Vec<PickableExercise>> {
    let res = sqlx::query_as!(
        PickableExercise,
        r#"
SELECT groups.id AS exercise_language_group_id,
  pages.id AS page_id,
  exercises.name
FROM exercises
  JOIN pages ON pages.id = exercises.page_id
  JOIN courses ON courses.id = exercises.course_id
  JOIN exercise_language_groups groups ON groups.id = exercises.exercise_language_group_id
  AND groups.course_language_group_id = courses.course_language_group_id
  LEFT JOIN chapters ON chapters.id = pages.chapter_id
WHERE exercises.course_id = $1
  AND exercises.deleted_at IS NULL
  AND courses.deleted_at IS NULL
  AND groups.deleted_at IS NULL
  AND pages.deleted_at IS NULL
  AND NOT pages.hidden
  AND chapters.deleted_at IS NULL
  -- Of several in one group, a launch opens the first of get_exercise_versions, hidden or not.
  AND NOT EXISTS (
    SELECT 1
    FROM exercises earlier
      JOIN pages earlier_page ON earlier_page.id = earlier.page_id
    WHERE earlier.exercise_language_group_id = exercises.exercise_language_group_id
      AND earlier.course_id = exercises.course_id
      AND earlier.id < exercises.id
      AND earlier.deleted_at IS NULL
      AND earlier_page.deleted_at IS NULL
  )
ORDER BY chapters.chapter_number NULLS FIRST,
  pages.order_number,
  exercises.order_number,
  exercises.id
        "#,
        course_id
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

/// Unpublishes the course. The platform's links and the scores it has stay.
pub async fn delete(conn: &mut PgConnection, id: Uuid) -> ModelResult<()> {
    sqlx::query!(
        r#"
UPDATE lti_course_publications
SET deleted_at = now()
WHERE id = $1
  AND deleted_at IS NULL
        "#,
        id
    )
    .execute(conn)
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::copying::copy_course;
    use crate::lti::{
        LtiRegistrationState, lti_platform_deployments, lti_platform_registrations,
        lti_platform_resource_links,
    };
    use crate::test_helper::*;

    async fn publish_new(conn: &mut PgConnection, course: Uuid) -> (Uuid, Uuid) {
        let registration = insert_lti_platform_registration(conn).await.id;
        let group = crate::courses::get_course_language_group_id(conn, course)
            .await
            .unwrap();
        publish(conn, group, registration, true).await.unwrap();
        (registration, group)
    }

    fn copy_of(org: Uuid, language_code: &str) -> crate::courses::NewCourse {
        crate::courses::NewCourse {
            name: "Copy".to_string(),
            slug: Uuid::new_v4().to_string(),
            organization_id: org,
            language_code: language_code.to_string(),
            teacher_in_charge_name: "Teacher".to_string(),
            teacher_in_charge_email: "teacher@example.com".to_string(),
            description: "Description".to_string(),
            is_draft: false,
            is_test_mode: false,
            is_unlisted: false,
            copy_user_permissions: false,
            is_joinable_by_code_only: false,
            join_code: None,
            ask_marketing_consent: false,
            flagged_answers_threshold: None,
            can_add_chatbot: false,
        }
    }

    async fn listed(conn: &mut PgConnection, registration: Uuid) -> Vec<Uuid> {
        let mut ids: Vec<_> = get_published_course_versions(conn, registration)
            .await
            .unwrap()
            .into_iter()
            .map(|version| version.course_id)
            .collect();
        ids.sort();
        ids
    }

    #[tokio::test]
    async fn only_published_versions_that_are_not_drafts_can_be_picked() {
        insert_data!(:tx, :user, :org, :course);
        let (registration, group) = publish_new(tx.as_mut(), course).await;
        let translation = copy_course(tx.as_mut(), course, &copy_of(org, "fi"), true, user)
            .await
            .unwrap()
            .id;
        let elsewhere = copy_course(tx.as_mut(), course, &copy_of(org, "sv"), false, user)
            .await
            .unwrap()
            .id;
        publish_new(tx.as_mut(), elsewhere).await;
        let mut both = vec![course, translation];
        both.sort();
        assert_eq!(listed(tx.as_mut(), registration).await, both);

        crate::courses::edit_for_testing(tx.as_mut(), translation, |it| it.is_draft = true)
            .await
            .unwrap();
        assert_eq!(listed(tx.as_mut(), registration).await, [course]);

        let publication =
            get_by_course_language_group_and_registration(tx.as_mut(), group, registration)
                .await
                .unwrap()
                .unwrap();
        delete(tx.as_mut(), publication.id).await.unwrap();
        assert!(listed(tx.as_mut(), registration).await.is_empty());
    }

    /// Adds a page that is not a front page, and an exercise on it, to the chapter.
    async fn insert_ordinary_page(
        conn: &mut PgConnection,
        author: Uuid,
        course: Uuid,
        chapter: Uuid,
    ) -> (Uuid, Uuid) {
        let new_page = crate::pages::NewPage {
            exercises: vec![],
            exercise_slides: vec![],
            exercise_tasks: vec![],
            content: vec![],
            url_path: "/chapter-1/ordinary".to_string(),
            title: "Ordinary page".to_string(),
            course_id: Some(course),
            exam_id: None,
            chapter_id: Some(chapter),
            front_page_of_chapter_id: None,
            content_search_language: None,
            hidden: false,
        };
        let page = crate::pages::insert_page(
            conn,
            new_page,
            author,
            |_, _, _, _| unimplemented!(),
            |_| unimplemented!(),
        )
        .await
        .unwrap()
        .id;
        let exercise = crate::exercises::insert(
            conn,
            PKeyPolicy::Generate,
            course,
            "Exercise",
            page,
            chapter,
            0,
        )
        .await
        .unwrap();
        (page, exercise)
    }

    #[tokio::test]
    async fn only_content_that_learners_can_see_can_be_picked() {
        insert_data!(:tx, :user, org: _org, :course, instance: _instance, :course_module, :chapter, page: front_page, exercise: front_exercise);
        let (page, exercise) = insert_ordinary_page(tx.as_mut(), user, course, chapter).await;
        let chapters = get_pickable_chapters(tx.as_mut(), course).await.unwrap();
        assert_eq!(chapters.len(), 1);
        assert_eq!(chapters[0].id, chapter);
        assert_eq!(chapters[0].front_page_id, Some(front_page));
        let pages = get_pickable_pages(tx.as_mut(), course).await.unwrap();
        assert!(pages.iter().all(|found| found.id != front_page));
        assert!(
            pages
                .iter()
                .any(|found| found.id == page && found.chapter_id == Some(chapter))
        );
        let mut expected = Vec::new();
        for (exercise, page) in [(front_exercise, front_page), (exercise, page)] {
            let exercise = crate::exercises::get_by_id(tx.as_mut(), exercise)
                .await
                .unwrap();
            expected.push((exercise.exercise_language_group_id.unwrap(), page));
        }
        let mut found: Vec<_> = get_pickable_exercises(tx.as_mut(), course)
            .await
            .unwrap()
            .into_iter()
            .map(|exercise| (exercise.exercise_language_group_id, exercise.page_id))
            .collect();
        found.sort();
        expected.sort();
        assert_eq!(found, expected);

        for page in [front_page, page] {
            crate::pages::edit_for_testing(tx.as_mut(), page, |it| it.hidden = true)
                .await
                .unwrap();
        }
        let chapters = get_pickable_chapters(tx.as_mut(), course).await.unwrap();
        assert_eq!(chapters[0].front_page_id, None);
        let pages = get_pickable_pages(tx.as_mut(), course).await.unwrap();
        assert!(pages.iter().all(|found| found.id != page));
        let exercises = get_pickable_exercises(tx.as_mut(), course).await.unwrap();
        assert!(exercises.is_empty());
    }

    #[tokio::test]
    async fn publishing_again_keeps_what_is_reported() {
        insert_data!(:tx, user: _user, org: _org, :course);
        let (registration, group) = publish_new(tx.as_mut(), course).await;
        let first = get_by_course_language_group_and_registration(tx.as_mut(), group, registration)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(first.report_mode, LtiReportMode::Points);

        upsert(tx.as_mut(), group, registration, true, LtiReportMode::Grade)
            .await
            .unwrap();
        let again = publish(tx.as_mut(), group, registration, false)
            .await
            .unwrap();
        assert_eq!(again.id, first.id);
        assert!(!again.grade_sync);
        assert_eq!(again.report_mode, LtiReportMode::Grade);
    }

    #[tokio::test]
    async fn a_course_lists_active_platforms_and_those_it_is_published_to() {
        insert_data!(:tx, :user, org: _org, :course);
        let active = insert_lti_platform_registration(tx.as_mut()).await.id;
        let deactivated = insert_lti_platform_registration(tx.as_mut()).await.id;
        let (published, group) = publish_new(tx.as_mut(), course).await;
        for registration in [deactivated, published] {
            lti_platform_registrations::set_state(
                tx.as_mut(),
                registration,
                LtiRegistrationState::Inactive,
            )
            .await
            .unwrap();
        }

        let platforms = get_platforms_for_course(tx.as_mut(), group).await.unwrap();
        // Other tests may have committed platforms of their own.
        for (registration, expected) in [
            (active, Some(None)),
            (deactivated, None),
            (published, Some(Some(true))),
        ] {
            let grade_sync = platforms
                .iter()
                .find(|platform| platform.registration_id == registration)
                .map(|platform| platform.grade_sync);
            assert_eq!(grade_sync, expected);
        }

        let target = CourseContent::Course {
            language_group: group,
        };
        let link =
            insert_opened_lti_platform_link(tx.as_mut(), active, target.into(), &[user]).await;
        let link = lti_platform_resource_links::get_by_id(tx.as_mut(), link)
            .await
            .unwrap();
        for expected in [1, 0] {
            let platforms = get_platforms_for_course(tx.as_mut(), group).await.unwrap();
            let learner_count = platforms
                .iter()
                .find(|platform| platform.registration_id == active)
                .map(|platform| platform.learner_count);
            assert_eq!(learner_count, Some(expected));
            lti_platform_deployments::delete(tx.as_mut(), link.lti_platform_deployment_id)
                .await
                .unwrap();
        }
    }

    #[tokio::test]
    async fn targets_are_found_in_every_language_version_but_not_in_other_courses() {
        insert_data!(:tx, :user, :org, :course, instance: _instance, :course_module, chapter: _chapter, :page, :exercise);
        let translation = copy_course(tx.as_mut(), course, &copy_of(org, "fi"), true, user)
            .await
            .unwrap();
        copy_course(tx.as_mut(), course, &copy_of(org, "sv"), false, user)
            .await
            .unwrap();
        let exercise_group = crate::exercises::get_by_id(tx.as_mut(), exercise)
            .await
            .unwrap()
            .exercise_language_group_id
            .unwrap();
        let translated_page = crate::pages::get_all_by_course_id_and_visibility(
            tx.as_mut(),
            translation.id,
            crate::pages::PageVisibility::Any,
        )
        .await
        .unwrap()
        .into_iter()
        .find(|copy| copy.copied_from == Some(page))
        .unwrap();

        let courses = |versions: Vec<CourseTargetVersion>| -> Vec<Uuid> {
            versions.iter().map(|version| version.course_id).collect()
        };
        let mut both = vec![course, translation.id];
        both.sort();
        for versions in [
            get_course_versions(tx.as_mut(), translation.course_language_group_id)
                .await
                .unwrap(),
            get_exercise_versions(tx.as_mut(), exercise_group)
                .await
                .unwrap(),
        ] {
            let mut found = courses(versions);
            found.sort();
            assert_eq!(found, both);
        }

        // The named page comes first, whichever version it is in.
        let of_original = get_page_versions(tx.as_mut(), page).await.unwrap();
        assert_eq!(of_original[0].page_path.as_deref(), Some("/page"));
        assert_eq!(courses(of_original), [course, translation.id]);
        let of_translation = get_page_versions(tx.as_mut(), translated_page.id)
            .await
            .unwrap();
        assert_eq!(courses(of_translation), [translation.id, course]);

        for expected in [1, 0] {
            let exercises = get_pickable_exercises(tx.as_mut(), course).await.unwrap();
            assert_eq!(exercises.len(), expected);
            crate::courses::edit_for_testing(tx.as_mut(), course, |it| {
                it.deleted_at = Some(Utc::now());
            })
            .await
            .unwrap();
        }
    }
}
