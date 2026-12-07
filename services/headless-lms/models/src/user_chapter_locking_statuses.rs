use std::collections::HashMap;

use crate::error::missing_model_error;
use crate::prelude::*;
use utoipa::ToSchema;

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, Copy, ToSchema, sqlx::Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "chapter_locking_status", rename_all = "snake_case")]
pub enum ChapterLockingStatus {
    /// Chapter is unlocked and exercises can be submitted.
    Unlocked,
    /// Chapter content is accessible, but exercises are locked (chapter has been completed).
    CompletedAndLocked,
    /// Chapter is locked because previous chapters are not completed.
    NotUnlockedYet,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema, sqlx::FromRow)]

pub struct UserChapterLockingStatus {
    pub id: Uuid,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
    pub user_id: Uuid,
    pub chapter_id: Uuid,
    pub course_id: Uuid,
    pub status: ChapterLockingStatus,
    /// Set when a teacher closed the chapter; automatic unlocking by points skips such rows.
    pub locked_by_teacher: bool,
}

/// The user's status in the chapter. With `course_id` and `course_locking_enabled` set, a missing
/// status, or a `not_unlocked_yet` one no teacher set, is first settled as
/// [`get_or_init_all_for_course`] settles it, so the stored status agrees with
/// [`get_or_derive_all_for_course`] even when an opening was missed.
pub async fn get_or_init_status_row(
    conn: &mut PgConnection,
    user_id: Uuid,
    chapter_id: Uuid,
    course_id: Option<Uuid>,
    course_locking_enabled: Option<bool>,
) -> ModelResult<Option<UserChapterLockingStatus>> {
    let stored = get_stored_status_row(conn, user_id, chapter_id).await?;
    let (Some(course_id), Some(true)) = (course_id, course_locking_enabled) else {
        return Ok(stored);
    };
    if let Some(row) = &stored
        && (row.status != ChapterLockingStatus::NotUnlockedYet || row.locked_by_teacher)
    {
        return Ok(stored);
    }
    let course = crate::courses::get_course(conn, course_id).await?;
    settle_for_user(conn, &course, user_id).await?;
    match get_stored_status_row(conn, user_id, chapter_id).await? {
        Some(row) => Ok(Some(row)),
        None => Ok(Some(
            ensure_not_unlocked_yet_status(&mut *conn, user_id, chapter_id, course_id).await?,
        )),
    }
}

async fn get_stored_status_row(
    conn: &mut PgConnection,
    user_id: Uuid,
    chapter_id: Uuid,
) -> ModelResult<Option<UserChapterLockingStatus>> {
    let res = sqlx::query_as!(
        UserChapterLockingStatus,
        r#"
SELECT *
FROM user_chapter_locking_statuses
WHERE user_id = $1
  AND chapter_id = $2
  AND deleted_at IS NULL
        "#,
        user_id,
        chapter_id
    )
    .fetch_optional(&mut *conn)
    .await?;
    Ok(res)
}

/// Starts the user's chapter locking in the course and opens the chapters their points open, so
/// their stored statuses are settled. A no-op without chapter locking.
async fn settle_for_user(
    conn: &mut PgConnection,
    course: &crate::courses::Course,
    user_id: Uuid,
) -> ModelResult<()> {
    if course.chapter_locking_enabled {
        init_for_users(conn, course.id, &[user_id]).await?;
        crate::library::chapter_unlocking::open_chapters_by_points_if_met(conn, course, user_id)
            .await?;
    }
    Ok(())
}

pub async fn get_or_init_status(
    conn: &mut PgConnection,
    user_id: Uuid,
    chapter_id: Uuid,
    course_id: Option<Uuid>,
    course_locking_enabled: Option<bool>,
) -> ModelResult<Option<ChapterLockingStatus>> {
    Ok(
        get_or_init_status_row(conn, user_id, chapter_id, course_id, course_locking_enabled)
            .await?
            .map(|s| s.status),
    )
}

pub async fn unlock_chapter(
    conn: &mut PgConnection,
    user_id: Uuid,
    chapter_id: Uuid,
    course_id: Uuid,
) -> ModelResult<UserChapterLockingStatus> {
    let res = sqlx::query_as!(
        UserChapterLockingStatus,
        r#"
INSERT INTO user_chapter_locking_statuses (user_id, chapter_id, course_id, status, deleted_at)
VALUES ($1, $2, $3, 'unlocked'::chapter_locking_status, NULL)
ON CONFLICT ON CONSTRAINT idx_user_chapter_locking_statuses_user_chapter_active DO UPDATE
SET status = 'unlocked'::chapter_locking_status, deleted_at = NULL, locked_by_teacher = FALSE
RETURNING *
        "#,
        user_id,
        chapter_id,
        course_id
    )
    .fetch_optional(&mut *conn)
    .await?;

    res.ok_or_else(missing_model_error(
        ModelErrorType::NotFound,
        "Failed to unlock chapter",
    ))
}

pub async fn complete_and_lock_chapter(
    conn: &mut PgConnection,
    user_id: Uuid,
    chapter_id: Uuid,
    course_id: Uuid,
) -> ModelResult<UserChapterLockingStatus> {
    let res = sqlx::query_as!(
        UserChapterLockingStatus,
        r#"
INSERT INTO user_chapter_locking_statuses (user_id, chapter_id, course_id, status, deleted_at)
VALUES ($1, $2, $3, 'completed_and_locked'::chapter_locking_status, NULL)
ON CONFLICT ON CONSTRAINT idx_user_chapter_locking_statuses_user_chapter_active DO UPDATE
SET status = 'completed_and_locked'::chapter_locking_status, deleted_at = NULL
RETURNING *
        "#,
        user_id,
        chapter_id,
        course_id
    )
    .fetch_optional(&mut *conn)
    .await?;

    res.ok_or_else(missing_model_error(
        ModelErrorType::NotFound,
        "Failed to complete chapter",
    ))
}

pub async fn set_chapter_status(
    conn: &mut PgConnection,
    user_id: Uuid,
    chapter_id: Uuid,
    course_id: Uuid,
    status: ChapterLockingStatus,
) -> ModelResult<UserChapterLockingStatus> {
    let res = sqlx::query_as!(
        UserChapterLockingStatus,
        r#"
INSERT INTO user_chapter_locking_statuses (user_id, chapter_id, course_id, status, deleted_at)
VALUES ($1, $2, $3, $4, NULL)
ON CONFLICT ON CONSTRAINT idx_user_chapter_locking_statuses_user_chapter_active DO UPDATE
SET status = $4, deleted_at = NULL
RETURNING *
        "#,
        user_id,
        chapter_id,
        course_id,
        status as ChapterLockingStatus,
    )
    .fetch_optional(&mut *conn)
    .await?;

    res.ok_or_else(missing_model_error(
        ModelErrorType::NotFound,
        "Failed to set chapter status",
    ))
}

