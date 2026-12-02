use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
};

use crate::CourseOrExamId;
use crate::entity_history::{self, HistoryAuthor};
use crate::exercise_slide_submissions;
use crate::exercises;
use crate::exercises::GradingProgress;
use crate::library::chapter_unlocking::ChapterUnlockSettings;
use crate::library::entity_snapshots::{ChapterSnapshot, ContentEntityType};
use crate::library::user_exercise_state_updater;
use crate::user_exercise_states::{self, ReviewingStage};
use crate::{
    course_modules,
    courses::{self, ChapterUnlockRule},
    pages::{PageMetadata, PageWithExercises},
    prelude::*,
};
use headless_lms_base::config::ApplicationConfiguration;
use headless_lms_utils::{
    file_store::FileStore, numbers::option_f32_to_f32_two_decimals_with_none_as_zero,
};
use utoipa::ToSchema;

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]

pub struct DatabaseChapter {
    pub id: Uuid,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub name: String,
    pub color: Option<String>,
    pub course_id: Uuid,
    pub deleted_at: Option<DateTime<Utc>>,
    pub chapter_image_path: Option<String>,
    pub chapter_number: i32,
    pub front_page_id: Option<Uuid>,
    pub opens_at: Option<DateTime<Utc>>,
    pub deadline: Option<DateTime<Utc>>,
    pub copied_from: Option<Uuid>,
    pub course_module_id: Uuid,
    /// Percentage of this chapter's points needed to open the chapters after it (or to lock it),
    /// in place of the module's `chapter_unlock_points_percentage`; 0 lifts the requirement.
    pub unlock_points_percentage_override: Option<i32>,
    /// Percentage of this chapter's points needed for a per-chapter module's completion, in place
    /// of the module's; 0 exempts the chapter from both per-chapter requirements.
    pub completion_points_percentage_override: Option<i32>,
}

impl DatabaseChapter {
    /// True if the chapter is currently open or was open and is now closed.
    pub fn has_opened(&self) -> bool {
        is_open_at(self.opens_at, Utc::now())
    }
}

/// Whether a chapter that opens at `opens_at` is open at `time`; one with no opening time always
/// is.
pub fn is_open_at(opens_at: Option<DateTime<Utc>>, time: DateTime<Utc>) -> bool {
    opens_at.is_none_or(|opens_at| opens_at <= time)
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]

pub struct Chapter {
    pub id: Uuid,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub name: String,
    pub color: Option<String>,
    pub course_id: Uuid,
    pub deleted_at: Option<DateTime<Utc>>,
    pub chapter_image_url: Option<String>,
    pub chapter_number: i32,
    pub front_page_id: Option<Uuid>,
    pub opens_at: Option<DateTime<Utc>>,
    pub deadline: Option<DateTime<Utc>>,
    pub copied_from: Option<Uuid>,
    pub course_module_id: Uuid,
    /// Percentage of this chapter's points needed to open the chapters after it (or to lock it),
    /// in place of the module's `chapter_unlock_points_percentage`; 0 lifts the requirement.
    pub unlock_points_percentage_override: Option<i32>,
    /// Percentage of this chapter's points needed for a per-chapter module's completion, in place
    /// of the module's; 0 exempts the chapter from both per-chapter requirements.
    pub completion_points_percentage_override: Option<i32>,
}

impl Chapter {
    pub fn from_database_chapter(
        chapter: &DatabaseChapter,
        file_store: &dyn FileStore,
        app_conf: &ApplicationConfiguration,
    ) -> Self {
        let chapter_image_url = chapter.chapter_image_path.as_ref().map(|image| {
            let path = PathBuf::from(image);
            file_store.get_download_url(path.as_path(), app_conf)
        });
        Self {
            id: chapter.id,
            created_at: chapter.created_at,
            updated_at: chapter.updated_at,
            name: chapter.name.clone(),
            color: chapter.color.clone(),
            course_id: chapter.course_id,
            deleted_at: chapter.deleted_at,
            chapter_image_url,
            chapter_number: chapter.chapter_number,
            front_page_id: chapter.front_page_id,
            opens_at: chapter.opens_at,
            copied_from: chapter.copied_from,
            deadline: chapter.deadline,
            course_module_id: chapter.course_module_id,
            unlock_points_percentage_override: chapter.unlock_points_percentage_override,
            completion_points_percentage_override: chapter.completion_points_percentage_override,
        }
    }
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone, Copy, ToSchema)]
#[serde(rename_all = "snake_case")]
#[derive(Default)]
pub enum ChapterStatus {
    Open,
    #[default]
    Closed,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone)]
pub struct ChapterPagesWithExercises {
    pub id: Uuid,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub name: String,
    pub course_id: Uuid,
    pub deleted_at: Option<DateTime<Utc>>,
    pub chapter_number: i32,
    pub pages: Vec<PageWithExercises>,
}

// Represents the subset of page fields that are required to create a new course.
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]

pub struct NewChapter {
    pub name: String,
    pub color: Option<String>,
    pub course_id: Uuid,
    pub chapter_number: i32,
    pub front_page_id: Option<Uuid>,
    pub opens_at: Option<DateTime<Utc>>,
    pub deadline: Option<DateTime<Utc>>,
    /// If undefined when creating a chapter, will use the course default one.
    /// CHANGE TO NON NULL WHEN FRONTEND MODULE EDITING IMPLEMENTED
    pub course_module_id: Option<Uuid>,
    pub unlock_points_percentage_override: Option<i32>,
    pub completion_points_percentage_override: Option<i32>,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]

pub struct ChapterUpdate {
    pub name: String,
    pub color: Option<String>,
    pub front_page_id: Option<Uuid>,
    pub deadline: Option<DateTime<Utc>>,
    pub opens_at: Option<DateTime<Utc>>,
    /// CHANGE TO NON NULL WHEN FRONTEND MODULE EDITING IMPLEMENTED
    pub course_module_id: Option<Uuid>,
    pub unlock_points_percentage_override: Option<i32>,
    pub completion_points_percentage_override: Option<i32>,
}

pub struct ChapterInfo {
    pub chapter_id: Uuid,
    pub chapter_name: String,
    pub chapter_front_page_id: Option<Uuid>,
}

