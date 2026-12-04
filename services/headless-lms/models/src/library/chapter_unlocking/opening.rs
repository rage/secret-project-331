use std::collections::{HashMap, HashSet};

use super::{ChapterOpeningOrder, opens_by_points};
use crate::{
    chapter_lock_action_logs,
    courses::{self, ChapterUnlockRule, Course},
    prelude::*,
    user_chapter_locking_statuses::{self, ChapterLockState, ChapterLockingStatus},
    user_exercise_states::{self, UserChapterStanding},
};

/// How many students' standings [`open_chapters_by_points_for_course`] loads at a time.
const USERS_PER_BATCH: usize = 500;

/// The chapters the user's points open in `points_in_previous`, given their statuses: every open
/// chapter whose requirement the user meets opens the chapters after it, which may in turn open
/// more. Chapters a teacher closed, and chapters that are open already, are not returned.
pub(super) fn chapters_opened_by_points(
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

fn has_chapters_to_open(states: &HashMap<Uuid, ChapterLockState>) -> bool {
    states
        .values()
        .any(ChapterLockState::can_be_opened_automatically)
}

/// The chapters the user's points would open, without storing anything; empty unless the course
/// opens chapters by points. `states` are the user's statuses, stored or derived; `order` is the
/// course's, loaded when `None`.
pub async fn chapters_to_open_by_points(
    conn: &mut PgConnection,
    course: &Course,
    user_id: Uuid,
    states: &HashMap<Uuid, ChapterLockState>,
    order: Option<&ChapterOpeningOrder>,
) -> ModelResult<Vec<Uuid>> {
    if !opens_by_points(course) || !has_chapters_to_open(states) {
        return Ok(Vec::new());
    }
    let loaded;
    let order = match order {
        Some(order) => order,
        None => {
            loaded = ChapterOpeningOrder::load(conn, course.id).await?;
            &loaded
        }
    };
    let standings =
        user_exercise_states::get_user_chapter_standings(conn, &[course.id], &[user_id], None)
            .await?;
    Ok(chapters_opened_by_points(order, &standings, states))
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
    let states = states_by_user(
        user_chapter_locking_statuses::get_all_for_user_and_course(conn, user_id, course.id)
            .await?,
    );
    if !states.values().any(has_chapters_to_open) {
        return Ok(Vec::new());
    }
    let order = ChapterOpeningOrder::load(conn, course.id).await?;
    let opened = open_for_users(conn, course.id, &order, &states).await?;
    Ok(opened
        .into_iter()
        .map(|(_, chapter_id)| chapter_id)
        .collect())
}

/// [`open_chapters_by_points_if_met`] for every student of the course with a chapter left to open.
/// Returns how many statuses were opened. Only students with stored statuses are considered; the
/// others start chapter locking on their next read of their statuses.
pub async fn open_chapters_by_points_for_course(
    conn: &mut PgConnection,
    course_id: Uuid,
) -> ModelResult<usize> {
    let course = courses::get_course(conn, course_id).await?;
    if !opens_by_points(&course) {
        return Ok(0);
    }
    let user_ids =
        user_chapter_locking_statuses::get_user_ids_with_chapters_to_open(conn, course_id).await?;
    if user_ids.is_empty() {
        return Ok(0);
    }
    let order = ChapterOpeningOrder::load(conn, course_id).await?;
    let mut opened = 0;
    for batch in user_ids.chunks(USERS_PER_BATCH) {
        let states = states_by_user(
            user_chapter_locking_statuses::get_all_for_users_and_course(conn, course_id, batch)
                .await?,
        );
        opened += open_for_users(conn, course_id, &order, &states)
            .await?
            .len();
    }
    Ok(opened)
}

fn states_by_user(
    statuses: Vec<user_chapter_locking_statuses::UserChapterLockingStatus>,
) -> HashMap<Uuid, HashMap<Uuid, ChapterLockState>> {
    let mut states: HashMap<Uuid, HashMap<Uuid, ChapterLockState>> = HashMap::new();
    for status in &statuses {
        states
            .entry(status.user_id)
            .or_default()
            .insert(status.chapter_id, ChapterLockState::from(status));
    }
    states
}

/// Opens and logs the chapters each user's points open, given their stored statuses. Returns the
/// opened `(user id, chapter id)` pairs.
async fn open_for_users(
    conn: &mut PgConnection,
    course_id: Uuid,
    order: &ChapterOpeningOrder,
    states_by_user: &HashMap<Uuid, HashMap<Uuid, ChapterLockState>>,
) -> ModelResult<Vec<(Uuid, Uuid)>> {
    let users: Vec<(Uuid, &HashMap<Uuid, ChapterLockState>)> = states_by_user
        .iter()
        .filter(|(_, states)| has_chapters_to_open(states))
        .map(|(user_id, states)| (*user_id, states))
        .collect();
    if users.is_empty() {
        return Ok(Vec::new());
    }
    let mut standings_by_user: HashMap<Uuid, Vec<UserChapterStanding>> = HashMap::new();
    let user_ids: Vec<Uuid> = users.iter().map(|(user_id, _)| *user_id).collect();
    for standing in
        user_exercise_states::get_user_chapter_standings(conn, &[course_id], &user_ids, None)
            .await?
    {
        standings_by_user
            .entry(standing.user_id)
            .or_default()
            .push(standing);
    }
    let to_open: Vec<(Uuid, Uuid)> = users
        .into_iter()
        .flat_map(|(user_id, states)| {
            let standings = standings_by_user
                .get(&user_id)
                .map(Vec::as_slice)
                .unwrap_or_default();
            chapters_opened_by_points(order, standings, states)
                .into_iter()
                .map(move |chapter_id| (user_id, chapter_id))
        })
        .collect();
    let opened =
        user_chapter_locking_statuses::open_chapters_for_users(conn, course_id, &to_open).await?;
    chapter_lock_action_logs::insert_opened_by_system(conn, course_id, &opened).await?;
    Ok(opened)
}