/// Sets the status as a teacher's decision. `not_unlocked_yet` marks the chapter as closed by the
/// teacher, which automatic opening leaves alone and which opens nothing after it; the other
/// statuses lift that mark, and `completed_and_locked` counts as the user's own completion.
/// Unlocking also opens the chapters the user's points now open, in a course that opens chapters by
/// points.
pub async fn set_status_by_teacher(
    conn: &mut PgConnection,
    user_id: Uuid,
    chapter_id: Uuid,
    course_id: Uuid,
    status: ChapterLockingStatus,
) -> ModelResult<UserChapterLockingStatus> {
    let res = sqlx::query_as!(
        UserChapterLockingStatus,
        r#"
INSERT INTO user_chapter_locking_statuses (
    user_id,
    chapter_id,
    course_id,
    status,
    locked_by_teacher,
    deleted_at
  )
VALUES ($1, $2, $3, $4, $5, NULL) ON CONFLICT ON CONSTRAINT idx_user_chapter_locking_statuses_user_chapter_active DO
UPDATE
SET status = $4,
  locked_by_teacher = $5,
  deleted_at = NULL
RETURNING *
        "#,
        user_id,
        chapter_id,
        course_id,
        status as ChapterLockingStatus,
        status == ChapterLockingStatus::NotUnlockedYet,
    )
    .fetch_optional(&mut *conn)
    .await?;
    let res = res.ok_or_else(missing_model_error(
        ModelErrorType::NotFound,
        "Failed to set chapter status",
    ))?;
    if status == ChapterLockingStatus::Unlocked {
        let course = crate::courses::get_course(conn, course_id).await?;
        crate::library::chapter_unlocking::open_chapters_by_points_if_met(conn, &course, user_id)
            .await?;
    }
    Ok(res)
}

/// Opens the chapters for the user: missing statuses and `not_unlocked_yet` ones become
/// `unlocked`, except those a teacher closed. Never closes anything. Returns the chapters opened.
pub async fn open_chapters(
    conn: &mut PgConnection,
    user_id: Uuid,
    course_id: Uuid,
    chapter_ids: &[Uuid],
) -> ModelResult<Vec<Uuid>> {
    let to_open: Vec<(Uuid, Uuid)> = chapter_ids.iter().map(|id| (user_id, *id)).collect();
    Ok(open_chapters_for_users(conn, course_id, &to_open)
        .await?
        .into_iter()
        .map(|(_, chapter_id)| chapter_id)
        .collect())
}

/// [`open_chapters`] for `(user id, chapter id)` pairs, which must be distinct. Returns the pairs
/// opened.
pub async fn open_chapters_for_users(
    conn: &mut PgConnection,
    course_id: Uuid,
    to_open: &[(Uuid, Uuid)],
) -> ModelResult<Vec<(Uuid, Uuid)>> {
    if to_open.is_empty() {
        return Ok(Vec::new());
    }
    let (user_ids, chapter_ids): (Vec<Uuid>, Vec<Uuid>) = to_open.iter().copied().unzip();
    let opened = sqlx::query!(
        r#"
INSERT INTO user_chapter_locking_statuses (user_id, chapter_id, course_id, status, deleted_at)
SELECT o.user_id,
  o.chapter_id,
  $1,
  'unlocked'::chapter_locking_status,
  NULL::timestamptz
FROM UNNEST($2::uuid [], $3::uuid []) AS o(user_id, chapter_id) ON CONFLICT ON CONSTRAINT idx_user_chapter_locking_statuses_user_chapter_active DO
UPDATE
SET status = 'unlocked'::chapter_locking_status
WHERE user_chapter_locking_statuses.status = 'not_unlocked_yet'::chapter_locking_status
  AND NOT user_chapter_locking_statuses.locked_by_teacher
RETURNING user_id,
  chapter_id
        "#,
        course_id,
        &user_ids,
        &chapter_ids,
    )
    .fetch_all(conn)
    .await?;
    Ok(opened
        .into_iter()
        .map(|row| (row.user_id, row.chapter_id))
        .collect())
}

/// The user's stored statuses in the course's chapters, first settling them when a chapter has no
/// status yet or one that settling could open.
pub async fn get_or_init_all_for_course(
    conn: &mut PgConnection,
    user_id: Uuid,
    course: &crate::courses::Course,
) -> ModelResult<Vec<UserChapterLockingStatus>> {
    let stored = get_all_for_user_and_course(conn, user_id, course.id).await?;
    if !course.chapter_locking_enabled || !needs_settling(conn, user_id, course, &stored).await? {
        return Ok(stored);
    }
    settle_for_user(conn, course, user_id).await?;
    get_all_for_user_and_course(conn, user_id, course.id).await
}

/// Whether [`settle_for_user`] could change the user's `stored` statuses: some chapter has none, or
/// one that automatic opening may open is a starting chapter or in a course that opens by points.
async fn needs_settling(
    conn: &mut PgConnection,
    user_id: Uuid,
    course: &crate::courses::Course,
    stored: &[UserChapterLockingStatus],
) -> ModelResult<bool> {
    let openable: Vec<Uuid> = stored
        .iter()
        .filter(|row| ChapterLockState::from(*row).can_be_opened_automatically())
        .map(|row| row.chapter_id)
        .collect();
    if !openable.is_empty() && crate::library::chapter_unlocking::opens_by_points(course) {
        return Ok(true);
    }
    if has_chapters_without_status(conn, user_id, course.id).await? {
        return Ok(true);
    }
    if openable.is_empty() {
        return Ok(false);
    }
    let first_chapters =
        crate::library::chapter_unlocking::ChapterOpeningOrder::load(conn, course.id)
            .await?
            .first_chapters(course.chapter_unlock_rule);
    Ok(openable.iter().any(|id| first_chapters.contains(id)))
}