pub async fn insert(
    conn: &mut PgConnection,
    pkey_policy: PKeyPolicy<Uuid>,
    new_chapter: &NewChapter,
) -> ModelResult<Uuid> {
    // Refactor notice: At the moment frontend can optionally decide which module the new chapter
    // belongs to. However, chapters should be grouped in a way that all chapters in the same
    // module have consecutive order numbers. Hence this issue should be resolved first. Ideally
    // this bit was not needed at all.
    // ---------- ----------
    let course_module_id = if let Some(course_module_id) = new_chapter.course_module_id {
        course_module_id
    } else {
        let module = course_modules::get_default_by_course_id(conn, new_chapter.course_id).await?;
        module.id
    };
    // ---------- ----------
    let res = sqlx::query!(
        r"
INSERT INTO chapters(
    id,
    name,
    color,
    course_id,
    chapter_number,
    deadline,
    opens_at,
    course_module_id,
    unlock_points_percentage_override,
    completion_points_percentage_override
  )
VALUES($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
RETURNING id
        ",
        pkey_policy.into_uuid(),
        new_chapter.name,
        new_chapter.color,
        new_chapter.course_id,
        new_chapter.chapter_number,
        new_chapter.deadline,
        new_chapter.opens_at,
        course_module_id,
        new_chapter.unlock_points_percentage_override,
        new_chapter.completion_points_percentage_override,
    )
    .fetch_one(conn)
    .await?;
    Ok(res.id)
}

pub async fn set_front_page(
    conn: &mut PgConnection,
    chapter_id: Uuid,
    front_page_id: Uuid,
) -> ModelResult<()> {
    sqlx::query!(
        "UPDATE chapters SET front_page_id = $1 WHERE id = $2",
        front_page_id,
        chapter_id
    )
    .execute(conn)
    .await?;
    Ok(())
}

pub async fn set_opens_at(
    conn: &mut PgConnection,
    chapter_id: Uuid,
    opens_at: DateTime<Utc>,
) -> ModelResult<()> {
    sqlx::query!(
        "UPDATE chapters SET opens_at = $1 WHERE id = $2",
        opens_at,
        chapter_id,
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// Checks the opens_at field for the chapter and compares it to the current time. If null, the chapter is always open.
pub async fn is_open(conn: &mut PgConnection, chapter_id: Uuid) -> ModelResult<bool> {
    let res = sqlx::query!(
        r#"
SELECT opens_at
FROM chapters
WHERE id = $1
"#,
        chapter_id
    )
    .fetch_one(conn)
    .await?;
    Ok(is_open_at(res.opens_at, Utc::now()))
}

pub async fn get_chapter(
    conn: &mut PgConnection,
    chapter_id: Uuid,
) -> ModelResult<DatabaseChapter> {
    let chapter = sqlx::query_as!(
        DatabaseChapter,
        "
SELECT *
from chapters
where id = $1 AND deleted_at IS NULL;",
        chapter_id,
    )
    .fetch_optional(conn)
    .await?;
    chapter.ok_or_else(|| {
        ModelError::new(
            ModelErrorType::NotFound,
            format!(
                "Chapter with id {} not found or has been deleted",
                chapter_id
            ),
            None,
        )
    })
}

pub async fn get_course_id(conn: &mut PgConnection, chapter_id: Uuid) -> ModelResult<Uuid> {
    let course_id = sqlx::query!("SELECT course_id from chapters where id = $1", chapter_id)
        .fetch_one(conn)
        .await?
        .course_id;
    Ok(course_id)
}

/// The course of each of the chapters, by chapter id; deleted chapters included.
pub async fn get_course_ids(
    conn: &mut PgConnection,
    chapter_ids: &[Uuid],
) -> ModelResult<HashMap<Uuid, Uuid>> {
    let rows = sqlx::query!(
        "SELECT id, course_id FROM chapters WHERE id = ANY($1)",
        chapter_ids
    )
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| (row.id, row.course_id))
        .collect())
}

/// The path of the front page of the chapter with the number.
pub fn front_page_path(chapter_number: i32) -> String {
    format!("/chapter-{chapter_number}")
}

/// The path of a page of the chapter with the number: the [`front_page_path`] for an empty
/// `segment`, `<front page path>/<segment>` otherwise.
pub fn page_path(chapter_number: i32, segment: &str) -> String {
    let front_page_path = front_page_path(chapter_number);
    if segment.is_empty() {
        front_page_path
    } else {
        format!("{front_page_path}/{segment}")
    }
}

/// The segment [`page_path`] would build `url_path` from for the chapter with the number; `None`
/// when the path is not under that chapter's front page path.
pub fn page_path_segment(url_path: &str, chapter_number: i32) -> Option<&str> {
    let rest = url_path.strip_prefix(&front_page_path(chapter_number))?;
    if rest.is_empty() {
        Some(rest)
    } else {
        rest.strip_prefix('/')
    }
}

/// Saves the chapter's editable fields and records the result in its history. A missing
/// `course_module_id` keeps the chapter's module. Errors with `InvalidRequest` if the change
/// leaves the course with points requirements students could not meet; see
/// [`crate::library::chapter_unlocking::apply_unlock_settings_change`].
pub async fn update_chapter(
    conn: &mut PgConnection,
    chapter_id: Uuid,
    chapter_update: ChapterUpdate,
    author_user_id: Uuid,
) -> ModelResult<DatabaseChapter> {
    let ChapterUpdate {
        name,
        color,
        front_page_id: _,
        deadline,
        opens_at,
        course_module_id,
        unlock_points_percentage_override,
        completion_points_percentage_override,
    } = chapter_update;
    let mut tx = conn.begin().await?;
    let course_id = get_course_id(&mut tx, chapter_id).await?;
    let unlock_settings_before = ChapterUnlockSettings::load(&mut tx, course_id).await?;
    let chapter = save_edit(&mut tx, chapter_id, author_user_id, |current| {
        ChapterSnapshot {
            name,
            color,
            deadline,
            opens_at,
            course_module_id: course_module_id.unwrap_or(current.course_module_id),
            unlock_points_percentage_override,
            completion_points_percentage_override,
            ..current
        }
    })
    .await?;
    crate::library::chapter_unlocking::apply_unlock_settings_change(
        &mut tx,
        course_id,
        &unlock_settings_before,
    )
    .await?;
    tx.commit().await?;
    Ok(chapter)
}

/// Sets the chapter's image and records the result in its history.
pub async fn update_chapter_image_path(
    conn: &mut PgConnection,
    chapter_id: Uuid,
    chapter_image_path: Option<String>,
    author_user_id: Uuid,
) -> ModelResult<DatabaseChapter> {
    save_edit(conn, chapter_id, author_user_id, |current| {
        ChapterSnapshot {
            chapter_image_path,
            ..current
        }
    })
    .await
}

/// Writes the change `edit` makes to the chapter's snapshot and records the result in its history.
async fn save_edit(
    conn: &mut PgConnection,
    chapter_id: Uuid,
    author_user_id: Uuid,
    edit: impl FnOnce(ChapterSnapshot) -> ChapterSnapshot,
) -> ModelResult<DatabaseChapter> {
    entity_history::save_recording(
        conn,
        ContentEntityType::Chapter,
        chapter_id,
        HistoryAuthor::user(author_user_id),
        async move |tx| {
            let current = ChapterSnapshot::from(get_chapter(&mut *tx, chapter_id).await?);
            upsert_from_snapshot(&mut *tx, &edit(current)).await?;
            get_chapter(tx, chapter_id).await
        },
    )
    .await
}

/// Whether a live chapter still uses this image path.
///
/// Course copies share images with their source, so check this before deleting the blob.
pub async fn chapter_image_path_is_referenced(
    conn: &mut PgConnection,
    chapter_image_path: &str,
) -> ModelResult<bool> {
    let referenced = sqlx::query_scalar!(
        r#"
SELECT EXISTS(
  SELECT 1 FROM chapters WHERE chapter_image_path = $1 AND deleted_at IS NULL
) AS "exists!"
        "#,
        chapter_image_path
    )
    .fetch_one(conn)
    .await?;
    Ok(referenced)
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]

pub struct ChapterWithStatus {
    pub id: Uuid,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub name: String,
    pub color: Option<String>,
    pub course_id: Uuid,
    pub deleted_at: Option<DateTime<Utc>>,
    pub chapter_number: i32,
    pub front_page_id: Option<Uuid>,
    pub opens_at: Option<DateTime<Utc>>,
    pub deadline: Option<DateTime<Utc>>,
    pub status: ChapterStatus,
    pub chapter_image_url: Option<String>,
    pub course_module_id: Uuid,
    pub exercise_deadline_override_count: i64,
    pub exercise_deadline_override_distinct_count: i64,
    pub earliest_exercise_deadline_override: Option<DateTime<Utc>>,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, Copy, Default)]

