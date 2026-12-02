//! Opening chapters by points (`points_in_previous`), and the rules that keep a course's points
//! requirements for opening chapters reachable.

use std::collections::{HashMap, HashSet};

use crate::{
    chapter_lock_action_logs,
    chapters::{self, ChapterOpeningOrder},
    course_modules,
    courses::{self, ChapterUnlockConflict, ChapterUnlockRule, Course},
    library::{agent_changesets::course_state::CourseState, entity_snapshots::ChapterSnapshot},
    pages::CmsPageExercise,
    prelude::*,
    user_chapter_locking_statuses::{self, ChapterLockState, ChapterLockingStatus},
    user_exercise_states::{self, UserChapterStanding},
};

/// Whether the course opens chapters by points.
pub fn opens_by_points(course: &Course) -> bool {
    settings_open_by_points(course.chapter_locking_enabled, course.chapter_unlock_rule)
}

fn settings_open_by_points(chapter_locking_enabled: bool, rule: ChapterUnlockRule) -> bool {
    chapter_locking_enabled && rule == ChapterUnlockRule::PointsInPrevious
}

/// The user's standing in the chapter; `None` for a chapter without exercises.
pub async fn get_user_chapter_standing(
    conn: &mut PgConnection,
    user_id: Uuid,
    chapter_id: Uuid,
) -> ModelResult<Option<UserChapterStanding>> {
    let chapter = chapters::get_chapter(conn, chapter_id).await?;
    let standings = user_exercise_states::get_user_chapter_standings(
        conn,
        &[chapter.course_id],
        &[user_id],
        Some(chapter.course_module_id),
    )
    .await?;
    Ok(standings.into_iter().find(|s| s.chapter_id == chapter_id))
}

/// The chapters the user's points open in `points_in_previous`, given their statuses: every open
/// chapter whose requirement the user meets opens the chapters after it, which may in turn open
/// more. Chapters a teacher closed, and chapters that are open already, are not returned.
fn chapters_opened_by_points(
    order: &ChapterOpeningOrder,
    standings: &[UserChapterStanding],
    states: &HashMap<Uuid, ChapterLockState>,
) -> Vec<Uuid> {
    let standings: HashMap<Uuid, &UserChapterStanding> =
        standings.iter().map(|s| (s.chapter_id, s)).collect();
    let mut open: HashSet<Uuid> = states
        .iter()
        .filter(|(_, state)| state.status != ChapterLockingStatus::NotUnlockedYet)
        .map(|(chapter_id, _)| *chapter_id)
        .collect();
    let mut opened = Vec::new();
    for chapter_id in order.chapter_ids() {
        let requirement_met = standings
            .get(&chapter_id)
            .is_none_or(|standing| standing.meets_unlock_requirement());
        if !open.contains(&chapter_id) || !requirement_met {
            continue;
        }
        for next in
            order.chapters_opened_after(chapter_id, ChapterUnlockRule::PointsInPrevious, false)
        {
            let can_open = states
                .get(&next)
                .is_none_or(ChapterLockState::can_be_opened_automatically);
            if can_open && open.insert(next) {
                opened.push(next);
            }
        }
    }
    opened
}

/// The chapters the user's points would open, without storing anything; empty unless the course
/// opens chapters by points. `states` are the user's statuses, stored or derived.
pub async fn chapters_to_open_by_points(
    conn: &mut PgConnection,
    course: &Course,
    user_id: Uuid,
    states: &HashMap<Uuid, ChapterLockState>,
) -> ModelResult<Vec<Uuid>> {
    if !opens_by_points(course)
        || !states
            .values()
            .any(ChapterLockState::can_be_opened_automatically)
    {
        return Ok(Vec::new());
    }
    let order = ChapterOpeningOrder::load(conn, course.id).await?;
    let standings =
        user_exercise_states::get_user_chapter_standings(conn, &[course.id], &[user_id], None)
            .await?;
    Ok(chapters_opened_by_points(&order, &standings, states))
}

