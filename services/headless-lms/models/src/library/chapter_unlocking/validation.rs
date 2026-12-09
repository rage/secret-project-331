use std::collections::HashMap;

use super::{
    UnlockRequirement, exercises_by_chapter, refusal::ChapterUnlockRefusal, settings_open_by_points,
};
use crate::{
    courses::{self, ChapterUnlockConflict, ChapterUnlockRule},
    exercises::ExerciseUnlockFacts,
    library::agent_changesets::course_state::CourseState,
    prelude::*,
};

/// What decides whether students can reach a course's points requirements for opening chapters,
/// saved or staged. [`Self::validate`] applies the rules.
#[derive(Debug, Clone, PartialEq)]
pub struct UnlockValidationInput {
    pub chapter_locking_enabled: bool,
    pub rule: ChapterUnlockRule,
    /// In module order.
    pub modules: Vec<ModuleUnlockInput>,
}

/// A module's chapters, as [`UnlockValidationInput::validate`] sees them.
#[derive(Debug, Clone, PartialEq)]
pub struct ModuleUnlockInput {
    /// `None` for the default module.
    pub name: Option<String>,
    /// In chapter order.
    pub chapters: Vec<ChapterUnlockInput>,
}

/// A chapter's place, requirement and exercises, as [`UnlockValidationInput::validate`] sees them.
#[derive(Debug, Clone, PartialEq)]
pub struct ChapterUnlockInput {
    pub chapter_number: i32,
    pub name: String,
    pub requirement: UnlockRequirement,
    /// By exercise id.
    pub exercises: Vec<(Uuid, ExerciseUnlockFacts)>,
}

impl UnlockValidationInput {
    /// The course's saved settings, chapters and exercises.
    pub async fn load(conn: &mut PgConnection, course_id: Uuid) -> ModelResult<Self> {
        let course = courses::get_course(conn, course_id).await?;
        let rows = sqlx::query!(
            r#"
SELECT cm.id AS module_id,
  cm.name AS module_name,
  cm.chapter_unlock_points_percentage AS module_unlock_points_percentage,
  c.id AS chapter_id,
  c.chapter_number,
  c.name AS chapter_name,
  c.unlock_points_percentage_override,
  e.id AS "exercise_id?",
  e.name AS "exercise_name?",
  e.score_maximum AS "score_maximum?",
  e.teacher_reviews_answer_after_locking AS "teacher_reviews_answer_after_locking?"
FROM chapters c
  JOIN course_modules cm ON cm.id = c.course_module_id
  AND cm.deleted_at IS NULL
  LEFT JOIN exercises e ON e.chapter_id = c.id
  AND e.deleted_at IS NULL
WHERE c.course_id = $1
  AND c.deleted_at IS NULL
ORDER BY cm.order_number,
  cm.id,
  c.chapter_number,
  c.id
            "#,
            course_id
        )
        .fetch_all(conn)
        .await?;
        let mut input = Self {
            chapter_locking_enabled: course.chapter_locking_enabled,
            rule: course.chapter_unlock_rule,
            modules: Vec::new(),
        };
        let mut module_ids = Vec::new();
        let mut chapter_ids = Vec::new();
        for row in rows {
            if module_ids.last() != Some(&row.module_id) {
                module_ids.push(row.module_id);
                input.modules.push(ModuleUnlockInput {
                    name: row.module_name,
                    chapters: Vec::new(),
                });
            }
            let Some(module) = input.modules.last_mut() else {
                continue;
            };
            if chapter_ids.last() != Some(&row.chapter_id) {
                chapter_ids.push(row.chapter_id);
                module.chapters.push(ChapterUnlockInput {
                    chapter_number: row.chapter_number,
                    name: row.chapter_name,
                    requirement: UnlockRequirement::resolve(
                        row.unlock_points_percentage_override,
                        row.module_unlock_points_percentage,
                    ),
                    exercises: Vec::new(),
                });
            }
            if let (Some(chapter), Some(id), Some(name), Some(score_maximum), Some(reviewed)) = (
                module.chapters.last_mut(),
                row.exercise_id,
                row.exercise_name,
                row.score_maximum,
                row.teacher_reviews_answer_after_locking,
            ) {
                chapter.exercises.push((
                    id,
                    ExerciseUnlockFacts {
                        name,
                        score_maximum,
                        teacher_reviews_answer_after_locking: reviewed,
                    },
                ));
            }
        }
        Ok(input)
    }