pub struct ChapterExerciseDeadlineOverrideSummary {
    pub earliest_exercise_deadline_override: Option<DateTime<Utc>>,
    pub exercise_deadline_override_count: i64,
    pub exercise_deadline_override_distinct_count: i64,
}

impl ChapterWithStatus {
    pub fn from_database_chapter_timestamp_and_image_url(
        database_chapter: DatabaseChapter,
        timestamp: DateTime<Utc>,
        chapter_image_url: Option<String>,
        exercise_deadline_overrides: Option<ChapterExerciseDeadlineOverrideSummary>,
    ) -> Self {
        let status = if is_open_at(database_chapter.opens_at, timestamp) {
            ChapterStatus::Open
        } else {
            ChapterStatus::Closed
        };
        let exercise_deadline_overrides = exercise_deadline_overrides.unwrap_or_default();
        ChapterWithStatus {
            id: database_chapter.id,
            created_at: database_chapter.created_at,
            updated_at: database_chapter.updated_at,
            name: database_chapter.name,
            color: database_chapter.color,
            course_id: database_chapter.course_id,
            deleted_at: database_chapter.deleted_at,
            chapter_number: database_chapter.chapter_number,
            front_page_id: database_chapter.front_page_id,
            opens_at: database_chapter.opens_at,
            deadline: database_chapter.deadline,
            status,
            chapter_image_url,
            course_module_id: database_chapter.course_module_id,
            exercise_deadline_override_count: exercise_deadline_overrides
                .exercise_deadline_override_count,
            exercise_deadline_override_distinct_count: exercise_deadline_overrides
                .exercise_deadline_override_distinct_count,
            earliest_exercise_deadline_override: exercise_deadline_overrides
                .earliest_exercise_deadline_override,
        }
    }
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, Copy, ToSchema)]

pub struct UserCourseInstanceChapterProgress {
    pub score_given: f32,
    pub score_maximum: i32,
    pub total_exercises: Option<u32>,
    pub attempted_exercises: Option<u32>,
}

pub async fn get_course_chapters(
    conn: &mut PgConnection,
    course_id: Uuid,
) -> ModelResult<Vec<DatabaseChapter>> {
    let chapters = sqlx::query_as!(
        DatabaseChapter,
        r#"
SELECT *
FROM chapters
WHERE course_id = $1
  AND deleted_at IS NULL;
"#,
        course_id
    )
    .fetch_all(conn)
    .await?;
    Ok(chapters)
}

/// The chapters with the ids that aren't deleted, in no particular order.
pub async fn get_by_ids(
    conn: &mut PgConnection,
    ids: &[Uuid],
) -> ModelResult<Vec<DatabaseChapter>> {
    let chapters = sqlx::query_as!(
        DatabaseChapter,
        r#"
SELECT *
FROM chapters
WHERE id = ANY($1)
  AND deleted_at IS NULL
"#,
        ids
    )
    .fetch_all(conn)
    .await?;
    Ok(chapters)
}

pub async fn exercise_deadline_overrides_by_chapter_for_course(
    conn: &mut PgConnection,
    course_id: Uuid,
) -> ModelResult<HashMap<Uuid, ChapterExerciseDeadlineOverrideSummary>> {
    let rows = sqlx::query!(
        r#"
SELECT
  e.chapter_id,
  MIN(COALESCE(e.deadline, c.deadline)) FILTER (
    WHERE COALESCE(e.deadline, c.deadline) IS NOT NULL
  ) AS earliest_exercise_deadline_override,
  COUNT(*) FILTER (
    WHERE e.deadline IS NOT NULL
      AND (c.deadline IS NULL OR e.deadline <> c.deadline)
  ) AS exercise_deadline_override_count,
  COUNT(DISTINCT COALESCE(e.deadline, c.deadline)) FILTER (
    WHERE COALESCE(e.deadline, c.deadline) IS NOT NULL
  ) AS exercise_deadline_override_distinct_count
FROM exercises e
JOIN chapters c ON c.id = e.chapter_id
WHERE c.course_id = $1
  AND c.deleted_at IS NULL
  AND e.deleted_at IS NULL
GROUP BY e.chapter_id, c.deadline
        "#,
        course_id
    )
    .fetch_all(conn)
    .await?;

    let mut summaries = HashMap::new();
    for row in rows {
        if let Some(chapter_id) = row.chapter_id {
            summaries.insert(
                chapter_id,
                ChapterExerciseDeadlineOverrideSummary {
                    earliest_exercise_deadline_override: row.earliest_exercise_deadline_override,
                    exercise_deadline_override_count: row
                        .exercise_deadline_override_count
                        .unwrap_or(0),
                    exercise_deadline_override_distinct_count: row
                        .exercise_deadline_override_distinct_count
                        .unwrap_or(0),
                },
            );
        }
    }
    Ok(summaries)
}

pub async fn course_instance_chapters(
    conn: &mut PgConnection,
    course_instance_id: Uuid,
) -> ModelResult<Vec<DatabaseChapter>> {
    let chapters = sqlx::query_as!(
        DatabaseChapter,
        r#"
SELECT id,
  created_at,
  updated_at,
  name,
  color,
  course_id,
  deleted_at,
  chapter_image_path,
  chapter_number,
  front_page_id,
  opens_at,
  copied_from,
  deadline,
  course_module_id,
  unlock_points_percentage_override,
  completion_points_percentage_override
FROM chapters
WHERE course_id = (SELECT course_id FROM course_instances WHERE id = $1)
  AND deleted_at IS NULL;
"#,
        course_instance_id
    )
    .fetch_all(conn)
    .await?;
    Ok(chapters)
}

