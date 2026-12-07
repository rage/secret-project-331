use std::collections::{HashMap, HashSet};

use super::{ChapterOpeningOrder, opens_by_points};
use crate::{
    chapter_lock_action_logs,
    courses::{ChapterUnlockRule, Course},
    prelude::*,
    user_chapter_locking_statuses::{self, ChapterLockState, ChapterLockingStatus},
    user_exercise_states::{self, UserChapterStanding},
};

/// How many students' standings [`open_chapters_by_points_for_users`] loads at a time.
const USERS_PER_BATCH: usize = 500;

/// The chapters the user's points open in `points_in_previous`, given their statuses: the starting
/// chapters, and the chapters after each open chapter whose requirement the user meets, which may
/// in turn open more. A completed chapter opens others only through a requirement of its own, as a
/// teacher may have marked it done before the user reached it. Chapters a teacher closed neither
/// open nor open others; chapters already open are not returned.
pub(crate) fn chapters_opened_by_points<'a>(
    order: &ChapterOpeningOrder,
    standings: impl IntoIterator<Item = &'a UserChapterStanding>,
    states: &HashMap<Uuid, ChapterLockState>,
) -> Vec<Uuid> {
    let standings: HashMap<Uuid, &UserChapterStanding> =
        standings.into_iter().map(|s| (s.chapter_id, s)).collect();
    let can_open = |chapter_id: &Uuid| {
        states
            .get(chapter_id)
            .is_none_or(ChapterLockState::can_be_opened_automatically)
    };
    let mut open: HashSet<Uuid> = states
        .iter()
        .filter(|(_, state)| {
            state.status != ChapterLockingStatus::NotUnlockedYet && !state.locked_by_teacher
        })
        .map(|(chapter_id, _)| *chapter_id)
        .collect();
    let mut opened = Vec::new();
    for chapter_id in order.first_chapters(ChapterUnlockRule::PointsInPrevious) {
        if can_open(&chapter_id) && open.insert(chapter_id) {
            opened.push(chapter_id);
        }
    }
    for chapter_id in order.chapter_ids() {
        let requirement_met = standings
            .get(&chapter_id)
            .is_none_or(|standing| standing.meets_unlock_requirement());
        let is_completed = states
            .get(&chapter_id)
            .is_some_and(|state| state.status == ChapterLockingStatus::CompletedAndLocked);
        if !open.contains(&chapter_id)
            || !requirement_met
            || (is_completed
                && !order.holds_back_next(chapter_id, ChapterUnlockRule::PointsInPrevious))
        {
            continue;
        }
        for next in
            order.chapters_opened_after(chapter_id, ChapterUnlockRule::PointsInPrevious, false)
        {
            if can_open(&next) && open.insert(next) {
                opened.push(next);
            }
        }
    }
    opened
}

/// Whether automatic opening may open any of the chapters.
pub(crate) fn has_chapters_to_open(states: &HashMap<Uuid, ChapterLockState>) -> bool {
    states
        .values()
        .any(ChapterLockState::can_be_opened_automatically)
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
    let standings =
        user_exercise_states::get_user_chapter_standings(conn, &[course.id], &[user_id], None)
            .await?;
    let opened = open_for_users(conn, course.id, &order, &standings, &states).await?;
    Ok(opened
        .into_iter()
        .map(|(_, chapter_id)| chapter_id)
        .collect())
}

/// [`open_chapters_by_points_if_met`] for the given users who have stored statuses in the course;
/// the others start chapter locking on their next read of their statuses. For views that show
/// stored statuses, which are otherwise settled only on each user's own reads. `order` is the
/// course's, and `standings` must hold the users' standings in the course.
pub async fn open_chapters_by_points_for_users(
    conn: &mut PgConnection,
    course: &Course,
    order: &ChapterOpeningOrder,
    standings: &[UserChapterStanding],
    user_ids: &[Uuid],
) -> ModelResult<()> {
    if !opens_by_points(course) || user_ids.is_empty() {
        return Ok(());
    }
    for batch in user_ids.chunks(USERS_PER_BATCH) {
        let mut states = states_by_user(
            user_chapter_locking_statuses::get_all_for_users_and_course(conn, course.id, batch)
                .await?,
        );
        // As settling would, a chapter without a status counts as `not_unlocked_yet`.
        for user_states in states.values_mut() {
            for chapter_id in order.chapter_ids() {
                user_states
                    .entry(chapter_id)
                    .or_insert(ChapterLockState::NOT_UNLOCKED_YET);
            }
        }
        open_for_users(conn, course.id, order, standings, &states).await?;
    }
    Ok(())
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

/// Opens and logs the chapters each user's points open, given their stored statuses and
/// `standings` in the course. Returns the opened `(user id, chapter id)` pairs.
async fn open_for_users(
    conn: &mut PgConnection,
    course_id: Uuid,
    order: &ChapterOpeningOrder,
    standings: &[UserChapterStanding],
    states_by_user: &HashMap<Uuid, HashMap<Uuid, ChapterLockState>>,
) -> ModelResult<Vec<(Uuid, Uuid)>> {
    let mut standings_by_user: HashMap<Uuid, Vec<&UserChapterStanding>> = HashMap::new();
    for standing in standings {
        standings_by_user
            .entry(standing.user_id)
            .or_default()
            .push(standing);
    }
    let to_open: Vec<(Uuid, Uuid)> = states_by_user
        .iter()
        .filter(|(_, states)| has_chapters_to_open(states))
        .flat_map(|(user_id, states)| {
            let user_id = *user_id;
            let standings = standings_by_user
                .get(&user_id)
                .into_iter()
                .flatten()
                .copied();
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
