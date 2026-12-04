use std::collections::{HashMap, HashSet};

use super::{UnlockRequirement, exercises_by_chapter};
use crate::{
    courses::ChapterUnlockRule, exercises::ExerciseUnlockFacts,
    library::agent_changesets::course_state::CourseState, prelude::*,
};

/// A course's chapters in the order chapter locking opens them: the base module's chapters, then
/// each additional module's, each in chapter number order.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ChapterOpeningOrder {
    base_module: Vec<OrderedChapter>,
    additional_modules: Vec<Vec<OrderedChapter>>,
}

/// A chapter in opening order, with what decides whether it holds back the next one.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct OrderedChapter {
    pub(super) id: Uuid,
    module_id: Uuid,
    has_exercises: bool,
    score_maximum: i64,
    requirement: UnlockRequirement,
}

impl OrderedChapter {
    /// Whether opening stops at this chapter until the student has done what it asks: marked it
    /// done in `lock_previous`, or met its points requirement in `points_in_previous`.
    fn holds_back_next(&self, rule: ChapterUnlockRule) -> bool {
        match rule {
            ChapterUnlockRule::LockPrevious => self.has_exercises,
            ChapterUnlockRule::PointsInPrevious => {
                self.score_maximum > 0 && self.requirement.percentage().is_some()
            }
        }
    }