/// Opens the chapters the user's points now open and logs each as opened by the system. A no-op
/// unless the course opens chapters by points. Returns the chapters opened.
///
/// Run it in the transaction that changed the user's points, so a rolled-back grading opens
/// nothing.
pub async fn open_chapters_by_points_if_met(
    conn: &mut PgConnection,
    course: &Course,
    user_id: Uuid,
) -> ModelResult<Vec<Uuid>> {
    if !opens_by_points(course) {
        return Ok(Vec::new());
    }
    let states: HashMap<Uuid, ChapterLockState> =
        user_chapter_locking_statuses::get_all_for_user_and_course(conn, user_id, course.id)
            .await?
            .iter()
            .map(|s| (s.chapter_id, ChapterLockState::from(s)))
            .collect();
    if states.is_empty() {
        return Ok(Vec::new());
    }
    let to_open = chapters_to_open_by_points(conn, course, user_id, &states).await?;
    let opened =
        user_chapter_locking_statuses::open_chapters(conn, user_id, course.id, &to_open).await?;
    chapter_lock_action_logs::insert_opened_by_system(conn, course.id, user_id, &opened).await?;
    Ok(opened)
}

/// Opens, for every student of the course, the chapters their points open, and logs each as
/// opened by the system. A no-op unless the course opens chapters by points. Returns how many
/// statuses were opened.
///
/// Runs one statement per chapter that opens others, in opening order, so chains of opened
/// chapters settle in one pass. Only stored statuses change; a chapter a student has no status for
/// yet opens on their next read of their statuses.
pub async fn open_chapters_by_points_for_course(
    conn: &mut PgConnection,
    course_id: Uuid,
) -> ModelResult<u64> {
    let course = courses::get_course(conn, course_id).await?;
    if !opens_by_points(&course) {
        return Ok(0);
    }
    let order = ChapterOpeningOrder::load(conn, course_id).await?;
    let mut opened = 0;
    for chapter_id in order.chapter_ids() {
        let next_chapter_ids =
            order.chapters_opened_after(chapter_id, ChapterUnlockRule::PointsInPrevious, false);
        if next_chapter_ids.is_empty() {
            continue;
        }
        let points_needed_times_100 = order.points_needed_times_100(chapter_id);
        opened += sqlx::query!(
            r#"
WITH chapter_points AS (
  SELECT ues.user_id,
    SUM(ues.score_given) AS score_given
  FROM user_exercise_states ues
    JOIN exercises e ON e.id = ues.exercise_id
  WHERE e.chapter_id = $2
    AND e.deleted_at IS NULL
    AND ues.course_id = $1
    AND ues.deleted_at IS NULL
    AND ues.activity_progress IN ('completed', 'submitted')
  GROUP BY ues.user_id
),
qualified AS (
  SELECT s.user_id
  FROM user_chapter_locking_statuses s
    LEFT JOIN chapter_points p ON p.user_id = s.user_id
  WHERE s.course_id = $1
    AND s.chapter_id = $2
    AND s.deleted_at IS NULL
    AND s.status IN ('unlocked', 'completed_and_locked')
    AND ROUND((COALESCE(p.score_given, 0)::float8 * 100)::numeric) >= $4::bigint
),
opened AS (
  UPDATE user_chapter_locking_statuses t
  SET status = 'unlocked'
  FROM qualified q
  WHERE t.user_id = q.user_id
    AND t.course_id = $1
    AND t.chapter_id = ANY($3)
    AND t.deleted_at IS NULL
    AND t.status = 'not_unlocked_yet'
    AND NOT t.locked_by_teacher
  RETURNING t.user_id,
    t.chapter_id
)
INSERT INTO chapter_lock_action_logs (
    actor_user_id,
    target_user_id,
    course_id,
    chapter_id,
    status
  )
SELECT NULL,
  user_id,
  $1,
  chapter_id,
  'unlocked'
FROM opened
            "#,
            course_id,
            chapter_id,
            &next_chapter_ids,
            points_needed_times_100,
        )
        .execute(&mut *conn)
        .await?
        .rows_affected();
    }
    Ok(opened)
}

/// The settings that decide when a course's chapters open. Load them before a save that may change
/// them and pass them to [`apply_unlock_settings_change`] after it.
#[derive(Debug, Clone, PartialEq)]
pub struct ChapterUnlockSettings {
    chapter_locking_enabled: bool,
    chapter_unlock_rule: ChapterUnlockRule,
    /// Each chapter's unlock override, else its module's percentage.
    unlock_points_percentages: HashMap<Uuid, Option<i32>>,
    /// `(module id, chapter id)` in opening order: which chapter gates which depends on it.
    chapter_order: Vec<(Uuid, Uuid)>,
}

