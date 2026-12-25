//! What the course, chapter, page and exercise targets share: whether a platform may open them, which
//! language version a learner gets, and enrolling the learner.

use headless_lms_models as models;
use headless_lms_models::course_instance_enrollments::NewCourseInstanceEnrollment;
use headless_lms_models::lti::lti_course_publications::{self, CourseTargetVersion};
use headless_lms_models::lti::lti_user_links::LtiUserLink;
use sqlx::{Connection, PgConnection};
use uuid::Uuid;

use super::{Opened, chapter, page};
use crate::{CourseContent, LtiErrorCode, LtiResult};

/// See [`super::check`].
pub(super) async fn check(
    conn: &mut PgConnection,
    content: CourseContent,
    registration_id: Uuid,
) -> LtiResult<()> {
    let versions = versions_of(conn, content).await?;
    openable(conn, versions, registration_id).await?;
    Ok(())
}

/// See [`super::resolve`].
pub(super) async fn resolve(
    conn: &mut PgConnection,
    content: CourseContent,
    registration_id: Uuid,
    user_id: Option<Uuid>,
    locale: Option<&str>,
) -> LtiResult<Opened> {
    let versions = versions_of(conn, content).await?;
    let versions = openable(conn, versions, registration_id).await?;
    // A chapter or a page names one version, so only a learner already in another one leaves it.
    let locale =
        locale.filter(|_| !matches!(content, CourseContent::Chapter(_) | CourseContent::Page(_)));
    let version = version_for_learner(conn, &versions, user_id, locale).await?;
    Ok(Opened {
        path: path_of(version),
        course_to_enroll: Some(version.course_id),
    })
}

/// Lets the linked learner view every current language version of the course for good, without a join
/// code. Stored per course, so that joining or splitting language versions later does not change it.
pub(crate) async fn grant_access(
    conn: &mut PgConnection,
    link: &LtiUserLink,
    course_id: Uuid,
) -> LtiResult<()> {
    models::join_code_uses::insert_for_language_versions(conn, link.user_id, course_id).await?;
    Ok(())
}

/// Enrolls the linked learner, unless they already are or the course settings dialog has to ask something.
/// Runs in a savepoint, so the caller's transaction stays usable after an error.
pub(crate) async fn enroll(
    conn: &mut PgConnection,
    link: &LtiUserLink,
    course_id: Uuid,
) -> LtiResult<()> {
    let mut tx = conn.begin().await?;
    if let Some(course_instance_id) = instance_without_questions(&mut tx, course_id).await? {
        models::course_instance_enrollments::insert_enrollment_if_no_course_settings(
            &mut tx,
            NewCourseInstanceEnrollment {
                user_id: link.user_id,
                course_id,
                course_instance_id,
            },
        )
        .await?;
    }
    tx.commit().await?;
    Ok(())
}

/// The course's only instance, if enrolling in it asks nothing.
async fn instance_without_questions(
    conn: &mut PgConnection,
    course_id: Uuid,
) -> LtiResult<Option<Uuid>> {
    if models::courses::get_course(conn, course_id)
        .await?
        .ask_marketing_consent
    {
        return Ok(None);
    }
    let instances =
        models::course_instances::get_course_instances_for_course(conn, course_id).await?;
    let [instance] = instances.as_slice() else {
        return Ok(None);
    };
    let questions =
        models::course_background_questions::get_background_questions_for_course_instance(
            conn, instance,
        )
        .await?;
    Ok(questions.is_empty().then_some(instance.id))
}

/// The content's language versions, drafts included.
async fn versions_of(
    conn: &mut PgConnection,
    content: CourseContent,
) -> LtiResult<Vec<CourseTargetVersion>> {
    match content {
        CourseContent::Course { language_group } => {
            Ok(lti_course_publications::get_course_versions(conn, language_group).await?)
        }
        CourseContent::Exercise {
            exercise_language_group,
        } => Ok(
            lti_course_publications::get_exercise_versions(conn, exercise_language_group).await?,
        ),
        CourseContent::Chapter(chapter_id) => chapter::versions(conn, chapter_id).await,
        CourseContent::Page(page_id) => page::versions(conn, page_id).await,
    }
}

/// The versions that are not drafts, if the course is published to the platform.
async fn openable(
    conn: &mut PgConnection,
    mut versions: Vec<CourseTargetVersion>,
    registration_id: Uuid,
) -> LtiResult<Vec<CourseTargetVersion>> {
    let course_language_group_id = versions
        .first()
        .ok_or(LtiErrorCode::TargetNotFound)?
        .course_language_group_id;
    lti_course_publications::get_by_course_language_group_and_registration(
        conn,
        course_language_group_id,
        registration_id,
    )
    .await?
    .ok_or(LtiErrorCode::TargetNotPublished)?;
    versions.retain(|version| !version.is_draft);
    if versions.is_empty() {
        return Err(LtiErrorCode::TargetNotPublished.into());
    }
    Ok(versions)
}

/// Our Norwegian courses use `no`, but platforms send `nb` or `nn` as well. Readers of one can read all.
const NORWEGIAN: [&str; 3] = ["no", "nb", "nn"];

/// The version the learner studies in, else the one in `locale`, else the first.
/// `locale` is unchecked text, so it is only compared with the languages of `versions`.
async fn version_for_learner<'a>(
    conn: &mut PgConnection,
    versions: &'a [CourseTargetVersion],
    user_id: Option<Uuid>,
    locale: Option<&str>,
) -> LtiResult<&'a CourseTargetVersion> {
    let first = versions.first().ok_or(LtiErrorCode::TargetNotFound)?;
    let settings = match user_id {
        Some(user_id) => {
            models::user_course_settings::get_user_course_settings_by_course_id(
                conn,
                user_id,
                first.course_id,
            )
            .await?
        }
        None => None,
    };
    let current = settings.and_then(|settings| {
        versions
            .iter()
            .find(|version| version.course_id == settings.current_course_id)
    });
    let in_locale = || {
        let language = primary_language(locale?);
        let in_language = |is_wanted: &dyn Fn(&str) -> bool| {
            versions
                .iter()
                .find(|version| is_wanted(&primary_language(&version.language_code)))
        };
        in_language(&|code| code == language).or_else(|| {
            in_language(&|code| NORWEGIAN.contains(&code) && NORWEGIAN.contains(&language.as_str()))
        })
    };
    Ok(current.or_else(in_locale).unwrap_or(first))
}

/// `en` of `en-US` and of `en_us`, which some platforms send.
pub(crate) fn primary_language(tag: &str) -> String {
    tag.split(['-', '_'])
        .next()
        .unwrap_or_default()
        .to_lowercase()
}

/// Must match `coursePageRoute` and `coursePageSectionRoute` of the frontend.
fn path_of(version: &CourseTargetVersion) -> String {
    let CourseTargetVersion {
        organization_slug,
        course_slug,
        page_path,
        exercise_id,
        ..
    } = version;
    // The course front page has the path "/".
    let page_path = page_path
        .as_deref()
        .unwrap_or_default()
        .trim_end_matches('/');
    let anchor = exercise_id.map(|id| format!("#{id}")).unwrap_or_default();
    format!("/org/{organization_slug}/courses/{course_slug}{page_path}{anchor}")
}

#[cfg(test)]
#[path = "in_course_tests.rs"]
mod tests;
