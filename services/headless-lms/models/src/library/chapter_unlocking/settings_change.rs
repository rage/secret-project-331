use std::collections::HashMap;

use super::{
    ChapterOpeningOrder, UnlockValidationInput, opening::open_chapters_by_points_for_course,
    settings_open_by_points,
};
use crate::{
    courses::{self, ChapterUnlockRule},
    exercises::ExerciseUnlockFacts,
    library::agent_changesets::course_state::CourseState,
    prelude::*,
};

/// What decides when a course's chapters open: whether and how chapters lock, and each chapter's
/// place, points and requirement.
#[derive(Debug, Clone, PartialEq)]
pub struct ChapterUnlockSettings {
    chapter_locking_enabled: bool,
    chapter_unlock_rule: ChapterUnlockRule,
    order: ChapterOpeningOrder,
}

impl ChapterUnlockSettings {
    /// Reads the course's saved unlock settings.
    pub async fn load(conn: &mut PgConnection, course_id: Uuid) -> ModelResult<Self> {
        let course = courses::get_course(conn, course_id).await?;
        Ok(Self {
            chapter_locking_enabled: course.chapter_locking_enabled,
            chapter_unlock_rule: course.chapter_unlock_rule,
            order: ChapterOpeningOrder::load(conn, course_id).await?,
        })
    }

    /// The settings of `state`, which may be unsaved, such as an agent's staged changes; see
    /// [`ChapterOpeningOrder::of_state`] for `exercises`.
    pub fn of_state(state: &CourseState, exercises: &HashMap<Uuid, ExerciseUnlockFacts>) -> Self {
        Self {
            chapter_locking_enabled: state.settings.chapter_locking_enabled,
            chapter_unlock_rule: state.settings.chapter_unlock_rule,
            order: ChapterOpeningOrder::of_state(state, exercises),
        }
    }

    fn opens_by_points(&self) -> bool {
        settings_open_by_points(self.chapter_locking_enabled, self.chapter_unlock_rule)
    }

    /// Whether going from `before` to these settings can open chapters for students who have
    /// already earned their points: starting to open by points, removing, moving or reordering
    /// chapters, or a chapter needing fewer points. Added chapters have no stored statuses to open.
    pub(super) fn may_open_more_than(&self, before: &Self) -> bool {
        if !self.opens_by_points() {
            return false;
        }
        if !before.opens_by_points() || self.order.chapters_moved_or_removed_since(&before.order) {
            return true;
        }
        self.order.chapters().any(|now| {
            before
                .order
                .chapter(now.id)
                .is_some_and(|was| now.needs_fewer_points_than(was))
        })
    }
}

/// Runs `save`, a write that may change when the course's chapters open, and then, if it changed
/// [`ChapterUnlockSettings`], refuses settings students could not reach (see
/// [`UnlockValidationInput::validate`]) and opens the chapters the change opens for students with
/// enough points.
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
    let before = ChapterUnlockSettings::load(conn, course_id).await?;
    let saved = save(&mut *conn).await?;
    let after = ChapterUnlockSettings::load(conn, course_id).await?;
    if after != before {
        UnlockValidationInput::load(conn, course_id)
            .await?
            .validate()
            .map_err(ModelError::from)?;
        if after.may_open_more_than(&before) {
            open_chapters_by_points_for_course(conn, course_id).await?;
        }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        courses::ChapterUnlockRule::{LockPrevious, PointsInPrevious},
        library::chapter_unlocking::{
            UnlockRequirement::{self, Percentage, Unset},
            order::TestChapter,
        },
    };

    fn settings(
        rule: ChapterUnlockRule,
        chapters: &[(u128, i64, UnlockRequirement)],
    ) -> ChapterUnlockSettings {
        let chapters: Vec<TestChapter> = chapters
            .iter()
            .map(|(id, score_maximum, requirement)| TestChapter {
                id: Uuid::from_u128(*id),
                has_exercises: *score_maximum > 0,
                score_maximum: *score_maximum,
                requirement: *requirement,
            })
            .collect();
        ChapterUnlockSettings {
            chapter_locking_enabled: true,
            chapter_unlock_rule: rule,
            order: ChapterOpeningOrder::for_tests(&chapters, &[]),
        }
    }

    #[test]
    fn may_open_more_than() {
        let before = settings(
            PointsInPrevious,
            &[(1, 10, Percentage(50)), (2, 10, Percentage(50))],
        );
        let cases = [
            (
                "unchanged",
                settings(
                    PointsInPrevious,
                    &[(1, 10, Percentage(50)), (2, 10, Percentage(50))],
                ),
                false,
            ),
            (
                "raised",
                settings(
                    PointsInPrevious,
                    &[(1, 10, Percentage(60)), (2, 10, Percentage(50))],
                ),
                false,
            ),
            (
                "more points",
                settings(
                    PointsInPrevious,
                    &[(1, 20, Percentage(50)), (2, 10, Percentage(50))],
                ),
                false,
            ),
            (
                "added",
                settings(
                    PointsInPrevious,
                    &[
                        (1, 10, Percentage(50)),
                        (2, 10, Percentage(50)),
                        (3, 10, Unset),
                    ],
                ),
                false,
            ),
            (
                "lowered",
                settings(
                    PointsInPrevious,
                    &[(1, 10, Percentage(40)), (2, 10, Percentage(50))],
                ),
                true,
            ),
            (
                "removed requirement",
                settings(PointsInPrevious, &[(1, 10, Unset), (2, 10, Percentage(50))]),
                true,
            ),
            (
                "fewer points",
                settings(
                    PointsInPrevious,
                    &[(1, 5, Percentage(50)), (2, 10, Percentage(50))],
                ),
                true,
            ),
            (
                "removed chapter",
                settings(PointsInPrevious, &[(2, 10, Percentage(50))]),
                true,
            ),
            (
                "reordered",
                settings(
                    PointsInPrevious,
                    &[(2, 10, Percentage(50)), (1, 10, Percentage(50))],
                ),
                true,
            ),
            (
                "lock previous",
                settings(LockPrevious, &[(1, 10, Unset), (2, 10, Unset)]),
                false,
            ),
        ];
        for (case, after, expected) in cases {
            assert_eq!(after.may_open_more_than(&before), expected, "{case}");
        }
        let from_lock_previous = settings(LockPrevious, &[(1, 10, Percentage(50))]);
        assert!(
            settings(PointsInPrevious, &[(1, 10, Percentage(50))])
                .may_open_more_than(&from_lock_previous)
        );
    }
}
