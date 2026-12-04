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
/// status, or a `not_unlocked_yet` one of a user with nothing open in the course yet, is settled as
/// [`get_or_init_all_for_course`] settles it, so a user whose chapter locking never started gets the
/// starting chapters and what their points open.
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
        && (row.status != ChapterLockingStatus::NotUnlockedYet
            || row.locked_by_teacher
            || !can_start_chapter_locking(conn, user_id, course_id).await?)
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

/// Whether settling would open a chapter for a user with stored statuses: only while they have no
/// chapter open or done, and only through a starting chapter no teacher closed. Once they have
/// one, settling opens nothing that grading and setting changes have not already opened.
pub(crate) async fn can_start_chapter_locking(
    conn: &mut PgConnection,
    user_id: Uuid,
    course_id: Uuid,
) -> ModelResult<bool> {
    let stored = get_all_for_user_and_course(conn, user_id, course_id).await?;
    if stored
        .iter()
        .any(|s| s.status != ChapterLockingStatus::NotUnlockedYet)
    {
        return Ok(false);
    }
    let closed_by_teacher: Vec<Uuid> = stored
        .iter()
        .filter(|s| s.locked_by_teacher)
        .map(|s| s.chapter_id)
        .collect();
    Ok(crate::chapters::first_chapters_to_unlock(conn, course_id)
        .await?
        .iter()
        .any(|chapter_id| !closed_by_teacher.contains(chapter_id)))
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

pub async fn is_chapter_accessible(
    conn: &mut PgConnection,
    user_id: Uuid,
    chapter_id: Uuid,
    course_id: Uuid,
) -> ModelResult<bool> {
    use crate::courses;

    let course = courses::get_course(conn, course_id).await?;

    if !course.chapter_locking_enabled {
        return Ok(true);
    }

    let status = get_or_init_status(
        conn,
        user_id,
        chapter_id,
        Some(course_id),
        Some(course.chapter_locking_enabled),
    )
    .await?;
    match status {
        None => Ok(false),
        Some(ChapterLockingStatus::Unlocked) => Ok(true),
        Some(ChapterLockingStatus::CompletedAndLocked) => Ok(true),
        Some(ChapterLockingStatus::NotUnlockedYet) => Ok(false),
    }
}

pub async fn is_chapter_exercises_locked(
    conn: &mut PgConnection,
    user_id: Uuid,
    chapter_id: Uuid,
    course_id: Uuid,
) -> ModelResult<bool> {
    use crate::courses;

    let course = courses::get_course(conn, course_id).await?;

    if !course.chapter_locking_enabled {
        return Ok(false);
    }

    let status = get_or_init_status(
        conn,
        user_id,
        chapter_id,
        Some(course_id),
        Some(course.chapter_locking_enabled),
    )
    .await?;

    match status {
        None => Ok(true),
        Some(ChapterLockingStatus::Unlocked) => Ok(false),
        Some(ChapterLockingStatus::CompletedAndLocked) => Ok(true),
        Some(ChapterLockingStatus::NotUnlockedYet) => Ok(true),
    }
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

/// Sets the status as a teacher's decision: a closed status marks the chapter as closed by the
/// teacher, which automatic unlocking leaves alone, and `unlocked` lifts that mark. In a course
/// that opens chapters by points, also opens the chapters the user's points now open.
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
        status != ChapterLockingStatus::Unlocked,
    )
    .fetch_optional(&mut *conn)
    .await?;
    let res = res.ok_or_else(missing_model_error(
        ModelErrorType::NotFound,
        "Failed to set chapter status",
    ))?;
    let course = crate::courses::get_course(conn, course_id).await?;
    crate::library::chapter_unlocking::open_chapters_by_points_if_met(conn, &course, user_id)
        .await?;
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

pub async fn get_or_init_all_for_course(
    conn: &mut PgConnection,
    user_id: Uuid,
    course_id: Uuid,
) -> ModelResult<Vec<UserChapterLockingStatus>> {
    let course = crate::courses::get_course(conn, course_id).await?;
    settle_for_user(conn, &course, user_id).await?;
    get_all_for_user_and_course(conn, user_id, course_id).await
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
    const NOT_UNLOCKED_YET: Self = Self {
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
/// `not_unlocked_yet`, a user with nothing past that gets the starting chapters unlocked, and in
/// `points_in_previous` the chapters the user's points open read as `unlocked`. For read paths on
/// a course with chapter locking on; [`get_or_derive_all_with_locks_for_course`] adds why each
/// closed chapter is closed.
pub async fn get_or_derive_all_for_course(
    conn: &mut PgConnection,
    user_id: Uuid,
    course: &crate::courses::Course,
) -> ModelResult<HashMap<Uuid, ChapterLockingStatus>> {
    Ok(derive_states(conn, user_id, course)
        .await?
        .states
        .into_iter()
        .map(|(chapter_id, state)| (chapter_id, state.status))
        .collect())
}

/// What [`derive_states`] read, kept so callers needn't read it again.
struct DerivedStates {
    states: HashMap<Uuid, ChapterLockState>,
    chapters: Vec<crate::chapters::DatabaseChapter>,
    /// Loaded only when deriving needed it.
    order: Option<crate::library::chapter_unlocking::ChapterOpeningOrder>,
}

async fn derive_states(
    conn: &mut PgConnection,
    user_id: Uuid,
    course: &crate::courses::Course,
) -> ModelResult<DerivedStates> {
    let mut states: HashMap<Uuid, ChapterLockState> =
        get_all_for_user_and_course(conn, user_id, course.id)
            .await?
            .iter()
            .map(|s| (s.chapter_id, ChapterLockState::from(s)))
            .collect();
    let chapters = crate::chapters::get_course_chapters(conn, course.id).await?;
    for chapter in &chapters {
        states
            .entry(chapter.id)
            .or_insert(ChapterLockState::NOT_UNLOCKED_YET);
    }
    let mut order = None;
    if !states.is_empty()
        && states
            .values()
            .all(|s| s.status == ChapterLockingStatus::NotUnlockedYet)
    {
        let loaded = order.insert(
            crate::library::chapter_unlocking::ChapterOpeningOrder::load(conn, course.id).await?,
        );
        for chapter_id in loaded.first_chapters(course.chapter_unlock_rule) {
            if let Some(state) = states.get_mut(&chapter_id)
                && state.can_be_opened_automatically()
            {
                state.status = ChapterLockingStatus::Unlocked;
            }
        }
    }
    for chapter_id in crate::library::chapter_unlocking::chapters_to_open_by_points(
        conn,
        course,
        user_id,
        &states,
        order.as_ref(),
    )
    .await?
    {
        if let Some(state) = states.get_mut(&chapter_id) {
            state.status = ChapterLockingStatus::Unlocked;
        }
    }
    Ok(DerivedStates {
        states,
        chapters,
        order,
    })
}

/// Why a user cannot submit to a chapter's exercises.
#[derive(Debug, Clone, PartialEq)]
pub enum ChapterLock {
    /// A teacher closed the chapter for the user, whatever its status.
    ClosedByTeacher,
    /// The user completed the chapter and locked it.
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
    let DerivedStates {
        states,
        chapters,
        order,
    } = derive_states(conn, user_id, course).await?;
    let waits_for_previous = states
        .values()
        .any(|s| s.status == ChapterLockingStatus::NotUnlockedYet && !s.locked_by_teacher);
    let mut preceding_chapters = HashMap::new();
    let mut standings = HashMap::new();
    if waits_for_previous {
        let order = match order {
            Some(order) => order,
            None => {
                crate::library::chapter_unlocking::ChapterOpeningOrder::load(conn, course.id)
                    .await?
            }
        };
        preceding_chapters = order.gating_chapters(course.chapter_unlock_rule);
        if course.chapter_unlock_rule == crate::courses::ChapterUnlockRule::PointsInPrevious {
            standings = crate::user_exercise_states::get_user_chapter_standings(
                conn,
                &[course.id],
                &[user_id],
                None,
            )
            .await?
            .into_iter()
            .map(|s| (s.chapter_id, s))
            .collect();
        }
    }
    let chapters_by_id: HashMap<Uuid, &crate::chapters::DatabaseChapter> =
        chapters.iter().map(|c| (c.id, c)).collect();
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

/// The statuses stored for the user in the course.
pub(crate) async fn get_all_for_user_and_course(
    conn: &mut PgConnection,
    user_id: Uuid,
    course_id: Uuid,
) -> ModelResult<Vec<UserChapterLockingStatus>> {
    let statuses = sqlx::query_as!(
        UserChapterLockingStatus,
        r#"
SELECT *
FROM user_chapter_locking_statuses
WHERE user_id = $1
  AND course_id = $2
  AND deleted_at IS NULL
        "#,
        user_id,
        course_id
    )
    .fetch_all(&mut *conn)
    .await?;
    Ok(statuses)
}

/// The stored statuses of the given users in the course.
pub(crate) async fn get_all_for_users_and_course(
    conn: &mut PgConnection,
    course_id: Uuid,
    user_ids: &[Uuid],
) -> ModelResult<Vec<UserChapterLockingStatus>> {
    let statuses = sqlx::query_as!(
        UserChapterLockingStatus,
        r#"
SELECT *
FROM user_chapter_locking_statuses
WHERE user_id = ANY($1)
  AND course_id = $2
  AND deleted_at IS NULL
        "#,
        user_ids,
        course_id
    )
    .fetch_all(&mut *conn)
    .await?;
    Ok(statuses)
}

/// The users with a stored `not_unlocked_yet` status in the course that no teacher closed.
pub(crate) async fn get_user_ids_with_chapters_to_open(
    conn: &mut PgConnection,
    course_id: Uuid,
) -> ModelResult<Vec<Uuid>> {
    let user_ids = sqlx::query_scalar!(
        r#"
SELECT DISTINCT user_id
FROM user_chapter_locking_statuses
WHERE course_id = $1
  AND status = 'not_unlocked_yet'
  AND NOT locked_by_teacher
  AND deleted_at IS NULL
        "#,
        course_id
    )
    .fetch_all(&mut *conn)
    .await?;
    Ok(user_ids)
}

/// Starts chapter locking in the course for the users: every chapter without a status gets
/// `not_unlocked_yet`, and users whose chapters are all `not_unlocked_yet` get the starting
/// chapters unlocked. For courses with chapter locking on.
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
    let starting_users = sqlx::query_scalar!(
        r#"
SELECT user_id
FROM user_chapter_locking_statuses
WHERE course_id = $1
  AND user_id = ANY($2)
  AND deleted_at IS NULL
GROUP BY user_id
HAVING bool_and(status = 'not_unlocked_yet')
        "#,
        course_id,
        user_ids
    )
    .fetch_all(&mut *conn)
    .await?;
    if starting_users.is_empty() {
        return Ok(());
    }
    let chapters = crate::chapters::first_chapters_to_unlock(conn, course_id).await?;
    sqlx::query!(
        r#"
INSERT INTO user_chapter_locking_statuses (user_id, chapter_id, course_id, status, deleted_at)
SELECT u.user_id,
  ch.chapter_id,
  $3,
  'unlocked'::chapter_locking_status,
  NULL::timestamptz
FROM UNNEST($1::uuid []) AS u(user_id)
  CROSS JOIN UNNEST($2::uuid []) AS ch(chapter_id)
ON CONFLICT ON CONSTRAINT idx_user_chapter_locking_statuses_user_chapter_active DO
UPDATE
SET status = 'unlocked'::chapter_locking_status,
  deleted_at = NULL
WHERE NOT user_chapter_locking_statuses.locked_by_teacher
        "#,
        &starting_users,
        &chapters,
        course_id
    )
    .execute(conn)
    .await?;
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

        let statuses = get_or_init_all_for_course(tx.as_mut(), user, course)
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

        let statuses = get_or_init_all_for_course(tx.as_mut(), user, course)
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
            get_or_init_all_for_course(tx.as_mut(), user, course)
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
