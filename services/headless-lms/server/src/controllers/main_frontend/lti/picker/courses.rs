//! Courses in the picker, and the chapters, pages and exercises in them. Only courses that are already
//! published to the platform: the picker never publishes one. The right to edit is checked on one
//! language version, not on all of them as publishing does.

use std::collections::HashMap;
use std::collections::hash_map::Entry;

use headless_lms_lti::score_sources::completion::reported_maximum;
use headless_lms_lti::score_sources::maximum;
use headless_lms_lti::tool::deep_linking::PickedItem;
use headless_lms_lti::tool::targets;
use headless_lms_lti::{CourseContent, LtiErrorCode};
use models::lti::lti_course_publications::{self, PickableExercise, PublishedCourseVersion};

use super::{
    PickerChapter, PickerContext, PickerCourse, PickerCourseContent, PickerCourseVersion,
    PickerExercise, PickerPage,
};
use crate::domain::authorization::is_permitted_on_course;
use crate::prelude::*;

/// By course id, the title of each target that can be picked there. For one submit, so that each version
/// is loaded once. Says nothing about what the account may pick.
pub type TitlesByVersion = HashMap<Uuid, HashMap<String, String>>;

/// The courses published to the platform, each once, with the versions that the account may edit and a
/// launch can open. Leaves out a course without such a version.
pub async fn list(
    conn: &mut PgConnection,
    context: &PickerContext,
) -> Result<Vec<PickerCourse>, ControllerError> {
    let mut courses: Vec<PickerCourse> = Vec::new();
    for version in offered_versions(conn, context).await? {
        let target = CourseContent::Course {
            language_group: version.course_language_group_id,
        }
        .to_string();
        let offered = PickerCourseVersion {
            course_id: version.course_id,
            title: version.name.clone(),
            language_code: version.language_code,
        };
        match courses.iter_mut().find(|course| course.target == target) {
            Some(course) => course.versions.push(offered),
            None => courses.push(PickerCourse {
                target,
                title: version.name,
                versions: vec![offered],
            }),
        }
    }
    courses.sort_by_cached_key(|course| (course.title.to_lowercase(), course.target.clone()));
    Ok(courses)
}

/// What can be picked in one version, in course order. 403 for a version that [`list`] leaves out.
///
/// Leaves out hidden pages, and exercises without a language group.
pub async fn content(
    conn: &mut PgConnection,
    context: &PickerContext,
    course_id: Uuid,
) -> Result<PickerCourseContent, ControllerError> {
    let is_offered = offered_versions(conn, context)
        .await?
        .iter()
        .any(|version| version.course_id == course_id);
    if !is_offered {
        return Err(not_available());
    }
    content_of(conn, course_id).await
}

/// A course, chapter, page or exercise. 404 if it does not exist or learners cannot see it, 403 without
/// the right to edit a version it is in, 409 if the course is not published to the platform. Picks
/// nothing that `targets::check` would refuse.
///
/// The title and the maximum come from the version `course_id` if the target can be picked in it, else
/// both from the first version where it can.
pub async fn pick(
    conn: &mut PgConnection,
    context: &PickerContext,
    titles: &mut TitlesByVersion,
    content: CourseContent,
    course_id: Option<Uuid>,
) -> Result<PickedItem, ControllerError> {
    let course_ids = courses_with(conn, content).await?;
    let mut may_edit = false;
    for course_id in &course_ids {
        let course = models::courses::get_course(conn, *course_id).await?;
        may_edit |=
            is_permitted_on_course(&context.roles, Act::Edit, course.id, course.organization_id);
    }
    if !may_edit {
        return Err(not_available());
    }
    if let Err(error) = targets::check(conn, content.into(), context.registration.id).await {
        return Err(match error.rejection() {
            Some(LtiErrorCode::TargetNotFound) => not_found(),
            Some(LtiErrorCode::TargetNotPublished) => controller_err!(
                Conflict,
                "The course is not published to the platform".to_string()
            ),
            _ => error.into(),
        });
    }
    let mut versions: Vec<_> = offered_versions(conn, context)
        .await?
        .into_iter()
        .filter(|version| course_ids.contains(&version.course_id))
        .collect();
    if versions.is_empty() {
        return Err(not_available());
    }
    versions.sort_by_key(|version| Some(version.course_id) != course_id);
    for version in versions {
        if let Some(title) = title_in(conn, titles, &version, content).await? {
            return Ok(PickedItem {
                target: content.into(),
                title,
                score_maximum: line_item_maximum(conn, context, &version, content).await?,
            });
        }
    }
    Err(not_found())
}

/// The versions published to the platform that the account may edit, drafts left out, oldest first.
async fn offered_versions(
    conn: &mut PgConnection,
    context: &PickerContext,
) -> Result<Vec<PublishedCourseVersion>, ControllerError> {
    let mut versions =
        lti_course_publications::get_published_course_versions(conn, context.registration.id)
            .await?;
    versions.retain(|version| {
        is_permitted_on_course(
            &context.roles,
            Act::Edit,
            version.course_id,
            version.organization_id,
        )
    });
    Ok(versions)
}