    /// The settings of a course state that isn't saved, such as an agent's staged changes, where
    /// exercises are placed by the pages that hold their blocks. `exercises` has the facts of
    /// those exercises by id; an exercise it lacks is left out.
    pub fn of_state(state: &CourseState, exercises: &HashMap<Uuid, ExerciseUnlockFacts>) -> Self {
        let chapter_exercises = exercises_by_chapter(state, exercises);
        let mut modules: Vec<_> = state.modules.iter().collect();
        modules.sort_by_key(|module| (module.order_number, module.id));
        Self {
            chapter_locking_enabled: state.settings.chapter_locking_enabled,
            rule: state.settings.chapter_unlock_rule,
            modules: modules
                .into_iter()
                .map(|module| ModuleUnlockInput {
                    name: module.name.clone(),
                    chapters: state
                        .chapters_in_order(module.id)
                        .into_iter()
                        .map(|chapter| ChapterUnlockInput {
                            chapter_number: chapter.chapter_number,
                            name: chapter.name.clone(),
                            requirement: UnlockRequirement::resolve(
                                chapter.unlock_points_percentage_override,
                                module.chapter_unlock_points_percentage,
                            ),
                            exercises: chapter_exercises
                                .get(&chapter.id)
                                .into_iter()
                                .flatten()
                                .map(|(id, facts)| (*id, (*facts).clone()))
                                .collect(),
                        })
                        .collect(),
                })
                .collect(),
        }
    }

    fn opens_by_points(&self) -> bool {
        settings_open_by_points(self.chapter_locking_enabled, self.rule)
    }

    /// Whether students need points in some chapter to open the next one or to mark it done.
    pub fn chapters_need_points(&self) -> bool {
        self.chapter_locking_enabled
            && (self.opens_by_points() || self.chapters_with_requirement().next().is_some())
    }

    /// The chapters that ask for points to open the next one or to be marked done; none without
    /// chapter locking. In a course that opens chapters by points, a chapter without a requirement
    /// counts too, as it needs one once it has points.
    fn chapters_with_requirement(&self) -> impl Iterator<Item = &ChapterUnlockInput> {
        self.modules
            .iter()
            .flat_map(|module| &module.chapters)
            .filter(|chapter| match chapter.requirement {
                _ if !self.chapter_locking_enabled => false,
                UnlockRequirement::Percentage(_) => true,
                UnlockRequirement::Unset => self.opens_by_points(),
                UnlockRequirement::Waived => false,
            })
    }

    /// The exercises the teacher reviews after locking in chapters that ask for points, where their
    /// points would arrive too late to count. Ordered by chapter number, exercise name and id.
    pub fn reviewed_exercise_conflicts(&self) -> Vec<ChapterUnlockConflict> {
        let mut conflicts: Vec<ChapterUnlockConflict> = self
            .chapters_with_requirement()
            .flat_map(|chapter| {
                chapter
                    .exercises
                    .iter()
                    .filter(|(_, facts)| facts.teacher_reviews_answer_after_locking)
                    .map(|(id, facts)| ChapterUnlockConflict {
                        exercise_id: *id,
                        exercise_name: facts.name.clone(),
                        chapter_number: chapter.chapter_number,
                        chapter_name: chapter.name.clone(),
                    })
            })
            .collect();
        conflicts.sort_by(|a, b| {
            (a.chapter_number, &a.exercise_name, a.exercise_id).cmp(&(
                b.chapter_number,
                &b.exercise_name,
                b.exercise_id,
            ))
        });
        conflicts
    }

    /// The refusal of a save that gives the exercises `is_saved` holds for review after locking,
    /// when some of them are in a chapter that asks for points.
    pub fn reviewed_exercises_refusal(
        &self,
        is_saved: impl Fn(Uuid) -> bool,
    ) -> Option<ChapterUnlockRefusal> {
        let conflicts: Vec<_> = self
            .reviewed_exercise_conflicts()
            .into_iter()
            .filter(|conflict| is_saved(conflict.exercise_id))
            .collect();
        (!conflicts.is_empty()).then_some(ChapterUnlockRefusal::ReviewedExercisesInPointsCourse(
            conflicts,
        ))
    }

    /// The names of the modules that, in a course opening chapters by points, have a chapter
    /// worth points with no requirement from either the chapter or the module.
    fn modules_without_unlock_percentage(&self) -> Vec<Option<String>> {
        if !self.opens_by_points() {
            return Vec::new();
        }
        self.modules
            .iter()
            .filter(|module| {
                module.chapters.iter().any(|chapter| {
                    chapter.requirement == UnlockRequirement::Unset
                        && chapter
                            .exercises
                            .iter()
                            .map(|(_, facts)| facts.score_maximum)
                            .sum::<i32>()
                            > 0
                })
            })
            .map(|module| module.name.clone())
            .collect()
    }

    /// Errors with the [`ChapterUnlockRefusal`] if students could not reach the course's points
    /// requirements for opening chapters: an exercise is reviewed by the teacher after locking in a
    /// chapter that asks for points, or the course opens chapters by points and a module with points
    /// has no requirement.
    pub fn validate(&self) -> Result<(), ChapterUnlockRefusal> {
        let conflicts = self.reviewed_exercise_conflicts();
        if !conflicts.is_empty() {
            return Err(if self.opens_by_points() {
                ChapterUnlockRefusal::OpenByPointsWithReviewedExercises(conflicts)
            } else {
                ChapterUnlockRefusal::DoneRequiresPointsWithReviewedExercises(conflicts)
            });
        }
        let modules = self.modules_without_unlock_percentage();
        if !modules.is_empty() {
            return Err(ChapterUnlockRefusal::ModulesWithoutUnlockPercentage(
                modules,
            ));
        }
        Ok(())
    }
}