impl ChapterUnlockSettings {
    pub async fn load(conn: &mut PgConnection, course_id: Uuid) -> ModelResult<Self> {
        let course = courses::get_course(conn, course_id).await?;
        let rows = sqlx::query!(
            r#"
SELECT c.id,
  c.course_module_id,
  COALESCE(
    c.unlock_points_percentage_override,
    cm.chapter_unlock_points_percentage
  ) AS unlock_points_percentage
FROM chapters c
  JOIN course_modules cm ON cm.id = c.course_module_id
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
        Ok(Self {
            chapter_locking_enabled: course.chapter_locking_enabled,
            chapter_unlock_rule: course.chapter_unlock_rule,
            unlock_points_percentages: rows
                .iter()
                .map(|row| (row.id, row.unlock_points_percentage))
                .collect(),
            chapter_order: rows
                .iter()
                .map(|row| (row.course_module_id, row.id))
                .collect(),
        })
    }

    /// The settings of `state`, which may be unsaved, such as an agent's staged changes.
    pub fn of_state(state: &CourseState) -> Self {
        Self {
            chapter_locking_enabled: state.settings.chapter_locking_enabled,
            chapter_unlock_rule: state.settings.chapter_unlock_rule,
            unlock_points_percentages: state
                .chapters
                .iter()
                .map(|chapter| (chapter.id, unlock_points_percentage(state, chapter)))
                .collect(),
            chapter_order: state
                .modules_in_order()
                .into_iter()
                .flat_map(|module| {
                    state
                        .chapters_in_order(module.id)
                        .into_iter()
                        .map(move |chapter| (module.id, chapter.id))
                })
                .collect(),
        }
    }

    fn opens_by_points(&self) -> bool {
        settings_open_by_points(self.chapter_locking_enabled, self.chapter_unlock_rule)
    }

    /// Whether going from `before` to these settings can open chapters for students who have
    /// already earned their points. Raising a requirement never closes anything, so only
    /// starting to open by points, lowering or removing a chapter's requirement, or removing,
    /// moving or reordering chapters counts. Added chapters have no stored statuses to open.
    fn may_open_more_than(&self, before: &Self) -> bool {
        if !self.opens_by_points() {
            return false;
        }
        if !before.opens_by_points() || self.chapters_moved_or_removed_since(before) {
            return true;
        }
        self.unlock_points_percentages
            .iter()
            .any(|(chapter_id, now)| {
                match (now, before.unlock_points_percentages.get(chapter_id)) {
                    (None, Some(Some(_))) => true,
                    (Some(now), Some(Some(was))) => now < was,
                    _ => false,
                }
            })
    }

    fn chapters_moved_or_removed_since(&self, before: &Self) -> bool {
        let now: HashSet<Uuid> = self.chapter_order.iter().map(|(_, id)| *id).collect();
        let was: HashSet<Uuid> = before.chapter_order.iter().map(|(_, id)| *id).collect();
        if !was.is_subset(&now) {
            return true;
        }
        let kept_now = self.chapter_order.iter().filter(|(_, id)| was.contains(id));
        !kept_now.eq(before.chapter_order.iter())
    }
}

/// Finishes a save that may have changed the course's unlock settings from `before`: when they
/// changed, refuses settings whose points requirements students could not reach (see
/// [`validate_unlock_settings`]) and opens the chapters the new settings open for students with
/// enough points. Call it at the end of the save's transaction, after every part of the save is
/// written.
pub async fn apply_unlock_settings_change(
    conn: &mut PgConnection,
    course_id: Uuid,
    before: &ChapterUnlockSettings,
) -> ModelResult<()> {
    let after = ChapterUnlockSettings::load(conn, course_id).await?;
    if after == *before {
        return Ok(());
    }
    validate_unlock_settings(conn, course_id).await?;
    if after.may_open_more_than(before) {
        open_chapters_by_points_for_course(conn, course_id).await?;
    }
    Ok(())
}

/// Errors with a [`ChapterUnlockRefusal`] if students could not reach the course's points
/// requirements for opening chapters: some exercise is reviewed by the teacher after locking (see
/// [`courses::chapter_unlock_conflicts`]), or the course opens chapters by points and a module with
/// points has no requirement (see [`course_modules::get_without_unlock_points_percentage`]).
pub async fn validate_unlock_settings(conn: &mut PgConnection, course_id: Uuid) -> ModelResult<()> {
    let course = courses::get_course(conn, course_id).await?;
    let conflicts = courses::chapter_unlock_conflicts(conn, course_id).await?;
    let modules_without_percentage = if opens_by_points(&course) {
        course_modules::get_without_unlock_points_percentage(conn, course_id)
            .await?
            .into_iter()
            .map(|module| module.name)
            .collect()
    } else {
        Vec::new()
    };
    unlock_settings_result(
        opens_by_points(&course),
        &conflicts,
        &modules_without_percentage,
    )
}

/// What [`validate_staged_unlock_settings`] needs to know of an exercise. Agents can't change it.
#[derive(Debug, Clone, PartialEq)]
pub struct ExerciseUnlockFacts {
    pub name: String,
    pub score_maximum: i32,
    pub teacher_reviews_answer_after_locking: bool,
}

impl From<&CmsPageExercise> for ExerciseUnlockFacts {
    fn from(exercise: &CmsPageExercise) -> Self {
        Self {
            name: exercise.name.clone(),
            score_maximum: exercise.score_maximum,
            teacher_reviews_answer_after_locking: exercise.teacher_reviews_answer_after_locking,
        }
    }
}

/// The facts of the course's saved exercises, by id.
pub async fn load_exercise_unlock_facts(
    conn: &mut PgConnection,
    course_id: Uuid,
) -> ModelResult<HashMap<Uuid, ExerciseUnlockFacts>> {
    let rows = sqlx::query!(
        "
SELECT id,
  name,
  score_maximum,
  teacher_reviews_answer_after_locking
FROM exercises
WHERE course_id = $1
  AND deleted_at IS NULL
        ",
        course_id
    )
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| {
            (
                row.id,
                ExerciseUnlockFacts {
                    name: row.name,
                    score_maximum: row.score_maximum,
                    teacher_reviews_answer_after_locking: row.teacher_reviews_answer_after_locking,
                },
            )
        })
        .collect())
}

