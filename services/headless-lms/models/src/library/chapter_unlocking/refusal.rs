use crate::{courses::ChapterUnlockConflict, prelude::*};

/// Why a save would leave a points requirement for opening chapters that students could not
/// reach. Each case lists what the teacher has to change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChapterUnlockRefusal {
    /// The course would open chapters by points while these exercises are reviewed by the teacher
    /// after locking.
    OpenByPointsWithReviewedExercises(Vec<ChapterUnlockConflict>),
    /// Marking a chapter as done would require points while these exercises are reviewed by the
    /// teacher after locking.
    DoneRequiresPointsWithReviewedExercises(Vec<ChapterUnlockConflict>),
    /// These saved exercises are reviewed by the teacher after locking in chapters that ask for
    /// points.
    ReviewedExercisesInPointsCourse(Vec<ChapterUnlockConflict>),
    /// The course opens chapters by points and these modules, by name (`None` for the default
    /// module), have exercises but no points percentage for opening the next chapter.
    ModulesWithoutUnlockPercentage(Vec<Option<String>>),
}

impl ChapterUnlockRefusal {
    /// The refusal in English, for logs and agents.
    pub fn message(&self) -> String {
        match self {
            Self::OpenByPointsWithReviewedExercises(conflicts) => format!(
                "Chapters can't open by points while some exercises are reviewed by the teacher after locking. Those answers get points only after the review, so students could not reach the requirement. Change these exercises first: {}.",
                list_exercises(conflicts)
            ),
            Self::DoneRequiresPointsWithReviewedExercises(conflicts) => format!(
                "Marking a chapter as done can't require points while some exercises are reviewed by the teacher after locking. Those answers get points only after the review, so students could not reach the requirement. Change these exercises first: {}.",
                list_exercises(conflicts)
            ),
            Self::ReviewedExercisesInPointsCourse(conflicts) => format!(
                "These exercises are in chapters that need points to open the next chapter or to be marked done, so they can't be reviewed by the teacher after locking. Those answers would get points only after the review, so students could not reach the requirement. Turn off review after locking in these exercises: {}.",
                list_exercises(conflicts)
            ),
            Self::ModulesWithoutUnlockPercentage(names) => {
                let names = names
                    .iter()
                    .map(|name| match name {
                        Some(name) => format!("\"{name}\""),
                        None => "the default module".to_string(),
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                format!(
                    "Chapters open by points in this course, so each module with exercises needs the share of a chapter's points that opens the next chapter. Set it for these modules: {names}."
                )
            }
        }
    }
}

impl From<ChapterUnlockRefusal> for crate::errors::MessageKey {
    fn from(refusal: ChapterUnlockRefusal) -> Self {
        match refusal {
            ChapterUnlockRefusal::OpenByPointsWithReviewedExercises(exercises) => {
                Self::ChaptersOpenByPointsWithTeacherReviewedExercises { exercises }
            }
            ChapterUnlockRefusal::DoneRequiresPointsWithReviewedExercises(exercises) => {
                Self::ChapterDoneRequiresPointsWithTeacherReviewedExercises { exercises }
            }
            ChapterUnlockRefusal::ReviewedExercisesInPointsCourse(exercises) => {
                Self::TeacherReviewedExercisesInPointsCourse { exercises }
            }
            ChapterUnlockRefusal::ModulesWithoutUnlockPercentage(module_names) => {
                Self::ModulesWithoutChapterUnlockPointsPercentage { module_names }
            }
        }
    }
}

impl From<ChapterUnlockRefusal> for ModelError {
    fn from(refusal: ChapterUnlockRefusal) -> Self {
        let message = refusal.message();
        model_err!(ChapterUnlockRefused(refusal), message)
    }
}

fn list_exercises(conflicts: &[ChapterUnlockConflict]) -> String {
    conflicts
        .iter()
        .map(|conflict| {
            format!(
                "\"{}\" in chapter {} ({})",
                conflict.exercise_name, conflict.chapter_number, conflict.chapter_name
            )
        })
        .collect::<Vec<_>>()
        .join(", ")
}