async fn has_chapters_without_status(
    conn: &mut PgConnection,
    user_id: Uuid,
    course_id: Uuid,
) -> ModelResult<bool> {
    let res = sqlx::query!(
        r#"
SELECT EXISTS (
    SELECT 1
    FROM chapters c
    WHERE c.course_id = $2
      AND c.deleted_at IS NULL
      AND NOT EXISTS (
        SELECT 1
        FROM user_chapter_locking_statuses s
        WHERE s.user_id = $1
          AND s.chapter_id = c.id
          AND s.deleted_at IS NULL
      )
  ) AS "exists!"
        "#,
        user_id,
        course_id
    )
    .fetch_one(conn)
    .await?;
    Ok(res.exists)
}

/// A chapter's status for a user, with whether a teacher closed it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChapterLockState {
    pub status: ChapterLockingStatus,
    pub locked_by_teacher: bool,
}

impl From<&UserChapterLockingStatus> for ChapterLockState {
    fn from(row: &UserChapterLockingStatus) -> Self {
        Self {
            status: row.status,
            locked_by_teacher: row.locked_by_teacher,
        }
    }
}

impl ChapterLockState {
    pub(crate) const NOT_UNLOCKED_YET: Self = Self {
        status: ChapterLockingStatus::NotUnlockedYet,
        locked_by_teacher: false,
    };

    /// Whether automatic unlocking may open the chapter.
    pub fn can_be_opened_automatically(&self) -> bool {
        self.status == ChapterLockingStatus::NotUnlockedYet && !self.locked_by_teacher
    }
}

/// The user's chapter statuses in the course as [`get_or_init_all_for_course`] would leave them,
/// by chapter id, without storing anything: a chapter without a status reads as
/// `not_unlocked_yet`, and of the chapters `not_unlocked_yet` that no teacher closed, the starting
/// ones and, in `points_in_previous`, those the user's points open read as `unlocked`. For read
/// paths on a course with chapter locking on; [`get_or_derive_all_with_locks_for_course`] adds why
/// each closed chapter is closed.
pub async fn get_or_derive_all_for_course(
    conn: &mut PgConnection,
    user_id: Uuid,
    course: &crate::courses::Course,
) -> ModelResult<HashMap<Uuid, ChapterLockingStatus>> {
    let chapter_ids: Vec<Uuid> = crate::chapters::get_course_chapters(conn, course.id)
        .await?
        .iter()
        .map(|chapter| chapter.id)
        .collect();
    Ok(derive_states(conn, user_id, course, &chapter_ids)
        .await?
        .states
        .into_iter()
        .map(|(chapter_id, state)| (chapter_id, state.status))
        .collect())
}

/// What [`derive_states`] read, kept so callers needn't read it again.
struct DerivedStates {
    states: HashMap<Uuid, ChapterLockState>,
    order: crate::library::chapter_unlocking::ChapterOpeningOrder,
    /// Empty unless the course opens chapters by points and a chapter was left to open.
    standings: Vec<crate::user_exercise_states::UserChapterStanding>,
}

/// `chapter_ids` are every non-deleted chapter of the course.
async fn derive_states(
    conn: &mut PgConnection,
    user_id: Uuid,
    course: &crate::courses::Course,
    chapter_ids: &[Uuid],
) -> ModelResult<DerivedStates> {
    let mut states: HashMap<Uuid, ChapterLockState> =
        get_all_for_user_and_course(conn, user_id, course.id)
            .await?
            .iter()
            .map(|s| (s.chapter_id, ChapterLockState::from(s)))
            .collect();
    for chapter_id in chapter_ids {
        states
            .entry(*chapter_id)
            .or_insert(ChapterLockState::NOT_UNLOCKED_YET);
    }
    let order =
        crate::library::chapter_unlocking::ChapterOpeningOrder::load(conn, course.id).await?;
    for chapter_id in order.first_chapters(course.chapter_unlock_rule) {
        if let Some(state) = states.get_mut(&chapter_id)
            && state.can_be_opened_automatically()
        {
            state.status = ChapterLockingStatus::Unlocked;
        }
    }
    let mut standings = Vec::new();
    if crate::library::chapter_unlocking::opens_by_points(course)
        && crate::library::chapter_unlocking::has_chapters_to_open(&states)
    {
        standings = crate::user_exercise_states::get_user_chapter_standings(
            conn,
            &[course.id],
            &[user_id],
            None,
        )
        .await?;
        for chapter_id in crate::library::chapter_unlocking::chapters_opened_by_points(
            &order, &standings, &states,
        ) {
            if let Some(state) = states.get_mut(&chapter_id) {
                state.status = ChapterLockingStatus::Unlocked;
            }
        }
    }
    Ok(DerivedStates {
        states,
        order,
        standings,
    })
}

/// Why a user cannot submit to a chapter's exercises.
#[derive(Debug, Clone, PartialEq)]
pub enum ChapterLock {
    /// A teacher closed the chapter for the user.
    ClosedByTeacher,
    /// The chapter is completed and locked, by the user or by a teacher marking it done.
    LockedByStudent,
    /// In `lock_previous`, opens once the user completes and locks `chapter`. `None` when no
    /// single chapter opens it, as for the start of an additional module, which waits for the
    /// whole base module.
    RequiresPreviousCompleted { chapter: Option<PrecedingChapter> },
    /// In `points_in_previous`, opens once the user has `points_required` points in `chapter`.
    RequiresPoints {
        chapter: PrecedingChapter,
        points_required: f32,
        points_given: f32,
    },
}

/// The earlier chapter a closed chapter waits on.
#[derive(Debug, Clone, PartialEq)]
pub struct PrecedingChapter {
    pub id: Uuid,
    pub name: String,
    pub chapter_number: i32,
}

/// A chapter's status for the user, with why it takes no submissions when it does not.
#[derive(Debug, Clone, PartialEq)]
pub struct ChapterStatusWithLock {
    pub status: ChapterLockingStatus,
    /// `None` exactly when the chapter takes submissions.
    pub lock: Option<ChapterLock>,
}

/// [`get_or_derive_all_for_course`] with why each closed chapter is closed, so a client and the
/// submit refusal tell a student the same thing. Empty when the course does not lock chapters.
pub async fn get_or_derive_all_with_locks_for_course(
    conn: &mut PgConnection,
    user_id: Uuid,
    course: &crate::courses::Course,
) -> ModelResult<HashMap<Uuid, ChapterStatusWithLock>> {
    if !course.chapter_locking_enabled {
        return Ok(HashMap::new());
    }
    let chapters = crate::chapters::get_course_chapters(conn, course.id).await?;
    let chapters: Vec<&crate::chapters::DatabaseChapter> = chapters.iter().collect();
    get_or_derive_all_with_locks_for_chapters(conn, user_id, course, &chapters).await
}