    /// Whether a student needs fewer points here now than in `was` to open the chapters after it.
    pub(super) fn needs_fewer_points_than(&self, was: &Self) -> bool {
        match (was.requirement.percentage(), self.requirement.percentage()) {
            (Some(_), None) => true,
            (Some(was_percentage), Some(percentage)) => {
                percentage < was_percentage || self.score_maximum < was.score_maximum
            }
            (None, _) => false,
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
    /// Reads the course's chapters in opening order.
    pub async fn load(conn: &mut PgConnection, course_id: Uuid) -> ModelResult<Self> {
        let rows = sqlx::query!(
            r#"
SELECT c.id,
  cm.id AS module_id,
  cm.order_number AS module_order_number,
  COUNT(e.id) > 0 AS "has_exercises!",
  COALESCE(SUM(e.score_maximum), 0)::bigint AS "score_maximum!",
  c.unlock_points_percentage_override,
  cm.chapter_unlock_points_percentage AS module_unlock_points_percentage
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
  c.chapter_number,
  c.id
            "#,
            course_id
        )
        .fetch_all(conn)
        .await?;
        Ok(Self::from_sorted(rows.into_iter().map(|row| {
            (
                row.module_order_number == 0,
                OrderedChapter {
                    id: row.id,
                    module_id: row.module_id,
                    has_exercises: row.has_exercises,
                    score_maximum: row.score_maximum,
                    requirement: UnlockRequirement::resolve(
                        row.unlock_points_percentage_override,
                        row.module_unlock_points_percentage,
                    ),
                },
            )
        })))
    }

    /// The order of `state`, which may be unsaved, such as an agent's staged changes. Exercises
    /// are placed by the pages that hold their blocks; `exercises` has their facts by id, and an
    /// exercise it lacks is left out.
    pub fn of_state(state: &CourseState, exercises: &HashMap<Uuid, ExerciseUnlockFacts>) -> Self {
        let chapter_exercises = exercises_by_chapter(state, exercises);
        let mut modules: Vec<_> = state.modules.iter().collect();
        modules.sort_by_key(|module| (module.order_number, module.id));
        Self::from_sorted(modules.into_iter().flat_map(|module| {
            let chapter_exercises = &chapter_exercises;
            state
                .chapters_in_order(module.id)
                .into_iter()
                .map(move |chapter| {
                    let exercises = chapter_exercises
                        .get(&chapter.id)
                        .map(Vec::as_slice)
                        .unwrap_or_default();
                    (
                        module.order_number == 0,
                        OrderedChapter {
                            id: chapter.id,
                            module_id: module.id,
                            has_exercises: !exercises.is_empty(),
                            score_maximum: exercises
                                .iter()
                                .map(|(_, facts)| i64::from(facts.score_maximum))
                                .sum(),
                            requirement: UnlockRequirement::resolve(
                                chapter.unlock_points_percentage_override,
                                module.chapter_unlock_points_percentage,
                            ),
                        },
                    )
                })
        }))
    }

    /// `chapters` in opening order, each with whether it is in the base module.
    fn from_sorted(chapters: impl IntoIterator<Item = (bool, OrderedChapter)>) -> Self {
        let mut order = Self::default();
        for (is_in_base_module, chapter) in chapters {
            if is_in_base_module {
                order.base_module.push(chapter);
                continue;
            }
            match order.additional_modules.last_mut() {
                Some(module) if module.iter().any(|c| c.module_id == chapter.module_id) => {
                    module.push(chapter)
                }
                _ => order.additional_modules.push(vec![chapter]),
            }
        }
        order
    }

    pub(super) fn chapters(&self) -> impl Iterator<Item = &OrderedChapter> {
        self.base_module
            .iter()
            .chain(self.additional_modules.iter().flatten())
    }

    pub(super) fn chapter(&self, chapter_id: Uuid) -> Option<&OrderedChapter> {
        self.chapters().find(|chapter| chapter.id == chapter_id)
    }

    /// Every chapter, in opening order. A chapter opens only chapters after it in this order.
    pub fn chapter_ids(&self) -> impl Iterator<Item = Uuid> + '_ {
        self.chapters().map(|chapter| chapter.id)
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

    /// In `points_in_previous`, maps each chapter held back by a points requirement to the chapter
    /// whose requirement does: the last one before it that holds back the next.
    pub fn points_gating_chapters(&self) -> HashMap<Uuid, Uuid> {
        self.gating_chapters(ChapterUnlockRule::PointsInPrevious)
    }

    /// Maps each chapter held back under `rule` to the one chapter that holds it back: the last one
    /// before it that holds back the next. In `lock_previous`, the starts of additional modules wait
    /// for the whole base module and are left out.
    pub fn gating_chapters(&self, rule: ChapterUnlockRule) -> HashMap<Uuid, Uuid> {
        let mut gating = HashMap::new();
        for chapter_id in self
            .chapters()
            .filter(|c| c.holds_back_next(rule))
            .map(|c| c.id)
        {
            for opened in self.chapters_opened_after(chapter_id, rule, false) {
                gating.insert(opened, chapter_id);
            }
        }
        gating
    }

    /// Whether the chapter belongs to the base module.
    pub fn is_in_base_module(&self, chapter_id: Uuid) -> bool {
        self.base_module.iter().any(|c| c.id == chapter_id)
    }

    /// The base module's chapter ids in opening order.
    pub fn base_module_chapter_ids(&self) -> impl Iterator<Item = Uuid> + '_ {
        self.base_module.iter().map(|c| c.id)
    }

    fn starts_of_additional_modules(&self, rule: ChapterUnlockRule) -> Vec<Uuid> {
        self.additional_modules
            .iter()
            .flat_map(|module| through_first_holding_back(module, rule).0)
            .collect()
    }

    /// Whether a chapter of `before` is gone, or kept chapters changed module or order.
    pub(super) fn chapters_moved_or_removed_since(&self, before: &Self) -> bool {
        let now: HashSet<Uuid> = self.chapter_ids().collect();
        let was: HashSet<Uuid> = before.chapter_ids().collect();
        if !was.is_subset(&now) {
            return true;
        }
        let kept_now = self
            .chapters()
            .filter(|c| was.contains(&c.id))
            .map(|c| (c.module_id, c.id));
        !kept_now.eq(before.chapters().map(|c| (c.module_id, c.id)))
    }
}

/// A chapter for building a [`ChapterOpeningOrder`] in tests.
#[cfg(test)]
#[derive(Debug, Clone, Copy)]
pub(crate) struct TestChapter {
    pub id: Uuid,
    pub has_exercises: bool,
    pub score_maximum: i64,
    pub requirement: UnlockRequirement,
}

#[cfg(test)]
impl ChapterOpeningOrder {
    /// The base module's chapters, then each additional module's, in opening order. Module ids
    /// depend only on their position.
    pub(crate) fn for_tests(
        base_module: &[TestChapter],
        additional_modules: &[&[TestChapter]],
    ) -> Self {
        let chapter = |module_id: Uuid, c: &TestChapter| OrderedChapter {
            id: c.id,
            module_id,
            has_exercises: c.has_exercises,
            score_maximum: c.score_maximum,
            requirement: c.requirement,
        };
        Self {
            base_module: base_module
                .iter()
                .map(|c| chapter(Uuid::nil(), c))
                .collect(),
            additional_modules: (1..)
                .zip(additional_modules)
                .map(|(module_number, module)| {
                    let module_id = Uuid::from_u128(u128::MAX - module_number);
                    module.iter().map(|c| chapter(module_id, c)).collect()
                })
                .collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ChapterUnlockRule::{LockPrevious, PointsInPrevious};
    use UnlockRequirement::{Percentage, Unset, Waived};

    fn chapter(id: u128, score_maximum: i64, requirement: UnlockRequirement) -> TestChapter {
        TestChapter {
            id: Uuid::from_u128(id),
            has_exercises: score_maximum > 0,
            score_maximum,
            requirement,
        }
    }

    fn ids(ids: &[u128]) -> Vec<Uuid> {
        ids.iter().map(|id| Uuid::from_u128(*id)).collect()
    }

    /// Base chapters 1 (gated), 2 (waived), 3 (gated); additional modules [4 (gated), 5] and [6].
    fn order() -> ChapterOpeningOrder {
        ChapterOpeningOrder::for_tests(
            &[
                chapter(1, 10, Percentage(50)),
                chapter(2, 10, Waived),
                chapter(3, 10, Percentage(50)),
            ],
            &[
                &[
                    chapter(4, 10, Percentage(50)),
                    chapter(5, 10, Percentage(50)),
                ],
                &[chapter(6, 0, Percentage(50))],
            ],
        )
    }

    #[test]
    fn first_chapters() {
        let cases: [(ChapterOpeningOrder, ChapterUnlockRule, Vec<Uuid>); 4] = [
            (order(), PointsInPrevious, ids(&[1])),
            (order(), LockPrevious, ids(&[1])),
            (
                ChapterOpeningOrder::for_tests(
                    &[chapter(1, 10, Unset), chapter(2, 0, Percentage(50))],
                    &[&[chapter(3, 10, Percentage(50)), chapter(4, 10, Unset)]],
                ),
                PointsInPrevious,
                ids(&[1, 2, 3]),
            ),
            (
                ChapterOpeningOrder::for_tests(
                    &[chapter(1, 0, Unset)],
                    &[&[chapter(2, 10, Unset)]],
                ),
                LockPrevious,
                ids(&[1]),
            ),
        ];
        for (order, rule, expected) in cases {
            assert_eq!(order.first_chapters(rule), expected, "{rule:?} {order:?}");
        }
    }

    #[test]
    fn chapters_opened_after() {
        let order = order();
        let cases: [(u128, ChapterUnlockRule, bool, Vec<Uuid>); 7] = [
            (1, PointsInPrevious, false, ids(&[2, 3])),
            (3, PointsInPrevious, false, ids(&[4, 6])),
            (4, PointsInPrevious, false, ids(&[5])),
            (5, PointsInPrevious, false, ids(&[])),
            (1, LockPrevious, false, ids(&[2])),
            (3, LockPrevious, false, ids(&[])),
            (3, LockPrevious, true, ids(&[4, 6])),
        ];
        for (chapter_id, rule, base_module_completed, expected) in cases {
            assert_eq!(
                order.chapters_opened_after(
                    Uuid::from_u128(chapter_id),
                    rule,
                    base_module_completed
                ),
                expected,
                "after {chapter_id} in {rule:?}"
            );
        }
    }

    #[test]
    fn points_gating_chapters() {
        let gating = order().points_gating_chapters();
        let expected: HashMap<Uuid, Uuid> = [(2, 1), (3, 1), (4, 3), (6, 3), (5, 4)]
            .into_iter()
            .map(|(opened, gate)| (Uuid::from_u128(opened), Uuid::from_u128(gate)))
            .collect();
        assert_eq!(gating, expected);
    }

    #[test]
    fn lock_previous_gating_chapters_leave_out_additional_module_starts() {
        let gating = order().gating_chapters(LockPrevious);
        let expected: HashMap<Uuid, Uuid> = [(2, 1), (3, 2), (5, 4)]
            .into_iter()
            .map(|(opened, gate)| (Uuid::from_u128(opened), Uuid::from_u128(gate)))
            .collect();
        assert_eq!(gating, expected);
    }

    #[test]
    fn moved_or_removed_chapters() {
        let before = order();
        let reordered = ChapterOpeningOrder::for_tests(
            &[
                chapter(2, 10, Waived),
                chapter(1, 10, Percentage(50)),
                chapter(3, 10, Percentage(50)),
            ],
            &[],
        );
        assert!(reordered.chapters_moved_or_removed_since(&before));
        let mut added = before.clone();
        added.base_module.push(OrderedChapter {
            id: Uuid::from_u128(7),
            module_id: before.base_module[0].module_id,
            has_exercises: false,
            score_maximum: 0,
            requirement: Unset,
        });
        assert!(!added.chapters_moved_or_removed_since(&before));
        assert!(before.chapters_moved_or_removed_since(&added));
    }
}