/// [`validate_unlock_settings`] for a course state that isn't saved, such as an agent's staged
/// changes, where exercises are placed by the pages that hold their blocks. `exercises` has the
/// facts of those exercises by id; an exercise it lacks counts as worth nothing and not reviewed
/// by the teacher.
pub fn validate_staged_unlock_settings(
    state: &CourseState,
    exercises: &HashMap<Uuid, ExerciseUnlockFacts>,
) -> ModelResult<()> {
    let settings = &state.settings;
    let opens_by_points = settings_open_by_points(
        settings.chapter_locking_enabled,
        settings.chapter_unlock_rule,
    );
    let needs_points = settings.chapter_locking_enabled
        && (opens_by_points
            || state
                .chapters
                .iter()
                .any(|chapter| unlock_points_percentage(state, chapter).is_some_and(|p| p > 0)));
    let mut chapter_exercises: HashMap<Uuid, Vec<(Uuid, &ExerciseUnlockFacts)>> = HashMap::new();
    for (exercise_id, page_id) in state.exercise_page_ids() {
        if let (Some(chapter_id), Some(facts)) = (
            state.page(page_id).and_then(|page| page.chapter_id),
            exercises.get(&exercise_id),
        ) {
            chapter_exercises
                .entry(chapter_id)
                .or_default()
                .push((exercise_id, facts));
        }
    }
    let mut conflicts = Vec::new();
    if needs_points {
        for chapter in &state.chapters {
            for (exercise_id, facts) in chapter_exercises.get(&chapter.id).into_iter().flatten() {
                if facts.teacher_reviews_answer_after_locking {
                    conflicts.push(ChapterUnlockConflict {
                        exercise_id: *exercise_id,
                        exercise_name: facts.name.clone(),
                        chapter_number: chapter.chapter_number,
                        chapter_name: chapter.name.clone(),
                    });
                }
            }
        }
        conflicts.sort_by(|a, b| {
            (a.chapter_number, &a.exercise_name).cmp(&(b.chapter_number, &b.exercise_name))
        });
    }
    let mut modules_without_percentage = Vec::new();
    if opens_by_points {
        for module in state.modules_in_order() {
            let is_missing = state.chapters_in_order(module.id).iter().any(|chapter| {
                unlock_points_percentage(state, chapter).is_none()
                    && chapter_exercises
                        .get(&chapter.id)
                        .into_iter()
                        .flatten()
                        .map(|(_, facts)| facts.score_maximum)
                        .sum::<i32>()
                        > 0
            });
            if is_missing {
                modules_without_percentage.push(module.name.clone());
            }
        }
    }
    unlock_settings_result(opens_by_points, &conflicts, &modules_without_percentage)
}