/// [`get_or_derive_all_with_locks_for_course`] for a caller that has already loaded the course's
/// chapters; `chapters` must be every non-deleted chapter of the course.
pub async fn get_or_derive_all_with_locks_for_chapters(
    conn: &mut PgConnection,
    user_id: Uuid,
    course: &crate::courses::Course,
    chapters: &[&crate::chapters::DatabaseChapter],
) -> ModelResult<HashMap<Uuid, ChapterStatusWithLock>> {
    if !course.chapter_locking_enabled {
        return Ok(HashMap::new());
    }
    let chapter_ids: Vec<Uuid> = chapters.iter().map(|chapter| chapter.id).collect();
    let DerivedStates {
        states,
        order,
        standings,
    } = derive_states(conn, user_id, course, &chapter_ids).await?;
    let preceding_chapters = order.gating_chapters(course.chapter_unlock_rule);
    let standings: HashMap<Uuid, &crate::user_exercise_states::UserChapterStanding> =
        standings.iter().map(|s| (s.chapter_id, s)).collect();
    let chapters_by_id: HashMap<Uuid, &crate::chapters::DatabaseChapter> =
        chapters.iter().map(|c| (c.id, *c)).collect();
    let preceding = |chapter_id: Uuid| {
        let preceding_id = preceding_chapters.get(&chapter_id)?;
        let chapter = chapters_by_id.get(preceding_id)?;
        Some(PrecedingChapter {
            id: chapter.id,
            name: chapter.name.clone(),
            chapter_number: chapter.chapter_number,
        })
    };
    Ok(states
        .into_iter()
        .map(|(chapter_id, state)| {
            let lock = match state.status {
                ChapterLockingStatus::Unlocked => None,
                _ if state.locked_by_teacher => Some(ChapterLock::ClosedByTeacher),
                ChapterLockingStatus::CompletedAndLocked => Some(ChapterLock::LockedByStudent),
                ChapterLockingStatus::NotUnlockedYet => {
                    let chapter = preceding(chapter_id);
                    let points = chapter.as_ref().and_then(|c| {
                        let standing = standings.get(&c.id)?;
                        Some((
                            standing.unlock_points_required()?,
                            headless_lms_utils::numbers::f32_to_two_decimals(standing.score_given),
                        ))
                    });
                    Some(match (chapter, points) {
                        (Some(chapter), Some((points_required, points_given))) => {
                            ChapterLock::RequiresPoints {
                                chapter,
                                points_required,
                                points_given,
                            }
                        }
                        (chapter, _) => ChapterLock::RequiresPreviousCompleted { chapter },
                    })
                }
            };
            (
                chapter_id,
                ChapterStatusWithLock {
                    status: state.status,
                    lock,
                },
            )
        })
        .collect())
}

/// The statuses stored for the user in the course's chapters that aren't deleted.
pub(crate) async fn get_all_for_user_and_course(
    conn: &mut PgConnection,
    user_id: Uuid,
    course_id: Uuid,
) -> ModelResult<Vec<UserChapterLockingStatus>> {
    let statuses = sqlx::query_as!(
        UserChapterLockingStatus,
        r#"
SELECT *
FROM user_chapter_locking_statuses s
WHERE s.user_id = $1
  AND s.course_id = $2
  AND s.deleted_at IS NULL
  AND EXISTS (
    SELECT 1
    FROM chapters c
    WHERE c.id = s.chapter_id
      AND c.deleted_at IS NULL
  )
        "#,
        user_id,
        course_id
    )
    .fetch_all(&mut *conn)
    .await?;
    Ok(statuses)
}

/// The stored statuses of the given users in the course's chapters that aren't deleted.
pub(crate) async fn get_all_for_users_and_course(
    conn: &mut PgConnection,
    course_id: Uuid,
    user_ids: &[Uuid],
) -> ModelResult<Vec<UserChapterLockingStatus>> {
    let statuses = sqlx::query_as!(
        UserChapterLockingStatus,
        r#"
SELECT *
FROM user_chapter_locking_statuses s
WHERE s.user_id = ANY($1)
  AND s.course_id = $2
  AND s.deleted_at IS NULL
  AND EXISTS (
    SELECT 1
    FROM chapters c
    WHERE c.id = s.chapter_id
      AND c.deleted_at IS NULL
  )
        "#,
        user_ids,
        course_id
    )
    .fetch_all(&mut *conn)
    .await?;
    Ok(statuses)
}

/// Starts chapter locking in the course for the users: every chapter without a status gets
/// `not_unlocked_yet`, and the starting chapters ([`ChapterOpeningOrder::first_chapters`]) open
/// wherever they are `not_unlocked_yet` and no teacher closed them. For courses with chapter
/// locking on.
///
/// [`ChapterOpeningOrder::first_chapters`]: crate::library::chapter_unlocking::ChapterOpeningOrder::first_chapters
pub async fn init_for_users(
    conn: &mut PgConnection,
    course_id: Uuid,
    user_ids: &[Uuid],
) -> ModelResult<()> {
    sqlx::query!(
        r#"
INSERT INTO user_chapter_locking_statuses (user_id, chapter_id, course_id, status, deleted_at)
SELECT u.user_id,
  chapters.id,
  $2,
  'not_unlocked_yet'::chapter_locking_status,
  NULL
FROM UNNEST($1::uuid []) AS u(user_id)
  CROSS JOIN chapters
WHERE chapters.course_id = $2
  AND chapters.deleted_at IS NULL
  AND NOT EXISTS (
    SELECT 1
    FROM user_chapter_locking_statuses s
    WHERE s.user_id = u.user_id
      AND s.chapter_id = chapters.id
      AND s.deleted_at IS NULL
  )
ON CONFLICT (user_id, chapter_id, deleted_at) DO NOTHING
        "#,
        user_ids,
        course_id
    )
    .execute(&mut *conn)
    .await?;
    let mut user_ids = user_ids.to_vec();
    user_ids.sort_unstable();
    user_ids.dedup();
    let chapters = crate::chapters::first_chapters_to_unlock(conn, course_id).await?;
    let to_open: Vec<(Uuid, Uuid)> = user_ids
        .iter()
        .flat_map(|user_id| {
            chapters
                .iter()
                .map(move |chapter_id| (*user_id, *chapter_id))
        })
        .collect();
    open_chapters_for_users(conn, course_id, &to_open).await?;
    Ok(())
}