/// Refuses the saved course when one of `exercise_ids`, exercises a save gives review after
/// locking, is in a chapter that asks for points.
pub async fn refuse_reviewed_exercises_in_points_chapters(
    conn: &mut PgConnection,
    course_id: Uuid,
    exercise_ids: &[Uuid],
) -> ModelResult<()> {
    if exercise_ids.is_empty() {
        return Ok(());
    }
    match UnlockValidationInput::load(conn, course_id)
        .await?
        .reviewed_exercises_refusal(|id| exercise_ids.contains(&id))
    {
        Some(refusal) => Err(refusal.into()),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn exercise(
        id: u128,
        name: &str,
        score_maximum: i32,
        reviewed: bool,
    ) -> (Uuid, ExerciseUnlockFacts) {
        (
            Uuid::from_u128(id),
            ExerciseUnlockFacts {
                name: name.to_string(),
                score_maximum,
                teacher_reviews_answer_after_locking: reviewed,
            },
        )
    }

    fn input(
        rule: ChapterUnlockRule,
        requirement: UnlockRequirement,
        reviewed: bool,
    ) -> UnlockValidationInput {
        UnlockValidationInput {
            chapter_locking_enabled: true,
            rule,
            modules: vec![ModuleUnlockInput {
                name: None,
                chapters: vec![ChapterUnlockInput {
                    chapter_number: 1,
                    name: "Intro".to_string(),
                    requirement,
                    exercises: vec![exercise(2, "B", 5, reviewed), exercise(1, "A", 5, reviewed)],
                }],
            }],
        }
    }

    #[test]
    fn points_need_a_requirement_or_points_rule() {
        let lock_previous = input(
            ChapterUnlockRule::LockPrevious,
            UnlockRequirement::Unset,
            true,
        );
        assert!(!lock_previous.chapters_need_points());
        assert_eq!(lock_previous.validate(), Ok(()));
        let mut locking_off = input(
            ChapterUnlockRule::PointsInPrevious,
            UnlockRequirement::Percentage(50),
            true,
        );
        locking_off.chapter_locking_enabled = false;
        assert!(!locking_off.chapters_need_points());
        assert_eq!(locking_off.validate(), Ok(()));
    }

    #[test]
    fn reviewed_exercises_are_refused_in_name_order() {
        let refusal = input(
            ChapterUnlockRule::LockPrevious,
            UnlockRequirement::Percentage(30),
            true,
        )
        .validate()
        .unwrap_err();
        let ChapterUnlockRefusal::DoneRequiresPointsWithReviewedExercises(conflicts) = refusal
        else {
            panic!("{refusal:?}");
        };
        let names: Vec<_> = conflicts.iter().map(|c| c.exercise_name.as_str()).collect();
        assert_eq!(names, ["A", "B"]);
        assert!(matches!(
            input(
                ChapterUnlockRule::PointsInPrevious,
                UnlockRequirement::Percentage(30),
                true
            )
            .validate(),
            Err(ChapterUnlockRefusal::OpenByPointsWithReviewedExercises(_))
        ));
    }

    #[test]
    fn only_chapters_asking_for_points_refuse_reviewed_exercises() {
        for (rule, unasked) in [
            (ChapterUnlockRule::LockPrevious, UnlockRequirement::Unset),
            (
                ChapterUnlockRule::PointsInPrevious,
                UnlockRequirement::Waived,
            ),
        ] {
            let mut course = input(rule, UnlockRequirement::Percentage(30), false);
            course.modules[0].chapters.push(ChapterUnlockInput {
                chapter_number: 2,
                name: "Essays".to_string(),
                requirement: unasked,
                exercises: vec![exercise(3, "Essay", 5, true)],
            });
            assert!(course.chapters_need_points(), "{rule:?}");
            assert_eq!(course.validate(), Ok(()), "{rule:?}");

            course.modules[0].chapters[1].requirement = UnlockRequirement::Percentage(30);
            let conflicts = course.reviewed_exercise_conflicts();
            let names: Vec<_> = conflicts.iter().map(|c| c.exercise_name.as_str()).collect();
            assert_eq!(names, ["Essay"], "{rule:?}");
        }
    }

    #[test]
    fn points_rule_needs_a_requirement_where_there_are_points() {
        assert_eq!(
            input(
                ChapterUnlockRule::PointsInPrevious,
                UnlockRequirement::Unset,
                false
            )
            .validate(),
            Err(ChapterUnlockRefusal::ModulesWithoutUnlockPercentage(vec![
                None
            ]))
        );
        assert_eq!(
            input(
                ChapterUnlockRule::PointsInPrevious,
                UnlockRequirement::Waived,
                false
            )
            .validate(),
            Ok(())
        );
        let mut no_points = input(
            ChapterUnlockRule::PointsInPrevious,
            UnlockRequirement::Unset,
            false,
        );
        no_points.modules[0].chapters[0].exercises.clear();
        assert_eq!(no_points.validate(), Ok(()));
    }
}
