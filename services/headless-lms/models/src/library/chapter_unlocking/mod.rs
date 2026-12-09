//! Opening chapters by points (`points_in_previous`), and the rules that keep a course's points
//! requirements for opening chapters reachable.

mod opening;
mod order;
mod refusal;
mod settings_change;
mod validation;

#[cfg(test)]
mod tests;

pub(crate) use opening::{chapters_opened_by_points, has_chapters_to_open};
pub use opening::{open_chapters_by_points_for_users, open_chapters_by_points_if_met};
pub use order::ChapterOpeningOrder;
pub use refusal::ChapterUnlockRefusal;
pub use settings_change::{
    ChapterUnlockSettings, with_unlock_settings_change, with_unlock_settings_change_in_tx,
};
pub use validation::{UnlockValidationInput, refuse_reviewed_exercises_in_points_chapters};

use std::collections::HashMap;

use crate::{
    courses::{ChapterUnlockRule, Course},
    exercises::ExerciseUnlockFacts,
    library::agent_changesets::course_state::CourseState,
    prelude::*,
};

/// Whether the course opens chapters by points.
pub fn opens_by_points(course: &Course) -> bool {
    settings_open_by_points(course.chapter_locking_enabled, course.chapter_unlock_rule)
}

fn settings_open_by_points(chapter_locking_enabled: bool, rule: ChapterUnlockRule) -> bool {
    chapter_locking_enabled && rule == ChapterUnlockRule::PointsInPrevious
}

/// [`ChapterOpeningOrder::gating_chapters`] of the course in `points_in_previous`; empty unless it
/// opens chapters by points.
pub async fn points_gating_chapters(
    conn: &mut PgConnection,
    course: &Course,
) -> ModelResult<HashMap<Uuid, Uuid>> {
    if !opens_by_points(course) {
        return Ok(HashMap::new());
    }
    Ok(ChapterOpeningOrder::load(conn, course.id)
        .await?
        .gating_chapters(ChapterUnlockRule::PointsInPrevious))
}

/// The exercises of each chapter of `state`, placed by the pages that hold their blocks. Exercises
/// missing from `exercises` are left out.
fn exercises_by_chapter<'a>(
    state: &CourseState,
    exercises: &'a HashMap<Uuid, ExerciseUnlockFacts>,
) -> HashMap<Uuid, Vec<(Uuid, &'a ExerciseUnlockFacts)>> {
    let mut by_chapter: HashMap<Uuid, Vec<(Uuid, &ExerciseUnlockFacts)>> = HashMap::new();
    for (exercise_id, page_id) in state.exercise_page_ids() {
        if let (Some(chapter_id), Some(facts)) = (
            state.page(page_id).and_then(|page| page.chapter_id),
            exercises.get(&exercise_id),
        ) {
            by_chapter
                .entry(chapter_id)
                .or_default()
                .push((exercise_id, facts));
        }
    }
    by_chapter
}

/// A chapter's points requirement for opening the chapters after it, or for marking it done:
/// the chapter's override, else its module's percentage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum UnlockRequirement {
    /// Neither the chapter nor its module sets one.
    Unset,
    /// The chapter's override of 0 waives its module's percentage.
    Waived,
    /// Percentage of the chapter's points, 1–100.
    Percentage(i32),
}

impl UnlockRequirement {
    pub fn resolve(chapter_override: Option<i32>, module_percentage: Option<i32>) -> Self {
        match chapter_override.or(module_percentage) {
            None => Self::Unset,
            Some(percentage) if percentage <= 0 => Self::Waived,
            Some(percentage) => Self::Percentage(percentage),
        }
    }

    /// The percentage of the chapter's points asked for; `None` when nothing is.
    pub fn percentage(self) -> Option<i32> {
        match self {
            Self::Percentage(percentage) => Some(percentage),
            Self::Unset | Self::Waived => None,
        }
    }
}

#[cfg(test)]
mod requirement_tests {
    use super::UnlockRequirement;

    #[test]
    fn override_wins_and_zero_waives() {
        assert_eq!(
            UnlockRequirement::resolve(None, None),
            UnlockRequirement::Unset
        );
        assert_eq!(
            UnlockRequirement::resolve(None, Some(50)),
            UnlockRequirement::Percentage(50)
        );
        assert_eq!(
            UnlockRequirement::resolve(Some(20), Some(50)),
            UnlockRequirement::Percentage(20)
        );
        assert_eq!(
            UnlockRequirement::resolve(Some(0), Some(50)),
            UnlockRequirement::Waived
        );
        assert_eq!(UnlockRequirement::Waived.percentage(), None);
    }
}