/// Deletes the chapter with its pages and exercises, and records the deletions in the history of
/// the chapter and its pages.
pub async fn delete_chapter(
    conn: &mut PgConnection,
    chapter_id: Uuid,
    author: HistoryAuthor,
) -> ModelResult<DatabaseChapter> {
    let mut tx = conn.begin().await?;
    entity_history::record_deleted(&mut tx, ContentEntityType::Chapter, chapter_id, author).await?;
    let deleted = sqlx::query_as!(
        DatabaseChapter,
        r#"
UPDATE chapters
SET deleted_at = now()
WHERE id = $1
AND deleted_at IS NULL
RETURNING *;
"#,
        chapter_id
    )
    .fetch_one(&mut *tx)
    .await?;
    // After the chapter, since a live chapter's front page can't be deleted.
    for page in crate::pages::get_chapter_page_paths(&mut tx, chapter_id).await? {
        crate::pages::delete_page_and_exercises(&mut tx, page.id, author).await?;
    }
    // Exercises whose chapter_id still points here from a page of another chapter.
    sqlx::query!(
        "UPDATE exercise_tasks SET deleted_at = now() WHERE deleted_at IS NULL AND exercise_slide_id IN (SELECT id FROM exercise_slides WHERE exercise_slides.deleted_at IS NULL AND exercise_id IN (SELECT id FROM exercises WHERE deleted_at IS NULL AND chapter_id = $1));",
        chapter_id
    )
    .execute(&mut *tx).await?;
    sqlx::query!(
        "UPDATE exercise_slides SET deleted_at = now() WHERE deleted_at IS NULL AND exercise_id IN (SELECT id FROM exercises WHERE deleted_at IS NULL AND chapter_id = $1);",
        chapter_id
    )
    .execute(&mut *tx).await?;
    sqlx::query!(
        "UPDATE exercises SET deleted_at = now() WHERE deleted_at IS NULL AND chapter_id = $1;",
        chapter_id
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(deleted)
}

pub async fn get_user_course_instance_chapter_progress(
    conn: &mut PgConnection,
    course_instance_id: Uuid,
    chapter_id: Uuid,
    user_id: Uuid,
) -> ModelResult<UserCourseInstanceChapterProgress> {
    let course_instance =
        crate::course_instances::get_course_instance(conn, course_instance_id).await?;
    let mut exercises = crate::exercises::get_exercises_by_chapter_id(conn, chapter_id).await?;

    let exercise_ids: Vec<Uuid> = exercises.iter_mut().map(|e| e.id).collect();
    let score_maximum: i32 = exercises.into_iter().map(|e| e.score_maximum).sum();

    let user_chapter_metrics = crate::user_exercise_states::get_user_course_chapter_metrics(
        conn,
        course_instance.course_id,
        &exercise_ids,
        user_id,
    )
    .await?;

    let result = UserCourseInstanceChapterProgress {
        score_given: option_f32_to_f32_two_decimals_with_none_as_zero(
            user_chapter_metrics.score_given,
        ),
        score_maximum,
        total_exercises: Some(TryInto::try_into(exercise_ids.len())).transpose()?,
        attempted_exercises: user_chapter_metrics
            .attempted_exercises
            .map(TryInto::try_into)
            .transpose()?,
    };
    Ok(result)
}

pub async fn get_chapter_by_page_id(
    conn: &mut PgConnection,
    page_id: Uuid,
) -> ModelResult<DatabaseChapter> {
    let chapter = sqlx::query_as!(
        DatabaseChapter,
        "
SELECT c.*
FROM chapters c,
  pages p
WHERE c.id = p.chapter_id
  AND p.id = $1
  AND c.deleted_at IS NULL
    ",
        page_id
    )
    .fetch_one(conn)
    .await?;

    Ok(chapter)
}

pub async fn get_chapter_info_by_page_metadata(
    conn: &mut PgConnection,
    current_page_metadata: &PageMetadata,
) -> ModelResult<ChapterInfo> {
    let chapter_page = sqlx::query_as!(
        ChapterInfo,
        "
        SELECT
            c.id as chapter_id,
            c.name as chapter_name,
            c.front_page_id as chapter_front_page_id
        FROM chapters c
        WHERE c.id = $1
        AND c.course_id = $2
            AND c.deleted_at IS NULL;
        ",
        current_page_metadata.chapter_id,
        current_page_metadata.course_id
    )
    .fetch_one(conn)
    .await?;

    Ok(chapter_page)
}

pub async fn set_module(
    conn: &mut PgConnection,
    chapter_id: Uuid,
    module_id: Uuid,
) -> ModelResult<()> {
    sqlx::query!(
        "
UPDATE chapters
SET course_module_id = $2
WHERE id = $1
",
        chapter_id,
        module_id
    )
    .execute(conn)
    .await?;
    Ok(())
}

pub async fn get_for_module(conn: &mut PgConnection, module_id: Uuid) -> ModelResult<Vec<Uuid>> {
    let res = sqlx::query!(
        "
SELECT id
FROM chapters
WHERE course_module_id = $1
AND deleted_at IS NULL
",
        module_id
    )
    .map(|c| c.id)
    .fetch_all(conn)
    .await?;
    Ok(res)
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]

pub struct UserChapterProgress {
    pub user_id: Uuid,
    pub chapter_id: Uuid,
    pub chapter_number: i32,
    pub chapter_name: String,
    pub points_obtained: f64,
    pub exercises_attempted: i64,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]

pub struct ChapterAvailability {
    pub chapter_id: Uuid,
    pub chapter_number: i32,
    pub chapter_name: String,
    pub exercises_available: i64,
    pub points_available: i64,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]

pub struct CourseUserInfo {
    pub first_name: Option<String>,
    pub last_name: Option<String>,
    pub user_id: Uuid,
    pub email: Option<String>,
    pub course_instance: Option<String>,
}

/// Per-user chapter progress for a course. When `user_ids` is `Some`, only those users are included;
/// when `None`, every user with progress in the course is returned.
pub async fn fetch_user_chapter_progress(
    conn: &mut PgConnection,
    course_id: Uuid,
    user_ids: Option<&[Uuid]>,
) -> ModelResult<Vec<UserChapterProgress>> {
    let rows = sqlx::query_as!(
        UserChapterProgress,
        r#"
WITH base AS (
  SELECT ues.user_id,
    ex.chapter_id,
    ues.exercise_id,
    ues.activity_progress,
    COALESCE(ues.score_given, 0)::double precision AS points
  FROM user_exercise_states ues
    JOIN exercises ex ON ex.id = ues.exercise_id
  WHERE ues.course_id = $1
    AND ($2::uuid[] IS NULL OR ues.user_id = ANY($2::uuid[]))
    AND ues.deleted_at IS NULL
    AND ex.deleted_at IS NULL
)
SELECT b.user_id AS user_id,
  c.id AS chapter_id,
  c.chapter_number AS chapter_number,
  c.name AS chapter_name,
  COALESCE(SUM(b.points), 0)::double precision AS "points_obtained!",
  COUNT(DISTINCT b.exercise_id) FILTER (
    WHERE b.activity_progress IN ('completed', 'submitted')
  )::bigint AS "exercises_attempted!"
FROM base b
  JOIN chapters c ON c.id = b.chapter_id
  AND c.deleted_at IS NULL
GROUP BY b.user_id,
  c.id,
  c.chapter_number,
  c.name
ORDER BY b.user_id,
  c.chapter_number
        "#,
        course_id,
        user_ids as Option<&[Uuid]>
    )
    .fetch_all(&mut *conn)
    .await?;

    Ok(rows)
}

pub async fn fetch_chapter_availability(
    conn: &mut PgConnection,
    course_id: Uuid,
) -> ModelResult<Vec<ChapterAvailability>> {
    let rows = sqlx::query_as!(
        ChapterAvailability,
        r#"
SELECT c.id AS chapter_id,
  c.chapter_number AS chapter_number,
  c.name AS chapter_name,
  COALESCE(COUNT(ex.id), 0)::bigint AS "exercises_available!",
  COALESCE(SUM(ex.score_maximum), 0)::bigint AS "points_available!"
FROM chapters c
  JOIN exercises ex ON ex.chapter_id = c.id
WHERE c.course_id = $1
  AND c.deleted_at IS NULL
  AND ex.deleted_at IS NULL
GROUP BY c.id,
  c.chapter_number,
  c.name
ORDER BY c.chapter_number
        "#,
        course_id
    )
    .fetch_all(conn)
    .await?;

    Ok(rows)
}

pub async fn fetch_course_users(
    conn: &mut PgConnection,
    course_id: Uuid,
) -> ModelResult<Vec<CourseUserInfo>> {
    let rows_raw = sqlx::query!(
        r#"
    SELECT
        ud.first_name,
        ud.last_name,
        u.id AS user_id,
        ud.email AS "email?",
        ci.name AS "course_instance?"
    FROM course_instance_enrollments AS cie
    JOIN users              AS u  ON u.id = cie.user_id
    LEFT JOIN user_details  AS ud ON ud.user_id = u.id
    JOIN course_instances   AS ci ON ci.id = cie.course_instance_id
    WHERE cie.course_id = $1
        AND cie.deleted_at IS NULL
    ORDER BY 1, user_id
    "#,
        course_id
    )
    .fetch_all(conn)
    .await?;

    let rows = rows_raw
        .into_iter()
        .map(|r| {
            let first_name = r
                .first_name
                .map(|f| f.trim().to_string())
                .filter(|f| !f.is_empty());
            let last_name = r
                .last_name
                .map(|l| l.trim().to_string())
                .filter(|l| !l.is_empty());

            CourseUserInfo {
                first_name,
                last_name,
                user_id: r.user_id,
                email: r.email,
                course_instance: r.course_instance,
            }
        })
        .collect();

    Ok(rows)
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]

pub struct UnreturnedExercise {
    pub id: Uuid,
    pub name: String,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]

pub struct ChapterLockPreview {
    pub has_unreturned_exercises: bool,
    pub unreturned_exercises_count: i32,
    pub unreturned_exercises: Vec<UnreturnedExercise>,
    pub points_given: f32,
    pub points_maximum: i32,
    /// Points the student needs before they may mark the chapter done; `None` without a
    /// requirement.
    pub points_required: Option<f32>,
    /// Answers in the chapter whose points wait for a peer, self or teacher review.
    pub pending_review_count: i32,
}

pub async fn get_chapter_lock_preview(
    conn: &mut PgConnection,
    chapter_id: Uuid,
    user_id: Uuid,
    course_id: Uuid,
) -> ModelResult<ChapterLockPreview> {
    let standing =
        crate::library::chapter_unlocking::get_user_chapter_standing(conn, user_id, chapter_id)
            .await?;
    let pending_review_count =
        user_exercise_states::count_pending_reviews_in_chapter(conn, user_id, chapter_id).await?;
    let exercises = crate::exercises::get_exercises_by_chapter_id(conn, chapter_id).await?;
    let exercise_ids: Vec<Uuid> = exercises.iter().map(|e| e.id).collect();
    let returned_ids: std::collections::HashSet<Uuid> = if exercise_ids.is_empty() {
        Default::default()
    } else {
        crate::user_exercise_states::get_returned_exercise_ids_for_user_and_course(
            conn,
            &exercise_ids,
            user_id,
            course_id,
        )
        .await?
        .into_iter()
        .collect()
    };
    let unreturned_exercises: Vec<UnreturnedExercise> = exercises
        .into_iter()
        .filter(|e| !returned_ids.contains(&e.id))
        .map(|e| UnreturnedExercise {
            id: e.id,
            name: e.name,
        })
        .collect();
    let count = unreturned_exercises.len() as i32;

    Ok(ChapterLockPreview {
        has_unreturned_exercises: count > 0,
        unreturned_exercises_count: count,
        unreturned_exercises,
        points_given: standing.as_ref().map_or(0.0, |s| s.score_given),
        points_maximum: standing.as_ref().map_or(0, |s| s.score_maximum),
        points_required: standing.as_ref().and_then(|s| s.unlock_points_required()),
        pending_review_count,
    })
}

pub async fn get_previous_chapters_in_module(
    conn: &mut PgConnection,
    chapter_id: Uuid,
) -> ModelResult<Vec<DatabaseChapter>> {
    let chapter = get_chapter(conn, chapter_id).await?;
    let previous_chapters = sqlx::query_as!(
        DatabaseChapter,
        r#"
SELECT *
FROM chapters
WHERE course_module_id = $1
  AND chapter_number < $2
  AND deleted_at IS NULL
ORDER BY chapter_number ASC
        "#,
        chapter.course_module_id,
        chapter.chapter_number
    )
    .fetch_all(conn)
    .await?;
    Ok(previous_chapters)
}

pub async fn move_chapter_exercises_to_manual_review(
    conn: &mut PgConnection,
    chapter_id: Uuid,
    user_id: Uuid,
    course_id: Uuid,
) -> ModelResult<()> {
    let exercises = exercises::get_exercises_by_chapter_id(conn, chapter_id).await?;

    // Same predicate as the repair in migration 20260806122511, so a locked state and a repaired
    // one classify an answer identically.
    let exercise_ids: Vec<Uuid> = exercises.iter().map(|e| e.id).collect();
    let answered_ids: std::collections::HashSet<Uuid> =
        exercise_slide_submissions::get_exercise_ids_with_submissions_for_user(
            conn,
            &exercise_ids,
            user_id,
            course_id,
        )
        .await?
        .into_iter()
        .collect();

    for exercise in exercises {
        let user_exercise_state_result =
            user_exercise_states::get_users_current_by_exercise(conn, user_id, &exercise).await;

        let user_exercise_state = match user_exercise_state_result {
            Ok(state) => state,
            Err(e) => {
                if matches!(
                    e.error_type(),
                    ModelErrorType::PreconditionFailed | ModelErrorType::RecordNotFound
                ) {
                    continue;
                }
                return Err(e);
            }
        };
        if user_exercise_state.reviewing_stage == ReviewingStage::WaitingForManualGrading
            || user_exercise_state.reviewing_stage == ReviewingStage::ReviewedAndLocked
            || user_exercise_state.reviewing_stage == ReviewingStage::Locked
            || user_exercise_state.selected_exercise_slide_id.is_none()
        {
            continue;
        }

        if !answered_ids.contains(&exercise.id) {
            user_exercise_states::update_reviewing_stage(
                conn,
                user_id,
                CourseOrExamId::Course(course_id),
                exercise.id,
                ReviewingStage::NotAnsweredAndLocked,
            )
            .await?;
            continue;
        }

        if exercise.needs_peer_review || exercise.needs_self_review {
            user_exercise_states::update_reviewing_stage(
                conn,
                user_id,
                CourseOrExamId::Course(course_id),
                exercise.id,
                ReviewingStage::WaitingForManualGrading,
            )
            .await?;
            continue;
        }

        if !exercise.teacher_reviews_answer_after_locking
            && user_exercise_state.grading_progress == GradingProgress::FullyGraded
        {
            user_exercise_states::update_reviewing_stage(
                conn,
                user_id,
                CourseOrExamId::Course(course_id),
                exercise.id,
                ReviewingStage::Locked,
            )
            .await?;
            user_exercise_state_updater::update_user_exercise_state(conn, user_exercise_state.id)
                .await?;
            continue;
        }

        user_exercise_states::update_reviewing_stage(
            conn,
            user_id,
            CourseOrExamId::Course(course_id),
            exercise.id,
            ReviewingStage::WaitingForManualGrading,
        )
        .await?;
    }

    Ok(())
}

/// A course's chapters in the order chapter locking opens them: the base module's chapters, then
/// each additional module's, each in chapter number order.
#[derive(Debug, Clone, Default)]
pub struct ChapterOpeningOrder {
    base_module: Vec<OrderedChapter>,
    additional_modules: Vec<Vec<OrderedChapter>>,
}

#[derive(Debug, Clone)]
struct OrderedChapter {
    id: Uuid,
    has_exercises: bool,
    score_maximum: i64,
    /// The chapter's unlock override, else its module's percentage.
    unlock_points_percentage: Option<i32>,
}

impl OrderedChapter {
    /// Whether opening stops at this chapter until the student has done what it asks: marked it
    /// done in `lock_previous`, or met its points requirement in `points_in_previous`.
    fn holds_back_next(&self, rule: ChapterUnlockRule) -> bool {
        match rule {
            ChapterUnlockRule::LockPrevious => self.has_exercises,
            ChapterUnlockRule::PointsInPrevious => {
                self.score_maximum > 0 && self.unlock_points_percentage.is_some_and(|p| p > 0)
            }
        }
    }
}

/// The chapters from the start of `chapters` through the first one that holds back the next, and
/// whether there was one.
fn through_first_holding_back(
    chapters: &[OrderedChapter],
    rule: ChapterUnlockRule,
) -> (Vec<Uuid>, bool) {
    let mut ids = Vec::new();
    for chapter in chapters {
        ids.push(chapter.id);
        if chapter.holds_back_next(rule) {
            return (ids, true);
        }
    }
    (ids, false)
}

impl ChapterOpeningOrder {
    pub async fn load(conn: &mut PgConnection, course_id: Uuid) -> ModelResult<Self> {
        let rows = sqlx::query!(
            r#"
SELECT c.id,
  cm.id AS module_id,
  cm.order_number AS module_order_number,
  COUNT(e.id) > 0 AS "has_exercises!",
  COALESCE(SUM(e.score_maximum), 0)::bigint AS "score_maximum!",
  COALESCE(
    c.unlock_points_percentage_override,
    cm.chapter_unlock_points_percentage
  ) AS unlock_points_percentage
FROM chapters c
  JOIN course_modules cm ON cm.id = c.course_module_id
  AND cm.deleted_at IS NULL
  LEFT JOIN exercises e ON e.chapter_id = c.id
  AND e.deleted_at IS NULL
WHERE c.course_id = $1
  AND c.deleted_at IS NULL
GROUP BY c.id,
  cm.id
ORDER BY cm.order_number,
  cm.id,
  c.chapter_number
            "#,
            course_id
        )
        .fetch_all(conn)
        .await?;
        let mut order = Self::default();
        let mut current_module = None;
        for row in rows {
            let chapter = OrderedChapter {
                id: row.id,
                has_exercises: row.has_exercises,
                score_maximum: row.score_maximum,
                unlock_points_percentage: row.unlock_points_percentage,
            };
            if row.module_order_number == 0 {
                order.base_module.push(chapter);
            } else {
                if current_module != Some(row.module_id) {
                    order.additional_modules.push(Vec::new());
                    current_module = Some(row.module_id);
                }
                order
                    .additional_modules
                    .last_mut()
                    .expect("pushed above")
                    .push(chapter);
            }
        }
        Ok(order)
    }

    /// Every chapter, in opening order. A chapter opens only chapters after it in this order.
    pub fn chapter_ids(&self) -> impl Iterator<Item = Uuid> + '_ {
        self.base_module
            .iter()
            .chain(self.additional_modules.iter().flatten())
            .map(|chapter| chapter.id)
    }

    /// The chapters a student starts with: the base module's chapters through the first one that
    /// holds back the next. In `points_in_previous`, a base module where none does also opens the
    /// start of every additional module.
    pub fn first_chapters(&self, rule: ChapterUnlockRule) -> Vec<Uuid> {
        let (mut ids, held_back) = through_first_holding_back(&self.base_module, rule);
        if rule == ChapterUnlockRule::PointsInPrevious && !held_back {
            ids.extend(self.starts_of_additional_modules(rule));
        }
        ids
    }

    /// The chapters that open once the student is done with `chapter_id`: the following chapters
    /// of its module through the first one that holds back the next. The end of the base module
    /// opens the start of every additional module instead; in `lock_previous` that needs
    /// `base_module_completed` (every base chapter completed and locked), which is ignored
    /// otherwise. Additional modules never open each other.
    pub fn chapters_opened_after(
        &self,
        chapter_id: Uuid,
        rule: ChapterUnlockRule,
        base_module_completed: bool,
    ) -> Vec<Uuid> {
        if let Some(index) = self.base_module.iter().position(|c| c.id == chapter_id) {
            if rule == ChapterUnlockRule::LockPrevious {
                return if base_module_completed {
                    self.starts_of_additional_modules(rule)
                } else {
                    through_first_holding_back(&self.base_module[index + 1..], rule).0
                };
            }
            let (mut ids, held_back) =
                through_first_holding_back(&self.base_module[index + 1..], rule);
            if !held_back {
                ids.extend(self.starts_of_additional_modules(rule));
            }
            return ids;
        }
        self.additional_modules
            .iter()
            .find_map(|module| {
                let index = module.iter().position(|c| c.id == chapter_id)?;
                Some(through_first_holding_back(&module[index + 1..], rule).0)
            })
            .unwrap_or_default()
    }

    /// For each chapter the points requirement of another chapter holds back, in
    /// `points_in_previous`, the chapter whose requirement does: the last one before it that holds
    /// back the next.
    pub fn points_gating_chapters(&self) -> HashMap<Uuid, Uuid> {
        let holding_back: HashSet<Uuid> = self
            .base_module
            .iter()
            .chain(self.additional_modules.iter().flatten())
            .filter(|c| c.holds_back_next(ChapterUnlockRule::PointsInPrevious))
            .map(|c| c.id)
            .collect();
        let mut gating = HashMap::new();
        for chapter_id in self.chapter_ids().filter(|id| holding_back.contains(id)) {
            for opened in
                self.chapters_opened_after(chapter_id, ChapterUnlockRule::PointsInPrevious, false)
            {
                gating.insert(opened, chapter_id);
            }
        }
        gating
    }

    /// The chapter's requirement as `percentage * score_maximum`, comparable with the student's
    /// points times 100 rounded to an integer; 0 when nothing is required.
    pub fn points_needed_times_100(&self, chapter_id: Uuid) -> i64 {
        self.base_module
            .iter()
            .chain(self.additional_modules.iter().flatten())
            .find(|c| c.id == chapter_id)
            .map_or(0, |c| {
                i64::from(c.unlock_points_percentage.unwrap_or(0)) * c.score_maximum
            })
    }

    pub fn is_in_base_module(&self, chapter_id: Uuid) -> bool {
        self.base_module.iter().any(|c| c.id == chapter_id)
    }

    fn base_module_chapter_ids(&self) -> impl Iterator<Item = Uuid> + '_ {
        self.base_module.iter().map(|c| c.id)
    }

    fn starts_of_additional_modules(&self, rule: ChapterUnlockRule) -> Vec<Uuid> {
        self.additional_modules
            .iter()
            .flat_map(|module| through_first_holding_back(module, rule).0)
            .collect()
    }
}