/// The versions that have the content. A chapter or a page is in one only.
async fn courses_with(
    conn: &mut PgConnection,
    content: CourseContent,
) -> Result<Vec<Uuid>, ControllerError> {
    let versions = match content {
        CourseContent::Course { language_group } => {
            lti_course_publications::get_course_versions(conn, language_group).await?
        }
        CourseContent::Exercise {
            exercise_language_group,
        } => lti_course_publications::get_exercise_versions(conn, exercise_language_group).await?,
        CourseContent::Page(page_id) => {
            let mut versions = lti_course_publications::get_page_versions(conn, page_id).await?;
            // The page itself is first, its translations follow.
            versions.truncate(1);
            versions
        }
        CourseContent::Chapter(chapter_id) => {
            let chapter = models::chapters::get_chapter(conn, chapter_id).await?;
            return Ok(vec![chapter.course_id]);
        }
    };
    if versions.is_empty() {
        return Err(not_found());
    }
    Ok(versions.iter().map(|version| version.course_id).collect())
}

/// The maximum of the gradebook column to ask for. `None` asks for no column.
async fn line_item_maximum(
    conn: &mut PgConnection,
    context: &PickerContext,
    version: &PublishedCourseVersion,
    content: CourseContent,
) -> Result<Option<f64>, ControllerError> {
    let publication = lti_course_publications::get_by_course_language_group_and_registration(
        conn,
        version.course_language_group_id,
        context.registration.id,
    )
    .await?;
    let Some(publication) = publication.filter(|publication| publication.grade_sync) else {
        return Ok(None);
    };
    if let CourseContent::Course { .. } = content
        && let Some(maximum) = reported_maximum(publication.report_mode)
    {
        return Ok(Some(maximum));
    }
    Ok(maximum::score_maximum(conn, content, version.course_id).await?)
}

/// What the content is called in the version. `None` if [`content()`] does not offer it there.
async fn title_in(
    conn: &mut PgConnection,
    titles: &mut TitlesByVersion,
    version: &PublishedCourseVersion,
    content: CourseContent,
) -> Result<Option<String>, ControllerError> {
    if let CourseContent::Course { .. } = content {
        return Ok(Some(version.name.clone()));
    }
    let titles = match titles.entry(version.course_id) {
        Entry::Occupied(loaded) => loaded.into_mut(),
        Entry::Vacant(missing) => {
            missing.insert(titles_of(content_of(conn, version.course_id).await?))
        }
    };
    Ok(titles.get(&content.to_string()).cloned())
}

/// The title of each target. The first one wins.
fn titles_of(content: PickerCourseContent) -> HashMap<String, String> {
    let mut offered = Vec::new();
    for chapter in content.chapters {
        offered.extend(chapter.target.map(|target| (target, chapter.title)));
        offered.extend(titles_of_exercises(chapter.exercises));
        offered.extend(titles_of_pages(chapter.pages));
    }
    offered.extend(titles_of_pages(content.pages));
    // Of equal keys, the map keeps the last.
    offered.into_iter().rev().collect()
}

fn titles_of_pages(pages: Vec<PickerPage>) -> impl Iterator<Item = (String, String)> {
    pages.into_iter().flat_map(|page| {
        std::iter::once((page.target, page.title)).chain(titles_of_exercises(page.exercises))
    })
}

fn titles_of_exercises(exercises: Vec<PickerExercise>) -> impl Iterator<Item = (String, String)> {
    exercises
        .into_iter()
        .map(|exercise| (exercise.target, exercise.title))
}

async fn content_of(
    conn: &mut PgConnection,
    course_id: Uuid,
) -> Result<PickerCourseContent, ControllerError> {
    let exercises = lti_course_publications::get_pickable_exercises(conn, course_id).await?;
    let mut chapters: Vec<_> = lti_course_publications::get_pickable_chapters(conn, course_id)
        .await?
        .into_iter()
        .map(|chapter| {
            let picker_chapter = PickerChapter {
                target: chapter
                    .front_page_id
                    .map(|_| CourseContent::Chapter(chapter.id).to_string()),
                chapter_number: chapter.chapter_number,
                exercises: chapter
                    .front_page_id
                    .map(|page_id| exercises_on(&exercises, page_id, &chapter.name))
                    .unwrap_or_default(),
                title: chapter.name,
                pages: vec![],
            };
            (chapter.id, picker_chapter)
        })
        .collect();
    let mut outside_chapters = Vec::new();
    for page in lti_course_publications::get_pickable_pages(conn, course_id).await? {
        let picker_page = PickerPage {
            target: CourseContent::Page(page.id).to_string(),
            exercises: exercises_on(&exercises, page.id, &page.title),
            title: page.title,
        };
        match chapters
            .iter_mut()
            .find(|(chapter_id, _)| page.chapter_id == Some(*chapter_id))
        {
            Some((_, chapter)) => chapter.pages.push(picker_page),
            None => outside_chapters.push(picker_page),
        }
    }
    Ok(PickerCourseContent {
        chapters: chapters.into_iter().map(|(_, chapter)| chapter).collect(),
        pages: outside_chapters,
    })
}

/// An exercise without a name gets the title of the place it is in, because a platform needs a title.
fn exercises_on(
    exercises: &[PickableExercise],
    page_id: Uuid,
    place_title: &str,
) -> Vec<PickerExercise> {
    exercises
        .iter()
        .filter(|exercise| exercise.page_id == page_id)
        .map(|exercise| PickerExercise {
            target: CourseContent::Exercise {
                exercise_language_group: exercise.exercise_language_group_id,
            }
            .to_string(),
            title: if exercise.name.trim().is_empty() {
                place_title.to_string()
            } else {
                exercise.name.clone()
            },
        })
        .collect()
}

fn not_available() -> ControllerError {
    controller_err!(
        Forbidden,
        "You may not edit this course, or it is not published to the platform".to_string()
    )
}

fn not_found() -> ControllerError {
    controller_err!(NotFound, "There is nothing to open".to_string())
}

#[cfg(test)]
#[path = "courses_tests.rs"]
pub(super) mod tests;
