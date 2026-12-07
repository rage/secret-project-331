use std::collections::HashMap;

use super::{ChapterOpeningOrder, UnlockValidationInput};
use crate::{
    courses::{self, ChapterUnlockRule},
    exercises::ExerciseUnlockFacts,
    library::agent_changesets::course_state::CourseState,
    prelude::*,
};

/// What decides when the chapters of a course with chapter locking on open: how chapters lock, and
/// each chapter's place, points and requirement.
#[derive(Debug, Clone, PartialEq)]
pub struct ChapterUnlockSettings {
    chapter_unlock_rule: ChapterUnlockRule,
    order: ChapterOpeningOrder,
}

impl ChapterUnlockSettings {
    /// Reads the course's saved unlock settings; `None` with chapter locking off, as nothing else
    /// in them matters then.
    async fn load_if_locking(
        conn: &mut PgConnection,
        course_id: Uuid,
    ) -> ModelResult<Option<Self>> {
        let course = courses::get_course(conn, course_id).await?;
        if !course.chapter_locking_enabled {
            return Ok(None);
        }
        Ok(Some(Self {
            chapter_unlock_rule: course.chapter_unlock_rule,
            order: ChapterOpeningOrder::load(conn, course_id).await?,
        }))
    }

    /// The settings of `state`, which may be unsaved, such as an agent's staged changes; see
    /// [`ChapterOpeningOrder::of_state`] for `exercises`. `None` with chapter locking off.
    pub fn of_state(
        state: &CourseState,
        exercises: &HashMap<Uuid, ExerciseUnlockFacts>,
    ) -> Option<Self> {
        state.settings.chapter_locking_enabled.then(|| Self {
            chapter_unlock_rule: state.settings.chapter_unlock_rule,
            order: ChapterOpeningOrder::of_state(state, exercises),
        })
    }
}

/// Runs `save`, a write that may change when the course's chapters open, and then, if it changed
/// [`ChapterUnlockSettings`], refuses settings students could not reach (see
/// [`UnlockValidationInput::validate`]). Opens nothing itself: each student's statuses settle on
/// their next read.
///
/// Run it inside the save's transaction so a refusal rolls the save back. Every write that changes
/// chapters, modules, the course's locking settings or exercises' points goes through it; don't
/// nest it, as an inner run would validate a half-written save.
pub async fn with_unlock_settings_change<T, E>(
    conn: &mut PgConnection,
    course_id: Uuid,
    save: impl AsyncFnOnce(&mut PgConnection) -> Result<T, E>,
) -> Result<T, E>
where
    E: From<ModelError>,
{
    let before = ChapterUnlockSettings::load_if_locking(conn, course_id).await?;
    let saved = save(&mut *conn).await?;
    let Some(after) = ChapterUnlockSettings::load_if_locking(conn, course_id).await? else {
        return Ok(saved);
    };
    if before.as_ref() != Some(&after) {
        UnlockValidationInput::load(conn, course_id)
            .await?
            .validate()
            .map_err(ModelError::from)?;
    }
    Ok(saved)
}

/// [`with_unlock_settings_change`] in a transaction of its own; without a course, only runs `save`.
pub async fn with_unlock_settings_change_in_tx<T>(
    conn: &mut PgConnection,
    course_id: Option<Uuid>,
    save: impl AsyncFnOnce(&mut PgConnection) -> ModelResult<T>,
) -> ModelResult<T> {
    let mut tx = conn.begin().await?;
    let saved = match course_id {
        Some(course_id) => with_unlock_settings_change(&mut tx, course_id, save).await?,
        None => save(&mut tx).await?,
    };
    tx.commit().await?;
    Ok(saved)
}
