//! The exercise tools: `get_exercise` and `patch_exercise` read and edit an exercise's name, own
//! deadline, task instructions, review instructions and review after locking, and
//! `list_exercises` lists a course's exercises. Everything else of an exercise is read-only for
//! agents.

mod get;
mod list;
mod patch;
mod paths;
mod review_config;
mod specs;
mod tasks;

use chrono::{DateTime, Utc};
use headless_lms_models::library::agent_changesets::course_state::{CourseState, CourseView};
use serde::Serialize;
use uuid::Uuid;

use headless_lms_models::exercise_slide_submissions;

use crate::access::{connection, open_course};
use crate::hints::{self, Hint};
use crate::state::McpState;
use crate::tools::{RequestContext, ToolError};

pub use get::GetExercise;
pub use list::ListExercises;
pub use patch::PatchExercise;
pub use tasks::PatchExerciseTasks;

const REVIEW_INSTRUCTIONS: &str = "review_instructions";

/// The course with the records of the exercises on the pages holding `exercise_id` loaded.
async fn open_course_with_exercise(
    state: &McpState,
    ctx: &RequestContext,
    course_id: Uuid,
    exercise_id: Uuid,
) -> Result<CourseView, ToolError> {
    let mut view = open_course(state, ctx, course_id).await?;
    let page_ids: Vec<Uuid> = [
        view.staged.exercise_page_id(exercise_id),
        view.live.exercise_page_id(exercise_id),
    ]
    .into_iter()
    .flatten()
    .collect();
    view.load_exercises_on_pages(&mut *connection(state).await?, &page_ids)
        .await?;
    Ok(view)
}

fn missing_exercise(view: &CourseView, exercise_id: Uuid) -> ToolError {
    ToolError::NotFound {
        message: format!(
            "course {} has no exercise {exercise_id} on its pages; exercise blocks in get_page_content show exercise ids, and exam exercises can't be edited here",
            view.course.id
        ),
    }
}

/// An exercise's own deadline and the one that applies to it, its chapter's without an own one.
#[derive(Serialize)]
struct ExerciseDeadline {
    own: Option<DateTime<Utc>>,
    effective: Option<DateTime<Utc>>,
}

impl ExerciseDeadline {
    fn of(state: &CourseState, exercise_id: Uuid) -> Self {
        Self {
            own: state.exercise(exercise_id).and_then(|e| e.deadline),
            effective: state.effective_exercise_deadline(exercise_id),
        }
    }
}

/// The consequence hint for turning review after locking on or off, from `view`'s staged state to
/// `after`, in exercises students have answered; `None` when there are none.
pub(super) async fn review_after_locking_hint(
    state: &McpState,
    view: &CourseView,
    after: &CourseState,
) -> Result<Option<Hint>, ToolError> {
    let changed: Vec<Uuid> = after
        .exercises
        .iter()
        .flatten()
        .filter(|(id, record)| {
            view.staged.exercise(**id).is_some_and(|before| {
                before.teacher_reviews_answer_after_locking
                    != record.teacher_reviews_answer_after_locking
            })
        })
        .map(|(id, _)| *id)
        .collect();
    if changed.is_empty() {
        return Ok(None);
    }
    let answered = exercise_slide_submissions::get_exercise_ids_with_submissions_by_course_id(
        &mut *connection(state).await?,
        view.course.id,
        &changed,
    )
    .await?
    .len();
    Ok((answered > 0).then(|| hints::answered_exercises_review_after_locking_changed(answered)))
}