pub async fn get_all_for_course(
    conn: &mut PgConnection,
    course: &crate::courses::Course,
) -> ModelResult<Vec<UserChapterLockingStatus>> {
    if !course.chapter_locking_enabled {
        return Ok(Vec::new());
    }

    let rows = sqlx::query_as!(
        UserChapterLockingStatus,
        r#"
SELECT *
FROM user_chapter_locking_statuses
WHERE course_id = $1
  AND deleted_at IS NULL
        "#,
        course.id
    )
    .fetch_all(&mut *conn)
    .await?;

    Ok(rows)
}

/// Returns all chapter locking statuses for the given users in a course.
pub async fn get_for_users_and_course(
    conn: &mut PgConnection,
    user_ids: &[Uuid],
    course: &crate::courses::Course,
) -> ModelResult<Vec<UserChapterLockingStatus>> {
    if !course.chapter_locking_enabled {
        return Ok(Vec::new());
    }

    let rows = sqlx::query_as!(
        UserChapterLockingStatus,
        r#"
SELECT *
FROM user_chapter_locking_statuses
WHERE course_id = $1
  AND user_id = ANY($2::uuid[])
  AND deleted_at IS NULL
        "#,
        course.id,
        user_ids
    )
    .fetch_all(&mut *conn)
    .await?;

    Ok(rows)
}

/// Returns all chapter locking statuses for a specific user in a course.
pub async fn get_for_user_and_course(
    conn: &mut PgConnection,
    user_id: Uuid,
    course: &crate::courses::Course,
) -> ModelResult<Vec<UserChapterLockingStatus>> {
    if !course.chapter_locking_enabled {
        return Ok(Vec::new());
    }

    let rows = sqlx::query_as!(
        UserChapterLockingStatus,
        r#"
SELECT *
FROM user_chapter_locking_statuses
WHERE user_id = $1
  AND course_id = $2
  AND deleted_at IS NULL
        "#,
        user_id,
        course.id
    )
    .fetch_all(&mut *conn)
    .await?;

    Ok(rows)
}

/// Creates a status row with `not_unlocked_yet` status if one doesn't exist.
/// If a row already exists (with any status), returns the existing row without modifying it.
/// This function does not overwrite existing statuses.
pub async fn ensure_not_unlocked_yet_status(
    conn: &mut PgConnection,
    user_id: Uuid,
    chapter_id: Uuid,
    course_id: Uuid,
) -> ModelResult<UserChapterLockingStatus> {
    let res: Option<UserChapterLockingStatus> = sqlx::query_as!(
        UserChapterLockingStatus,
        r#"
INSERT INTO user_chapter_locking_statuses (user_id, chapter_id, course_id, status, deleted_at)
VALUES ($1, $2, $3, 'not_unlocked_yet'::chapter_locking_status, NULL)
ON CONFLICT (user_id, chapter_id, deleted_at) DO NOTHING
RETURNING *
        "#,
        user_id,
        chapter_id,
        course_id
    )
    .fetch_optional(&mut *conn)
    .await?;

    if let Some(status) = res {
        return Ok(status);
    }

    let retrieved = sqlx::query_as!(
        UserChapterLockingStatus,
        r#"
SELECT *
FROM user_chapter_locking_statuses
WHERE user_id = $1
  AND chapter_id = $2
  AND deleted_at IS NULL
        "#,
        user_id,
        chapter_id
    )
    .fetch_optional(&mut *conn)
    .await?;

    retrieved.ok_or_else(missing_model_error(
        ModelErrorType::NotFound,
        "Failed to ensure not_unlocked_yet status",
    ))
}