/// The chapter's unlock override, else its module's percentage.
fn unlock_points_percentage(state: &CourseState, chapter: &ChapterSnapshot) -> Option<i32> {
    chapter.unlock_points_percentage_override.or_else(|| {
        state
            .modules
            .iter()
            .find(|module| module.id == chapter.course_module_id)
            .and_then(|module| module.chapter_unlock_points_percentage)
    })
}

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
    /// These saved exercises are reviewed by the teacher after locking in a course whose chapters
    /// need points to open.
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
                "This course needs points to open chapters, so its exercises can't be reviewed by the teacher after locking. Those answers would get points only after the review, so students could not reach the requirement. Turn off review after locking in these exercises: {}.",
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
        ModelError::new(ModelErrorType::ChapterUnlockRefused(refusal), message, None)
    }
}

/// The refusal for `conflicts` and for the modules, by name, that need a points percentage.
fn unlock_settings_result(
    opens_by_points: bool,
    conflicts: &[ChapterUnlockConflict],
    modules_without_percentage: &[Option<String>],
) -> ModelResult<()> {
    if !conflicts.is_empty() {
        let conflicts = conflicts.to_vec();
        return Err(if opens_by_points {
            ChapterUnlockRefusal::OpenByPointsWithReviewedExercises(conflicts)
        } else {
            ChapterUnlockRefusal::DoneRequiresPointsWithReviewedExercises(conflicts)
        }
        .into());
    }
    if !modules_without_percentage.is_empty() {
        return Err(ChapterUnlockRefusal::ModulesWithoutUnlockPercentage(
            modules_without_percentage.to_vec(),
        )
        .into());
    }
    Ok(())
}