/// The chapters a student starts chapter locking with; see [`ChapterOpeningOrder::first_chapters`].
pub async fn first_chapters_to_unlock(
    conn: &mut PgConnection,
    course_id: Uuid,
) -> ModelResult<Vec<Uuid>> {
    let course = courses::get_course(conn, course_id).await?;
    Ok(ChapterOpeningOrder::load(conn, course_id)
        .await?
        .first_chapters(course.chapter_unlock_rule))
}

/// Opens the chapters that follow `chapter_id` after the user has marked it done. Returns the
/// chapters that were opened; teacher-closed ones stay closed.
pub async fn unlock_next_chapters_for_user(
    conn: &mut PgConnection,
    user_id: Uuid,
    chapter_id: Uuid,
    course_id: Uuid,
) -> ModelResult<Vec<Uuid>> {
    use crate::user_chapter_locking_statuses::{self, ChapterLockingStatus};

    let order = ChapterOpeningOrder::load(conn, course_id).await?;
    let base_module_completed = order.is_in_base_module(chapter_id) && {
        let statuses: HashMap<Uuid, ChapterLockingStatus> =
            user_chapter_locking_statuses::get_all_for_user_and_course(conn, user_id, course_id)
                .await?
                .into_iter()
                .map(|s| (s.chapter_id, s.status))
                .collect();
        order
            .base_module_chapter_ids()
            .all(|id| statuses.get(&id) == Some(&ChapterLockingStatus::CompletedAndLocked))
    };
    let chapter_ids = order.chapters_opened_after(
        chapter_id,
        ChapterUnlockRule::LockPrevious,
        base_module_completed,
    );
    user_chapter_locking_statuses::open_chapters(conn, user_id, course_id, &chapter_ids).await
}