/// Unlocks the provided chapters for a user within a course.
pub async fn unlock_chapters_for_user(
    conn: &mut PgConnection,
    user_id: Uuid,
    course_id: Uuid,
    chapter_ids: &[Uuid],
) -> ModelResult<()> {
    if chapter_ids.is_empty() {
        return Ok(());
    }

    let course = crate::courses::get_course(conn, course_id).await?;
    if !course.chapter_locking_enabled {
        sqlx::query!(
            r#"
UPDATE user_chapter_locking_statuses
SET deleted_at = NOW()
WHERE user_id = $1
  AND course_id = $2
  AND chapter_id = ANY($3)
  AND deleted_at IS NULL
            "#,
            user_id,
            course_id,
            chapter_ids
        )
        .execute(&mut *conn)
        .await?;

        return Ok(());
    }

    sqlx::query!(
        r#"
UPDATE user_chapter_locking_statuses
SET status = 'unlocked'::chapter_locking_status, deleted_at = NULL, locked_by_teacher = FALSE
WHERE user_id = $1
  AND course_id = $2
  AND chapter_id = ANY($3)
  AND status = 'completed_and_locked'::chapter_locking_status
  AND deleted_at IS NULL
        "#,
        user_id,
        course_id,
        chapter_ids
    )
    .execute(&mut *conn)
    .await?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_helper::*;

    /// Updates chapter locking on a course for test setup.
    async fn set_course_chapter_locking_enabled(
        tx: &mut PgConnection,
        course_id: Uuid,
        chapter_locking_enabled: bool,
    ) {
        let app_config = init_app_conf().expect("Application Configuration initialization failed");
        let course = crate::courses::get_course(tx, course_id).await.unwrap();
        let live = crate::library::entity_snapshots::course_settings_of(tx, &course)
            .await
            .unwrap();
        crate::courses::write_settings(
            tx,
            &app_config,
            &crate::library::entity_snapshots::CourseSettingsSnapshot {
                chapter_locking_enabled,
                ..live.clone()
            },
            &live,
            false,
            &crate::courses::TextEmbeddings::default(),
        )
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn get_status_returns_none_when_no_status_exists() {
        insert_data!(:tx, :user, :org, course: course, instance: _instance, :course_module);
        let chapter = crate::chapters::insert(
            tx.as_mut(),
            PKeyPolicy::Generate,
            &crate::chapters::NewChapter {
                name: "Test Chapter".to_string(),
                color: None,
                course_id: course,
                chapter_number: 1,
                front_page_id: None,
                opens_at: None,
                deadline: None,
                course_module_id: Some(course_module.id),
                unlock_points_percentage_override: None,
                completion_points_percentage_override: None,
            },
        )
        .await
        .unwrap();

        let status = get_or_init_status(tx.as_mut(), user, chapter, None, None)
            .await
            .unwrap();
        assert_eq!(status, None);
    }

    #[tokio::test]
    async fn unlock_chapter_creates_unlocked_status() {
        insert_data!(:tx, :user, :org, course: course, instance: _instance, :course_module);
        let chapter = crate::chapters::insert(
            tx.as_mut(),
            PKeyPolicy::Generate,
            &crate::chapters::NewChapter {
                name: "Test Chapter".to_string(),
                color: None,
                course_id: course,
                chapter_number: 1,
                front_page_id: None,
                opens_at: None,
                deadline: None,
                course_module_id: Some(course_module.id),
                unlock_points_percentage_override: None,
                completion_points_percentage_override: None,
            },
        )
        .await
        .unwrap();

        let status = unlock_chapter(tx.as_mut(), user, chapter, course)
            .await
            .unwrap();
        assert_eq!(status.status, ChapterLockingStatus::Unlocked);
        assert_eq!(status.user_id, user);
        assert_eq!(status.chapter_id, chapter);

        let retrieved_status = get_or_init_status(tx.as_mut(), user, chapter, Some(course), None)
            .await
            .unwrap();
        assert_eq!(retrieved_status, Some(ChapterLockingStatus::Unlocked));
    }

    #[tokio::test]
    async fn complete_and_lock_chapter_creates_completed_status() {
        insert_data!(:tx, :user, :org, course: course, instance: _instance, :course_module);
        let chapter = crate::chapters::insert(
            tx.as_mut(),
            PKeyPolicy::Generate,
            &crate::chapters::NewChapter {
                name: "Test Chapter".to_string(),
                color: None,
                course_id: course,
                chapter_number: 1,
                front_page_id: None,
                opens_at: None,
                deadline: None,
                course_module_id: Some(course_module.id),
                unlock_points_percentage_override: None,
                completion_points_percentage_override: None,
            },
        )
        .await
        .unwrap();

        let status = complete_and_lock_chapter(tx.as_mut(), user, chapter, course)
            .await
            .unwrap();
        assert_eq!(status.status, ChapterLockingStatus::CompletedAndLocked);
        assert_eq!(status.user_id, user);
        assert_eq!(status.chapter_id, chapter);

        let retrieved_status = get_or_init_status(tx.as_mut(), user, chapter, Some(course), None)
            .await
            .unwrap();
        assert_eq!(
            retrieved_status,
            Some(ChapterLockingStatus::CompletedAndLocked)
        );
    }

    #[tokio::test]
    async fn unlock_then_complete_chapter_updates_status() {
        insert_data!(:tx, :user, :org, course: course, instance: _instance, :course_module);
        let app_config = init_app_conf().expect("Application Configuration initialization failed");
        let chapter = crate::chapters::insert(
            tx.as_mut(),
            PKeyPolicy::Generate,
            &crate::chapters::NewChapter {
                name: "Test Chapter".to_string(),
                color: None,
                course_id: course,
                chapter_number: 1,
                front_page_id: None,
                opens_at: None,
                deadline: None,
                course_module_id: Some(course_module.id),
                unlock_points_percentage_override: None,
                completion_points_percentage_override: None,
            },
        )
        .await
        .unwrap();

        let existing_course = crate::courses::get_course(tx.as_mut(), course)
            .await
            .unwrap();
        crate::courses::update_course(
            tx.as_mut(),
            &app_config,
            course,
            crate::courses::CourseUpdate {
                flagged_answers_threshold: existing_course.flagged_answers_threshold.unwrap_or(1),
                chapter_locking_enabled: true,
                ..crate::courses::CourseUpdate::from(&existing_course)
            },
            user,
            false,
        )
        .await
        .unwrap();

        unlock_chapter(tx.as_mut(), user, chapter, course)
            .await
            .unwrap();
        let status = get_or_init_status(tx.as_mut(), user, chapter, Some(course), None)
            .await
            .unwrap();
        assert_eq!(status, Some(ChapterLockingStatus::Unlocked));

        complete_and_lock_chapter(tx.as_mut(), user, chapter, course)
            .await
            .unwrap();
        let status = get_or_init_status(tx.as_mut(), user, chapter, Some(course), None)
            .await
            .unwrap();
        assert_eq!(status, Some(ChapterLockingStatus::CompletedAndLocked));
    }

    #[tokio::test]
    async fn get_or_init_all_for_course_returns_all_statuses() {
        insert_data!(:tx, :user, :org, course: course);
        // Use the base module (order_number == 0) so that the unlocking logic,
        // which operates on the base module, affects these chapters.
        let all_modules = crate::course_modules::get_by_course_id(tx.as_mut(), course)
            .await
            .unwrap();
        let base_module = all_modules
            .into_iter()
            .find(|m| m.order_number == 0)
            .unwrap();

        let chapter1 = crate::chapters::insert(
            tx.as_mut(),
            PKeyPolicy::Generate,
            &crate::chapters::NewChapter {
                name: "Chapter 1".to_string(),
                color: None,
                course_id: course,
                chapter_number: 1,
                front_page_id: None,
                opens_at: None,
                deadline: None,
                course_module_id: Some(base_module.id),
                unlock_points_percentage_override: None,
                completion_points_percentage_override: None,
            },
        )
        .await
        .unwrap();
        let chapter2 = crate::chapters::insert(
            tx.as_mut(),
            PKeyPolicy::Generate,
            &crate::chapters::NewChapter {
                name: "Chapter 2".to_string(),
                color: None,
                course_id: course,
                chapter_number: 2,
                front_page_id: None,
                opens_at: None,
                deadline: None,
                course_module_id: Some(base_module.id),
                unlock_points_percentage_override: None,
                completion_points_percentage_override: None,
            },
        )
        .await
        .unwrap();

        unlock_chapter(tx.as_mut(), user, chapter1, course)
            .await
            .unwrap();
        complete_and_lock_chapter(tx.as_mut(), user, chapter2, course)
            .await
            .unwrap();

        let course_row = crate::courses::get_course(tx.as_mut(), course)
            .await
            .unwrap();
        let statuses = get_or_init_all_for_course(tx.as_mut(), user, &course_row)
            .await
            .unwrap();
        assert_eq!(statuses.len(), 2);
        assert!(
            statuses
                .iter()
                .any(|s| s.chapter_id == chapter1 && s.status == ChapterLockingStatus::Unlocked)
        );
        assert!(
            statuses.iter().any(|s| s.chapter_id == chapter2
                && s.status == ChapterLockingStatus::CompletedAndLocked)
        );
    }

    #[tokio::test]
    async fn get_or_init_all_for_course_unlocks_first_chapter_when_all_not_unlocked_yet() {
        insert_data!(:tx, :user, :org, course: course);
        let app_config = init_app_conf().expect("Application Configuration initialization failed");

        let all_modules = crate::course_modules::get_by_course_id(tx.as_mut(), course)
            .await
            .unwrap();
        let base_module = all_modules
            .into_iter()
            .find(|m| m.order_number == 0)
            .unwrap();

        let chapter1 = crate::chapters::insert(
            tx.as_mut(),
            PKeyPolicy::Generate,
            &crate::chapters::NewChapter {
                name: "Chapter 1".to_string(),
                color: None,
                course_id: course,
                chapter_number: 1,
                front_page_id: None,
                opens_at: None,
                deadline: None,
                course_module_id: Some(base_module.id),
                unlock_points_percentage_override: None,
                completion_points_percentage_override: None,
            },
        )
        .await
        .unwrap();

        // insert a second chapter to ensure only the first is auto-unlocked
        let chapter2 = crate::chapters::insert(
            tx.as_mut(),
            PKeyPolicy::Generate,
            &crate::chapters::NewChapter {
                name: "Chapter 2".to_string(),
                color: None,
                course_id: course,
                chapter_number: 2,
                front_page_id: None,
                opens_at: None,
                deadline: None,
                course_module_id: Some(base_module.id),
                unlock_points_percentage_override: None,
                completion_points_percentage_override: None,
            },
        )
        .await
        .unwrap();

        // Enable chapter locking for the course
        let existing_course = crate::courses::get_course(tx.as_mut(), course)
            .await
            .unwrap();

        crate::courses::update_course(
            tx.as_mut(),
            &app_config,
            course,
            crate::courses::CourseUpdate {
                flagged_answers_threshold: existing_course.flagged_answers_threshold.unwrap_or(1),
                chapter_locking_enabled: true,
                ..crate::courses::CourseUpdate::from(&existing_course)
            },
            user,
            false,
        )
        .await
        .unwrap();

        // Ensure we start from a state where all chapters are not_unlocked_yet
        let _ = ensure_not_unlocked_yet_status(tx.as_mut(), user, chapter1, course)
            .await
            .unwrap();
        let _ = ensure_not_unlocked_yet_status(tx.as_mut(), user, chapter2, course)
            .await
            .unwrap();

        let course_row = crate::courses::get_course(tx.as_mut(), course)
            .await
            .unwrap();
        let statuses = get_or_init_all_for_course(tx.as_mut(), user, &course_row)
            .await
            .unwrap();

        assert!(!statuses.is_empty());
        assert!(
            statuses
                .iter()
                .any(|s| s.chapter_id == chapter1 && s.status == ChapterLockingStatus::Unlocked)
        );
    }

    #[tokio::test]
    async fn get_or_derive_all_for_course_matches_initializing_without_storing() {
        insert_data!(:tx, :user, :org, course: course);
        let base_module = crate::course_modules::get_by_course_id(tx.as_mut(), course)
            .await
            .unwrap()
            .into_iter()
            .find(|m| m.order_number == 0)
            .unwrap();
        let mut chapters = vec![];
        for chapter_number in [1, 2] {
            let chapter = crate::chapters::insert(
                tx.as_mut(),
                PKeyPolicy::Generate,
                &crate::chapters::NewChapter {
                    name: format!("Chapter {chapter_number}"),
                    color: None,
                    course_id: course,
                    chapter_number,
                    front_page_id: None,
                    opens_at: None,
                    deadline: None,
                    course_module_id: Some(base_module.id),
                    unlock_points_percentage_override: None,
                    completion_points_percentage_override: None,
                },
            )
            .await
            .unwrap();
            chapters.push(chapter);
        }
        set_course_chapter_locking_enabled(tx.as_mut(), course, true).await;

        let course_row = crate::courses::get_course(tx.as_mut(), course)
            .await
            .unwrap();
        let derived = get_or_derive_all_for_course(tx.as_mut(), user, &course_row)
            .await
            .unwrap();
        assert!(
            get_all_for_user_and_course(tx.as_mut(), user, course)
                .await
                .unwrap()
                .is_empty()
        );
        let initialized: HashMap<Uuid, ChapterLockingStatus> =
            get_or_init_all_for_course(tx.as_mut(), user, &course_row)
                .await
                .unwrap()
                .into_iter()
                .map(|s| (s.chapter_id, s.status))
                .collect();
        assert_eq!(derived, initialized);
        assert_eq!(derived.len(), chapters.len());
        assert_eq!(
            derived.get(&chapters[0]),
            Some(&ChapterLockingStatus::Unlocked)
        );
    }

    #[tokio::test]
    async fn get_all_for_course_returns_existing_statuses_without_initializing_missing_rows() {
        insert_data!(
            :tx,
            :user,
            :org,
            course: course,
            instance: _instance,
            :course_module
        );
        set_course_chapter_locking_enabled(tx.as_mut(), course, true).await;
        let user_2 = crate::users::insert(
            tx.as_mut(),
            PKeyPolicy::Generate,
            &format!("{}@example.com", Uuid::new_v4()),
            None,
            None,
        )
        .await
        .unwrap();
        let chapter = crate::chapters::insert(
            tx.as_mut(),
            PKeyPolicy::Generate,
            &crate::chapters::NewChapter {
                name: "Chapter 1".to_string(),
                color: None,
                course_id: course,
                chapter_number: 1,
                front_page_id: None,
                opens_at: None,
                deadline: None,
                course_module_id: Some(course_module.id),
                unlock_points_percentage_override: None,
                completion_points_percentage_override: None,
            },
        )
        .await
        .unwrap();

        unlock_chapter(tx.as_mut(), user, chapter, course)
            .await
            .unwrap();

        let course = crate::courses::get_course(tx.as_mut(), course)
            .await
            .unwrap();
        let statuses = get_all_for_course(tx.as_mut(), &course).await.unwrap();

        assert_eq!(statuses.len(), 1);
        assert_eq!(statuses[0].user_id, user);
        assert_eq!(statuses[0].chapter_id, chapter);
        assert_eq!(statuses[0].status, ChapterLockingStatus::Unlocked);
        assert!(statuses.iter().all(|status| status.user_id != user_2));
    }

    #[tokio::test]
    async fn unlock_chapters_for_user_only_updates_selected_chapters() {
        insert_data!(:tx, :user, :org, course: course);
        set_course_chapter_locking_enabled(tx.as_mut(), course, true).await;

        let all_modules = crate::course_modules::get_by_course_id(tx.as_mut(), course)
            .await
            .unwrap();
        let base_module = all_modules
            .into_iter()
            .find(|m| m.order_number == 0)
            .unwrap();

        let chapter1 = crate::chapters::insert(
            tx.as_mut(),
            PKeyPolicy::Generate,
            &crate::chapters::NewChapter {
                name: "Chapter 1".to_string(),
                color: None,
                course_id: course,
                chapter_number: 1,
                front_page_id: None,
                opens_at: None,
                deadline: None,
                course_module_id: Some(base_module.id),
                unlock_points_percentage_override: None,
                completion_points_percentage_override: None,
            },
        )
        .await
        .unwrap();
        let chapter2 = crate::chapters::insert(
            tx.as_mut(),
            PKeyPolicy::Generate,
            &crate::chapters::NewChapter {
                name: "Chapter 2".to_string(),
                color: None,
                course_id: course,
                chapter_number: 2,
                front_page_id: None,
                opens_at: None,
                deadline: None,
                course_module_id: Some(base_module.id),
                unlock_points_percentage_override: None,
                completion_points_percentage_override: None,
            },
        )
        .await
        .unwrap();

        complete_and_lock_chapter(tx.as_mut(), user, chapter1, course)
            .await
            .unwrap();
        complete_and_lock_chapter(tx.as_mut(), user, chapter2, course)
            .await
            .unwrap();

        unlock_chapters_for_user(tx.as_mut(), user, course, &[chapter1])
            .await
            .unwrap();

        let chapter1_status = get_or_init_status(tx.as_mut(), user, chapter1, Some(course), None)
            .await
            .unwrap();
        let chapter2_status = get_or_init_status(tx.as_mut(), user, chapter2, Some(course), None)
            .await
            .unwrap();

        assert_eq!(chapter1_status, Some(ChapterLockingStatus::Unlocked));
        assert_eq!(
            chapter2_status,
            Some(ChapterLockingStatus::CompletedAndLocked)
        );
    }

    #[tokio::test]
    async fn unlock_chapters_for_user_does_not_unlock_not_unlocked_yet_statuses() {
        insert_data!(:tx, :user, :org, course: course);
        set_course_chapter_locking_enabled(tx.as_mut(), course, true).await;

        let all_modules = crate::course_modules::get_by_course_id(tx.as_mut(), course)
            .await
            .unwrap();
        let base_module = all_modules
            .into_iter()
            .find(|m| m.order_number == 0)
            .unwrap();

        let chapter1 = crate::chapters::insert(
            tx.as_mut(),
            PKeyPolicy::Generate,
            &crate::chapters::NewChapter {
                name: "Chapter 1".to_string(),
                color: None,
                course_id: course,
                chapter_number: 1,
                front_page_id: None,
                opens_at: None,
                deadline: None,
                course_module_id: Some(base_module.id),
                unlock_points_percentage_override: None,
                completion_points_percentage_override: None,
            },
        )
        .await
        .unwrap();
        let chapter2 = crate::chapters::insert(
            tx.as_mut(),
            PKeyPolicy::Generate,
            &crate::chapters::NewChapter {
                name: "Chapter 2".to_string(),
                color: None,
                course_id: course,
                chapter_number: 2,
                front_page_id: None,
                opens_at: None,
                deadline: None,
                course_module_id: Some(base_module.id),
                unlock_points_percentage_override: None,
                completion_points_percentage_override: None,
            },
        )
        .await
        .unwrap();

        complete_and_lock_chapter(tx.as_mut(), user, chapter1, course)
            .await
            .unwrap();
        ensure_not_unlocked_yet_status(tx.as_mut(), user, chapter2, course)
            .await
            .unwrap();

        unlock_chapters_for_user(tx.as_mut(), user, course, &[chapter1, chapter2])
            .await
            .unwrap();

        let chapter1_status = get_or_init_status(tx.as_mut(), user, chapter1, Some(course), None)
            .await
            .unwrap();
        let chapter2_status = get_or_init_status(tx.as_mut(), user, chapter2, Some(course), None)
            .await
            .unwrap();

        assert_eq!(chapter1_status, Some(ChapterLockingStatus::Unlocked));
        assert_eq!(chapter2_status, Some(ChapterLockingStatus::NotUnlockedYet));
    }

    #[tokio::test]
    async fn unlock_chapters_for_user_soft_deletes_rows_when_locking_is_disabled() {
        insert_data!(:tx, :user, :org, course: course);
        set_course_chapter_locking_enabled(tx.as_mut(), course, true).await;

        let all_modules = crate::course_modules::get_by_course_id(tx.as_mut(), course)
            .await
            .unwrap();
        let base_module = all_modules
            .into_iter()
            .find(|m| m.order_number == 0)
            .unwrap();

        let chapter1 = crate::chapters::insert(
            tx.as_mut(),
            PKeyPolicy::Generate,
            &crate::chapters::NewChapter {
                name: "Chapter 1".to_string(),
                color: None,
                course_id: course,
                chapter_number: 1,
                front_page_id: None,
                opens_at: None,
                deadline: None,
                course_module_id: Some(base_module.id),
                unlock_points_percentage_override: None,
                completion_points_percentage_override: None,
            },
        )
        .await
        .unwrap();
        let chapter2 = crate::chapters::insert(
            tx.as_mut(),
            PKeyPolicy::Generate,
            &crate::chapters::NewChapter {
                name: "Chapter 2".to_string(),
                color: None,
                course_id: course,
                chapter_number: 2,
                front_page_id: None,
                opens_at: None,
                deadline: None,
                course_module_id: Some(base_module.id),
                unlock_points_percentage_override: None,
                completion_points_percentage_override: None,
            },
        )
        .await
        .unwrap();

        complete_and_lock_chapter(tx.as_mut(), user, chapter1, course)
            .await
            .unwrap();
        complete_and_lock_chapter(tx.as_mut(), user, chapter2, course)
            .await
            .unwrap();

        set_course_chapter_locking_enabled(tx.as_mut(), course, false).await;

        unlock_chapters_for_user(tx.as_mut(), user, course, &[chapter1])
            .await
            .unwrap();

        set_course_chapter_locking_enabled(tx.as_mut(), course, true).await;
        let enabled_course = crate::courses::get_course(tx.as_mut(), course)
            .await
            .unwrap();
        let statuses = get_for_user_and_course(tx.as_mut(), user, &enabled_course)
            .await
            .unwrap();

        assert_eq!(statuses.len(), 1);
        assert_eq!(statuses[0].chapter_id, chapter2);
        assert_eq!(statuses[0].status, ChapterLockingStatus::CompletedAndLocked);
    }
}