/// The refusal for saving exercises the teacher reviews after locking in a course whose chapters
/// need points to open.
pub fn exercises_reviewed_after_locking_error(conflicts: &[ChapterUnlockConflict]) -> ModelError {
    ChapterUnlockRefusal::ReviewedExercisesInPointsCourse(conflicts.to_vec()).into()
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{chapters::NewChapter, pages::NewPage, test_helper::*};

    struct PointsCourse {
        course: Uuid,
        base_module: Uuid,
        /// Base module chapters 1–3, then the additional module's chapter.
        chapters: Vec<Uuid>,
        /// One exercise worth 10 points per chapter, in the same order.
        exercises: Vec<Uuid>,
    }

    /// A course that opens chapters by points at 50 %, with three base module chapters and one
    /// additional module chapter, each with one exercise worth 10 points, and `user` started on it.
    async fn points_course(
        conn: &mut PgConnection,
        course: Uuid,
        additional_module: Uuid,
        user: Uuid,
    ) -> PointsCourse {
        let base_module = course_modules::get_default_by_course_id(conn, course)
            .await
            .unwrap()
            .id;
        let mut chapters = vec![];
        let mut exercises = vec![];
        for (chapter_number, module) in [
            (1, base_module),
            (2, base_module),
            (3, base_module),
            (4, additional_module),
        ] {
            let chapter = chapters::insert(
                conn,
                PKeyPolicy::Generate,
                &NewChapter {
                    name: format!("Chapter {chapter_number}"),
                    color: None,
                    course_id: course,
                    chapter_number,
                    front_page_id: None,
                    opens_at: None,
                    deadline: None,
                    course_module_id: Some(module),
                    unlock_points_percentage_override: None,
                    completion_points_percentage_override: None,
                },
            )
            .await
            .unwrap();
            let page = crate::pages::insert_page(
                conn,
                NewPage {
                    exercises: vec![],
                    exercise_slides: vec![],
                    exercise_tasks: vec![],
                    content: vec![],
                    url_path: format!("/chapter-{chapter_number}/page"),
                    title: "page".to_string(),
                    course_id: Some(course),
                    exam_id: None,
                    chapter_id: Some(chapter),
                    front_page_of_chapter_id: None,
                    content_search_language: None,
                    hidden: false,
                },
                user,
                |_, _, _, _| unimplemented!(),
                |_| unimplemented!(),
            )
            .await
            .unwrap()
            .id;
            let exercise = crate::exercises::insert(
                conn,
                PKeyPolicy::Generate,
                course,
                "exercise",
                page,
                chapter,
                0,
            )
            .await
            .unwrap();
            sqlx::query(
                "UPDATE exercises SET score_maximum = 10, teacher_reviews_answer_after_locking = FALSE WHERE id = $1",
            )
            .bind(exercise)
            .execute(&mut *conn)
            .await
            .unwrap();
            chapters.push(chapter);
            exercises.push(exercise);
        }
        sqlx::query(
            "UPDATE course_modules SET chapter_unlock_points_percentage = 50 WHERE course_id = $1",
        )
        .bind(course)
        .execute(&mut *conn)
        .await
        .unwrap();
        sqlx::query(
            "UPDATE courses SET chapter_locking_enabled = TRUE, chapter_unlock_rule = 'points_in_previous' WHERE id = $1",
        )
        .bind(course)
        .execute(&mut *conn)
        .await
        .unwrap();
        user_chapter_locking_statuses::init_for_users(conn, course, &[user])
            .await
            .unwrap();
        PointsCourse {
            course,
            base_module,
            chapters,
            exercises,
        }
    }

    async fn give_points(
        conn: &mut PgConnection,
        setup: &PointsCourse,
        user: Uuid,
        exercise: Uuid,
        points: f32,
    ) -> Vec<Uuid> {
        sqlx::query(
            "
INSERT INTO user_exercise_states (user_id, exercise_id, course_id, score_given, activity_progress)
VALUES ($1, $2, $3, $4, 'completed')
            ",
        )
        .bind(user)
        .bind(exercise)
        .bind(setup.course)
        .bind(points)
        .execute(&mut *conn)
        .await
        .unwrap();
        let course = courses::get_course(conn, setup.course).await.unwrap();
        open_chapters_by_points_if_met(conn, &course, user)
            .await
            .unwrap()
    }

    async fn status(conn: &mut PgConnection, user: Uuid, chapter: Uuid) -> ChapterLockingStatus {
        user_chapter_locking_statuses::get_or_init_status(conn, user, chapter, None, None)
            .await
            .unwrap()
            .unwrap()
    }

    #[tokio::test]
    async fn points_open_the_next_chapter_once_met() {
        insert_data!(:tx, :user, :org, :course, instance: _instance, :course_module);
        let setup = points_course(tx.as_mut(), course, course_module.id, user).await;
        assert_eq!(
            status(tx.as_mut(), user, setup.chapters[0]).await,
            ChapterLockingStatus::Unlocked
        );

        let opened = give_points(tx.as_mut(), &setup, user, setup.exercises[0], 4.0).await;
        assert!(opened.is_empty());
        assert_eq!(
            status(tx.as_mut(), user, setup.chapters[1]).await,
            ChapterLockingStatus::NotUnlockedYet
        );

        sqlx::query("UPDATE user_exercise_states SET score_given = 5 WHERE exercise_id = $1")
            .bind(setup.exercises[0])
            .execute(&mut **tx.as_mut())
            .await
            .unwrap();
        let course = courses::get_course(tx.as_mut(), setup.course)
            .await
            .unwrap();
        let opened = open_chapters_by_points_if_met(tx.as_mut(), &course, user)
            .await
            .unwrap();
        assert_eq!(opened, vec![setup.chapters[1]]);
        let system_logs: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM chapter_lock_action_logs WHERE target_user_id = $1 AND chapter_id = $2 AND actor_user_id IS NULL",
        )
        .bind(user)
        .bind(setup.chapters[1])
        .fetch_one(&mut **tx.as_mut())
        .await
        .unwrap();
        assert_eq!(system_logs, 1);
    }

    #[tokio::test]
    async fn chapters_a_teacher_closed_stay_closed() {
        insert_data!(:tx, :user, :org, :course, instance: _instance, :course_module);
        let setup = points_course(tx.as_mut(), course, course_module.id, user).await;
        user_chapter_locking_statuses::set_status_by_teacher(
            tx.as_mut(),
            user,
            setup.chapters[1],
            setup.course,
            ChapterLockingStatus::NotUnlockedYet,
        )
        .await
        .unwrap();

        let opened = give_points(tx.as_mut(), &setup, user, setup.exercises[0], 10.0).await;
        assert!(opened.is_empty());
        assert_eq!(
            status(tx.as_mut(), user, setup.chapters[1]).await,
            ChapterLockingStatus::NotUnlockedYet
        );
    }

    #[tokio::test]
    async fn chapter_without_requirement_passes_through() {
        insert_data!(:tx, :user, :org, :course, instance: _instance, :course_module);
        let setup = points_course(tx.as_mut(), course, course_module.id, user).await;
        sqlx::query("UPDATE chapters SET unlock_points_percentage_override = 0 WHERE id = $1")
            .bind(setup.chapters[1])
            .execute(&mut **tx.as_mut())
            .await
            .unwrap();

        let opened = give_points(tx.as_mut(), &setup, user, setup.exercises[0], 5.0).await;
        assert_eq!(opened, vec![setup.chapters[1], setup.chapters[2]]);
    }

    #[tokio::test]
    async fn last_base_chapter_opens_additional_modules() {
        insert_data!(:tx, :user, :org, :course, instance: _instance, :course_module);
        let setup = points_course(tx.as_mut(), course, course_module.id, user).await;
        give_points(tx.as_mut(), &setup, user, setup.exercises[0], 5.0).await;
        let opened = give_points(tx.as_mut(), &setup, user, setup.exercises[1], 5.0).await;
        assert_eq!(opened, vec![setup.chapters[2]]);

        let opened = give_points(tx.as_mut(), &setup, user, setup.exercises[2], 5.0).await;
        assert_eq!(opened, vec![setup.chapters[3]]);
    }

    #[tokio::test]
    async fn lowering_the_requirement_opens_chapters_for_qualifying_students() {
        insert_data!(:tx, :user, :org, :course, instance: _instance, :course_module);
        let setup = points_course(tx.as_mut(), course, course_module.id, user).await;
        sqlx::query(
            "UPDATE course_modules SET chapter_unlock_points_percentage = 80 WHERE id = $1",
        )
        .bind(setup.base_module)
        .execute(&mut **tx.as_mut())
        .await
        .unwrap();
        give_points(tx.as_mut(), &setup, user, setup.exercises[0], 5.0).await;
        give_points(tx.as_mut(), &setup, user, setup.exercises[1], 5.0).await;
        assert_eq!(
            status(tx.as_mut(), user, setup.chapters[1]).await,
            ChapterLockingStatus::NotUnlockedYet
        );

        let before = ChapterUnlockSettings::load(tx.as_mut(), setup.course)
            .await
            .unwrap();
        sqlx::query(
            "UPDATE course_modules SET chapter_unlock_points_percentage = 50 WHERE id = $1",
        )
        .bind(setup.base_module)
        .execute(&mut **tx.as_mut())
        .await
        .unwrap();
        apply_unlock_settings_change(tx.as_mut(), setup.course, &before)
            .await
            .unwrap();

        // Chapter 2's points were already enough, so chapter 3 opens in the same pass.
        for chapter in &setup.chapters[1..3] {
            assert_eq!(
                status(tx.as_mut(), user, *chapter).await,
                ChapterLockingStatus::Unlocked
            );
        }
        assert_eq!(
            status(tx.as_mut(), user, setup.chapters[3]).await,
            ChapterLockingStatus::NotUnlockedYet
        );
    }

    #[tokio::test]
    async fn deleting_a_chapter_opens_what_it_held_back() {
        insert_data!(:tx, :user, :org, :course, instance: _instance, :course_module);
        let setup = points_course(tx.as_mut(), course, course_module.id, user).await;
        give_points(tx.as_mut(), &setup, user, setup.exercises[0], 5.0).await;
        assert_eq!(
            status(tx.as_mut(), user, setup.chapters[2]).await,
            ChapterLockingStatus::NotUnlockedYet
        );

        chapters::delete_chapter(
            tx.as_mut(),
            setup.chapters[1],
            crate::entity_history::HistoryAuthor::user(user),
        )
        .await
        .unwrap();

        assert_eq!(
            status(tx.as_mut(), user, setup.chapters[2]).await,
            ChapterLockingStatus::Unlocked
        );
    }

    #[tokio::test]
    async fn moving_a_chapter_away_opens_what_it_held_back() {
        insert_data!(:tx, :user, :org, :course, instance: _instance, :course_module);
        let setup = points_course(tx.as_mut(), course, course_module.id, user).await;
        give_points(tx.as_mut(), &setup, user, setup.exercises[0], 5.0).await;

        let before = ChapterUnlockSettings::load(tx.as_mut(), setup.course)
            .await
            .unwrap();
        sqlx::query("UPDATE chapters SET course_module_id = $1 WHERE id = $2")
            .bind(course_module.id)
            .bind(setup.chapters[1])
            .execute(&mut **tx.as_mut())
            .await
            .unwrap();
        apply_unlock_settings_change(tx.as_mut(), setup.course, &before)
            .await
            .unwrap();

        assert_eq!(
            status(tx.as_mut(), user, setup.chapters[2]).await,
            ChapterLockingStatus::Unlocked
        );
    }

    #[tokio::test]
    async fn derived_statuses_match_initialized_ones() {
        insert_data!(:tx, :user, :org, :course, instance: _instance, :course_module);
        let setup = points_course(tx.as_mut(), course, course_module.id, user).await;
        sqlx::query(
            "
INSERT INTO user_exercise_states (user_id, exercise_id, course_id, score_given, activity_progress)
VALUES ($1, $2, $3, 10, 'completed')
            ",
        )
        .bind(user)
        .bind(setup.exercises[0])
        .bind(setup.course)
        .execute(&mut **tx.as_mut())
        .await
        .unwrap();

        let derived =
            user_chapter_locking_statuses::get_or_derive_all_for_course(tx.as_mut(), user, course)
                .await
                .unwrap();
        assert_eq!(
            derived.get(&setup.chapters[1]),
            Some(&ChapterLockingStatus::Unlocked)
        );
        let initialized: HashMap<Uuid, ChapterLockingStatus> =
            user_chapter_locking_statuses::get_or_init_all_for_course(tx.as_mut(), user, course)
                .await
                .unwrap()
                .into_iter()
                .map(|s| (s.chapter_id, s.status))
                .collect();
        assert_eq!(derived, initialized);
    }

    #[tokio::test]
    async fn teacher_reviewed_exercises_block_opening_by_points() {
        insert_data!(:tx, :user, :org, :course, instance: _instance, :course_module);
        let setup = points_course(tx.as_mut(), course, course_module.id, user).await;
        sqlx::query("UPDATE courses SET chapter_unlock_rule = 'lock_previous' WHERE id = $1")
            .bind(setup.course)
            .execute(&mut **tx.as_mut())
            .await
            .unwrap();
        sqlx::query("UPDATE course_modules SET chapter_unlock_points_percentage = NULL WHERE course_id = $1")
            .bind(setup.course)
            .execute(&mut **tx.as_mut())
            .await
            .unwrap();
        sqlx::query(
            "UPDATE exercises SET teacher_reviews_answer_after_locking = TRUE WHERE id = $1",
        )
        .bind(setup.exercises[1])
        .execute(&mut **tx.as_mut())
        .await
        .unwrap();
        assert!(
            courses::chapter_unlock_conflicts(tx.as_mut(), setup.course)
                .await
                .unwrap()
                .is_empty()
        );

        let before = ChapterUnlockSettings::load(tx.as_mut(), setup.course)
            .await
            .unwrap();
        sqlx::query("UPDATE courses SET chapter_unlock_rule = 'points_in_previous' WHERE id = $1")
            .bind(setup.course)
            .execute(&mut **tx.as_mut())
            .await
            .unwrap();
        let conflicts = courses::chapter_unlock_conflicts(tx.as_mut(), setup.course)
            .await
            .unwrap();
        assert_eq!(conflicts.len(), 1);
        assert_eq!(conflicts[0].exercise_id, setup.exercises[1]);
        let error = apply_unlock_settings_change(tx.as_mut(), setup.course, &before)
            .await
            .unwrap_err();
        assert!(
            matches!(
                error.error_type(),
                ModelErrorType::ChapterUnlockRefused(
                    ChapterUnlockRefusal::OpenByPointsWithReviewedExercises(conflicts)
                ) if conflicts.len() == 1
            ),
            "{error}"
        );
    }
}