/// Writes every field of the snapshot to the chapter, creating it with the snapshot's id if it does
/// not exist and bringing it back if it is deleted. Does not touch the chapter's pages.
pub async fn upsert_from_snapshot(
    conn: &mut PgConnection,
    snapshot: &crate::library::entity_snapshots::ChapterSnapshot,
) -> ModelResult<()> {
    sqlx::query!(
        r#"
INSERT INTO chapters (
    id,
    course_id,
    course_module_id,
    name,
    color,
    chapter_number,
    front_page_id,
    opens_at,
    deadline,
    chapter_image_path,
    unlock_points_percentage_override,
    completion_points_percentage_override
  )
VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12) ON CONFLICT (id) DO
UPDATE
SET course_module_id = EXCLUDED.course_module_id,
  name = EXCLUDED.name,
  color = EXCLUDED.color,
  chapter_number = EXCLUDED.chapter_number,
  front_page_id = EXCLUDED.front_page_id,
  opens_at = EXCLUDED.opens_at,
  deadline = EXCLUDED.deadline,
  chapter_image_path = EXCLUDED.chapter_image_path,
  unlock_points_percentage_override = EXCLUDED.unlock_points_percentage_override,
  completion_points_percentage_override = EXCLUDED.completion_points_percentage_override,
  deleted_at = NULL
WHERE chapters.course_id = EXCLUDED.course_id
        "#,
        snapshot.id,
        snapshot.course_id,
        snapshot.course_module_id,
        snapshot.name,
        snapshot.color,
        snapshot.chapter_number,
        snapshot.front_page_id,
        snapshot.opens_at,
        snapshot.deadline,
        snapshot.chapter_image_path,
        snapshot.unlock_points_percentage_override,
        snapshot.completion_points_percentage_override,
    )
    .execute(conn)
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    mod move_chapter_exercises_to_manual_review {
        use super::*;
        use crate::{
            exercises::ActivityProgress,
            test_helper::*,
            user_exercise_slide_states,
            user_exercise_states::{self, UserExerciseStateUpdate},
        };

        #[tokio::test]
        async fn fully_graded_auto_review_exercise_becomes_locked() {
            insert_data!(
                :tx,
                :user,
                :org,
                :course,
                instance: _instance,
                :course_module,
                :chapter,
                :page,
                :exercise,
                :slide
            );

            exercises::update_teacher_reviews_answer_after_locking(tx.as_mut(), exercise, false)
                .await
                .unwrap();

            user_exercise_states::upsert_selected_exercise_slide_id(
                tx.as_mut(),
                user,
                exercise,
                Some(course),
                None,
                Some(slide),
            )
            .await
            .unwrap();

            let user_exercise_state = user_exercise_states::get_or_create_user_exercise_state(
                tx.as_mut(),
                user,
                exercise,
                Some(course),
                None,
            )
            .await
            .unwrap();

            exercise_slide_submissions::insert_exercise_slide_submission(
                tx.as_mut(),
                exercise_slide_submissions::NewExerciseSlideSubmission {
                    exercise_slide_id: slide,
                    course_id: Some(course),
                    exam_id: None,
                    user_id: user,
                    exercise_id: exercise,
                    user_points_update_strategy:
                        crate::exercise_task_gradings::UserPointsUpdateStrategy::CanAddPointsAndCanRemovePoints,
                },
            )
            .await
            .unwrap();

            let user_exercise_slide_state =
                user_exercise_slide_states::get_or_insert_by_unique_index(
                    tx.as_mut(),
                    user_exercise_state.id,
                    slide,
                )
                .await
                .unwrap();
            user_exercise_slide_states::update(
                tx.as_mut(),
                user_exercise_slide_state.id,
                Some(1.0),
                GradingProgress::FullyGraded,
            )
            .await
            .unwrap();

            user_exercise_states::update(
                tx.as_mut(),
                UserExerciseStateUpdate {
                    id: user_exercise_state.id,
                    score_given: Some(1.0),
                    activity_progress: ActivityProgress::Completed,
                    reviewing_stage: ReviewingStage::NotStarted,
                    grading_progress: GradingProgress::FullyGraded,
                },
            )
            .await
            .unwrap();

            move_chapter_exercises_to_manual_review(tx.as_mut(), chapter, user, course)
                .await
                .unwrap();

            let exercise = exercises::get_by_id(tx.as_mut(), exercise).await.unwrap();
            let user_exercise_state =
                user_exercise_states::get_users_current_by_exercise(tx.as_mut(), user, &exercise)
                    .await
                    .unwrap();
            assert_eq!(user_exercise_state.reviewing_stage, ReviewingStage::Locked);
        }

        #[tokio::test]
        async fn never_returned_exercise_becomes_not_answered_and_locked() {
            insert_data!(
                :tx,
                :user,
                :org,
                :course,
                instance: _instance,
                :course_module,
                :chapter,
                :page,
                :exercise,
                :slide
            );

            // A selected slide with no submission is what merely viewing an exercise leaves behind.
            user_exercise_states::upsert_selected_exercise_slide_id(
                tx.as_mut(),
                user,
                exercise,
                Some(course),
                None,
                Some(slide),
            )
            .await
            .unwrap();

            user_exercise_states::get_or_create_user_exercise_state(
                tx.as_mut(),
                user,
                exercise,
                Some(course),
                None,
            )
            .await
            .unwrap();

            move_chapter_exercises_to_manual_review(tx.as_mut(), chapter, user, course)
                .await
                .unwrap();

            let exercise = exercises::get_by_id(tx.as_mut(), exercise).await.unwrap();
            let user_exercise_state =
                user_exercise_states::get_users_current_by_exercise(tx.as_mut(), user, &exercise)
                    .await
                    .unwrap();
            assert_eq!(
                user_exercise_state.reviewing_stage,
                ReviewingStage::NotAnsweredAndLocked
            );
        }

        #[tokio::test]
        async fn submitted_peer_review_exercise_still_goes_to_manual_grading() {
            insert_data!(
                :tx,
                :user,
                :org,
                :course,
                instance: _instance,
                :course_module,
                :chapter,
                :page,
                :exercise,
                :slide
            );

            exercises::set_exercise_to_use_exercise_specific_peer_or_self_review_config(
                tx.as_mut(),
                exercise,
                true,
                false,
                false,
            )
            .await
            .unwrap();

            user_exercise_states::upsert_selected_exercise_slide_id(
                tx.as_mut(),
                user,
                exercise,
                Some(course),
                None,
                Some(slide),
            )
            .await
            .unwrap();

            user_exercise_states::get_or_create_user_exercise_state(
                tx.as_mut(),
                user,
                exercise,
                Some(course),
                None,
            )
            .await
            .unwrap();

            // A submitted peer review answer sits at activity_progress InProgress until the reviews
            // are done, so answered-ness has to be decided by the submission, not that column.
            exercise_slide_submissions::insert_exercise_slide_submission(
                tx.as_mut(),
                exercise_slide_submissions::NewExerciseSlideSubmission {
                    exercise_slide_id: slide,
                    course_id: Some(course),
                    exam_id: None,
                    user_id: user,
                    exercise_id: exercise,
                    user_points_update_strategy:
                        crate::exercise_task_gradings::UserPointsUpdateStrategy::CanAddPointsAndCanRemovePoints,
                },
            )
            .await
            .unwrap();

            move_chapter_exercises_to_manual_review(tx.as_mut(), chapter, user, course)
                .await
                .unwrap();

            let exercise = exercises::get_by_id(tx.as_mut(), exercise).await.unwrap();
            let user_exercise_state =
                user_exercise_states::get_users_current_by_exercise(tx.as_mut(), user, &exercise)
                    .await
                    .unwrap();
            assert_eq!(
                user_exercise_state.reviewing_stage,
                ReviewingStage::WaitingForManualGrading
            );
        }
    }

    mod constraints {
        use super::*;
        use crate::{courses::NewCourse, library, test_helper::*};

        #[tokio::test]
        async fn cannot_create_chapter_for_different_course_than_its_module() {
            let app_config =
                init_app_conf().expect("Application Configuration initialization failed");
            insert_data!(:tx, :user, :org, course: course_1, instance: _instance, :course_module);
            let course_2 = library::content_management::create_new_course(
                tx.as_mut(),
                &app_config,
                PKeyPolicy::Generate,
                NewCourse {
                    name: "".to_string(),
                    slug: "course-2".to_string(),
                    organization_id: org,
                    language_code: "en".to_string(),
                    teacher_in_charge_name: "Teacher".to_string(),
                    teacher_in_charge_email: "teacher@example.com".to_string(),
                    description: "".to_string(),
                    is_draft: false,
                    is_test_mode: false,
                    is_unlisted: false,
                    copy_user_permissions: false,
                    is_joinable_by_code_only: false,
                    join_code: None,
                    ask_marketing_consent: false,
                    flagged_answers_threshold: Some(3),
                    can_add_chatbot: false,
                },
                user,
                |_, _, _, _| unimplemented!(),
                |_| unimplemented!(),
            )
            .await
            .unwrap()
            .0
            .id;
            let chapter_result_2 = insert(
                tx.as_mut(),
                PKeyPolicy::Generate,
                &NewChapter {
                    name: "Chapter of second course".to_string(),
                    color: None,
                    course_id: course_2,
                    chapter_number: 0,
                    front_page_id: None,
                    opens_at: None,
                    deadline: None,
                    course_module_id: Some(course_module.id),
                    unlock_points_percentage_override: None,
                    completion_points_percentage_override: None,
                },
            )
            .await;
            assert!(
                chapter_result_2.is_err(),
                "Expected chapter creation to fail when course module belongs to a different course."
            );
        }
    }
}
