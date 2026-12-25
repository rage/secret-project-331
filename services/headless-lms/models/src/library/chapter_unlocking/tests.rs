use std::collections::HashMap;

use super::*;
use crate::{
    chapters::{self, NewChapter},
    course_modules, courses,
    library::grading,
    pages::NewPage,
    test_helper::*,
    user_chapter_locking_statuses::{self, ChapterLockingStatus},
};

/// Runs `sql`, bound to `id`, as a save that may change when chapters open.
async fn save(
    conn: &mut PgConnection,
    course: Uuid,
    sql: &'static str,
    id: Uuid,
) -> ModelResult<()> {
    with_unlock_settings_change(conn, course, async |conn: &mut PgConnection| {
        sqlx::query(sql).bind(id).execute(&mut *conn).await?;
        ModelResult::Ok(())
    })
    .await
}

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
        let (chapter, exercise) = add_chapter(conn, course, module, chapter_number, user).await;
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

/// A chapter with one page and one exercise worth 10 points. Returns the chapter and exercise.
async fn add_chapter(
    conn: &mut PgConnection,
    course: Uuid,
    module: Uuid,
    chapter_number: i32,
    user: Uuid,
) -> (Uuid, Uuid) {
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
    (chapter, exercise)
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
    sqlx::query("UPDATE course_modules SET chapter_unlock_points_percentage = 80 WHERE id = $1")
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

    save(
        tx.as_mut(),
        setup.course,
        "UPDATE course_modules SET chapter_unlock_points_percentage = 50 WHERE id = $1",
        setup.base_module,
    )
    .await
    .unwrap();
    assert_eq!(
        status(tx.as_mut(), user, setup.chapters[1]).await,
        ChapterLockingStatus::NotUnlockedYet
    );

    // Chapter 2's points were already enough, so chapter 3 opens in the same pass.
    for chapter in &setup.chapters[1..3] {
        assert_eq!(
            settled_status(tx.as_mut(), setup.course, user, *chapter).await,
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
        settled_status(tx.as_mut(), setup.course, user, setup.chapters[2]).await,
        ChapterLockingStatus::Unlocked
    );
}

#[tokio::test]
async fn moving_a_chapter_away_opens_what_it_held_back() {
    insert_data!(:tx, :user, :org, :course, instance: _instance, :course_module);
    let setup = points_course(tx.as_mut(), course, course_module.id, user).await;
    give_points(tx.as_mut(), &setup, user, setup.exercises[0], 5.0).await;

    with_unlock_settings_change(
        tx.as_mut(),
        setup.course,
        async |conn: &mut PgConnection| {
            sqlx::query("UPDATE chapters SET course_module_id = $1 WHERE id = $2")
                .bind(course_module.id)
                .bind(setup.chapters[1])
                .execute(&mut *conn)
                .await?;
            ModelResult::Ok(())
        },
    )
    .await
    .unwrap();

    assert_eq!(
        settled_status(tx.as_mut(), setup.course, user, setup.chapters[2]).await,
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

    let course_row = crate::courses::get_course(tx.as_mut(), course)
        .await
        .unwrap();
    let derived =
        user_chapter_locking_statuses::get_or_derive_all_for_course(tx.as_mut(), user, &course_row)
            .await
            .unwrap();
    assert_eq!(
        derived.get(&setup.chapters[1]),
        Some(&ChapterLockingStatus::Unlocked)
    );
    let initialized: HashMap<Uuid, ChapterLockingStatus> =
        user_chapter_locking_statuses::get_or_init_all_for_course(tx.as_mut(), user, &course_row)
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
    sqlx::query(
        "UPDATE course_modules SET chapter_unlock_points_percentage = NULL WHERE course_id = $1",
    )
    .bind(setup.course)
    .execute(&mut **tx.as_mut())
    .await
    .unwrap();
    sqlx::query("UPDATE exercises SET teacher_reviews_answer_after_locking = TRUE WHERE id = $1")
        .bind(setup.exercises[1])
        .execute(&mut **tx.as_mut())
        .await
        .unwrap();
    assert!(
        UnlockValidationInput::load(tx.as_mut(), setup.course)
            .await
            .unwrap()
            .reviewed_exercise_conflicts()
            .is_empty()
    );

    let error = save(
        tx.as_mut(),
        setup.course,
        "UPDATE courses SET chapter_unlock_rule = 'points_in_previous' WHERE id = $1",
        setup.course,
    )
    .await
    .unwrap_err();
    assert!(
        matches!(
            error.error_type(),
            ModelErrorType::ChapterUnlockRefused(
                ChapterUnlockRefusal::OpenByPointsWithReviewedExercises(conflicts)
            ) if conflicts.len() == 1 && conflicts[0].exercise_id == setup.exercises[1]
        ),
        "{error}"
    );
}

#[tokio::test]
async fn points_shown_as_enough_open_chapters_on_every_path() {
    insert_data!(:tx, :user, :org, :course, instance: _instance, :course_module);
    let setup = points_course(tx.as_mut(), course, course_module.id, user).await;
    sqlx::query("UPDATE course_modules SET chapter_unlock_points_percentage = 80 WHERE id = $1")
        .bind(setup.base_module)
        .execute(&mut **tx.as_mut())
        .await
        .unwrap();
    // 4.995 shows as 5.00, half of the chapter's 10 points.
    give_points(tx.as_mut(), &setup, user, setup.exercises[0], 4.995).await;
    assert_eq!(
        status(tx.as_mut(), user, setup.chapters[1]).await,
        ChapterLockingStatus::NotUnlockedYet
    );

    save(
        tx.as_mut(),
        setup.course,
        "UPDATE course_modules SET chapter_unlock_points_percentage = 50 WHERE id = $1",
        setup.base_module,
    )
    .await
    .unwrap();
    assert_eq!(
        settled_status(tx.as_mut(), setup.course, user, setup.chapters[1]).await,
        ChapterLockingStatus::Unlocked
    );

    let opened = give_points(tx.as_mut(), &setup, user, setup.exercises[1], 4.995).await;
    assert_eq!(opened, vec![setup.chapters[2]]);
}

#[tokio::test]
async fn deleting_a_page_opens_what_its_exercises_held_back() {
    insert_data!(:tx, :user, :org, :course, instance: _instance, :course_module);
    let setup = points_course(tx.as_mut(), course, course_module.id, user).await;
    give_points(tx.as_mut(), &setup, user, setup.exercises[0], 5.0).await;
    assert_eq!(
        status(tx.as_mut(), user, setup.chapters[2]).await,
        ChapterLockingStatus::NotUnlockedYet
    );
    let page: Uuid = sqlx::query_scalar("SELECT page_id FROM exercises WHERE id = $1")
        .bind(setup.exercises[1])
        .fetch_one(&mut **tx.as_mut())
        .await
        .unwrap();

    crate::pages::delete_page_and_exercises(
        tx.as_mut(),
        page,
        crate::entity_history::HistoryAuthor::user(user),
    )
    .await
    .unwrap();

    assert_eq!(
        settled_status(tx.as_mut(), setup.course, user, setup.chapters[2]).await,
        ChapterLockingStatus::Unlocked
    );
}

#[tokio::test]
async fn a_status_read_starts_chapter_locking_for_a_new_student() {
    insert_data!(:tx, :user, :org, :course, instance: _instance, :course_module);
    let setup = points_course(tx.as_mut(), course, course_module.id, user).await;
    let newcomer = crate::users::insert(
        tx.as_mut(),
        PKeyPolicy::Generate,
        "newcomer@example.com",
        None,
        None,
    )
    .await
    .unwrap();

    let gated = user_chapter_locking_statuses::get_or_init_status_row(
        tx.as_mut(),
        newcomer,
        setup.chapters[1],
        Some(setup.course),
        Some(true),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(gated.status, ChapterLockingStatus::NotUnlockedYet);
    let starting = user_chapter_locking_statuses::get_or_init_status_row(
        tx.as_mut(),
        newcomer,
        setup.chapters[0],
        Some(setup.course),
        Some(true),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(starting.status, ChapterLockingStatus::Unlocked);
}

#[tokio::test]
async fn a_teacher_opening_a_chapter_opens_what_points_open_after_it() {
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
    give_points(tx.as_mut(), &setup, user, setup.exercises[0], 10.0).await;
    give_points(tx.as_mut(), &setup, user, setup.exercises[1], 10.0).await;
    assert_eq!(
        status(tx.as_mut(), user, setup.chapters[2]).await,
        ChapterLockingStatus::NotUnlockedYet
    );

    user_chapter_locking_statuses::set_status_by_teacher(
        tx.as_mut(),
        user,
        setup.chapters[1],
        setup.course,
        ChapterLockingStatus::Unlocked,
    )
    .await
    .unwrap();

    assert_eq!(
        status(tx.as_mut(), user, setup.chapters[2]).await,
        ChapterLockingStatus::Unlocked
    );
    let course = courses::get_course(tx.as_mut(), setup.course)
        .await
        .unwrap();
    let derived =
        user_chapter_locking_statuses::get_or_derive_all_for_course(tx.as_mut(), user, &course)
            .await
            .unwrap();
    for chapter in &setup.chapters {
        assert_eq!(derived[chapter], status(tx.as_mut(), user, *chapter).await);
    }
}

#[tokio::test]
async fn a_closed_starting_chapter_stops_settling_on_every_read() {
    insert_data!(:tx, :user, :org, :course, instance: _instance, :course_module);
    let setup = points_course(tx.as_mut(), course, course_module.id, user).await;
    let newcomer = crate::users::insert(
        tx.as_mut(),
        PKeyPolicy::Generate,
        "newcomer@example.com",
        None,
        None,
    )
    .await
    .unwrap();
    user_chapter_locking_statuses::set_status_by_teacher(
        tx.as_mut(),
        newcomer,
        setup.chapters[0],
        setup.course,
        ChapterLockingStatus::NotUnlockedYet,
    )
    .await
    .unwrap();
    let gated = user_chapter_locking_statuses::get_or_init_status_row(
        tx.as_mut(),
        newcomer,
        setup.chapters[1],
        Some(setup.course),
        Some(true),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(gated.status, ChapterLockingStatus::NotUnlockedYet);
    assert_eq!(
        settled_status(tx.as_mut(), setup.course, newcomer, setup.chapters[0]).await,
        ChapterLockingStatus::NotUnlockedYet
    );
}

/// The user's derived chapter locks in the course, by chapter id.
async fn locks(
    conn: &mut PgConnection,
    course: Uuid,
    user: Uuid,
) -> HashMap<Uuid, Option<user_chapter_locking_statuses::ChapterLock>> {
    let course = courses::get_course(conn, course).await.unwrap();
    user_chapter_locking_statuses::get_or_derive_all_with_locks_for_course(conn, user, &course)
        .await
        .unwrap()
        .into_iter()
        .map(|(chapter_id, derived)| (chapter_id, derived.lock))
        .collect()
}

fn preceding(
    setup: &PointsCourse,
    index: usize,
) -> user_chapter_locking_statuses::PrecedingChapter {
    user_chapter_locking_statuses::PrecedingChapter {
        id: setup.chapters[index],
        name: format!("Chapter {}", index + 1),
        chapter_number: index as i32 + 1,
    }
}

#[tokio::test]
async fn chapter_locks_name_the_points_each_closed_chapter_waits_on() {
    use user_chapter_locking_statuses::ChapterLock;
    insert_data!(:tx, :user, :org, :course, instance: _instance, :course_module);
    let setup = points_course(tx.as_mut(), course, course_module.id, user).await;
    give_points(tx.as_mut(), &setup, user, setup.exercises[0], 4.0).await;

    let locks = locks(tx.as_mut(), setup.course, user).await;
    assert_eq!(locks[&setup.chapters[0]], None);
    assert_eq!(
        locks[&setup.chapters[1]],
        Some(ChapterLock::RequiresPoints {
            chapter: preceding(&setup, 0),
            points_required: 5.0,
            points_given: 4.0,
        })
    );
    assert_eq!(
        locks[&setup.chapters[3]],
        Some(ChapterLock::RequiresPoints {
            chapter: preceding(&setup, 2),
            points_required: 5.0,
            points_given: 0.0,
        })
    );
}

#[tokio::test]
async fn chapter_locks_tell_teacher_closed_from_completed() {
    use user_chapter_locking_statuses::ChapterLock;
    insert_data!(:tx, :user, :org, :course, instance: _instance, :course_module);
    let setup = points_course(tx.as_mut(), course, course_module.id, user).await;
    give_points(tx.as_mut(), &setup, user, setup.exercises[0], 10.0).await;
    user_chapter_locking_statuses::complete_and_lock_chapter(
        tx.as_mut(),
        user,
        setup.chapters[0],
        setup.course,
    )
    .await
    .unwrap();
    for (chapter, status) in [
        (setup.chapters[1], ChapterLockingStatus::NotUnlockedYet),
        (setup.chapters[2], ChapterLockingStatus::CompletedAndLocked),
    ] {
        user_chapter_locking_statuses::set_status_by_teacher(
            tx.as_mut(),
            user,
            chapter,
            setup.course,
            status,
        )
        .await
        .unwrap();
    }

    let locks = locks(tx.as_mut(), setup.course, user).await;
    assert_eq!(
        locks[&setup.chapters[0]],
        Some(ChapterLock::LockedByStudent)
    );
    assert_eq!(
        locks[&setup.chapters[1]],
        Some(ChapterLock::ClosedByTeacher)
    );
    assert_eq!(
        locks[&setup.chapters[2]],
        Some(ChapterLock::LockedByStudent)
    );
}

#[tokio::test]
async fn chapter_locks_name_the_chapter_to_complete_in_lock_previous() {
    use user_chapter_locking_statuses::ChapterLock;
    insert_data!(:tx, :user, :org, :course, instance: _instance, :course_module);
    let setup = points_course(tx.as_mut(), course, course_module.id, user).await;
    sqlx::query("UPDATE courses SET chapter_unlock_rule = 'lock_previous' WHERE id = $1")
        .bind(setup.course)
        .execute(&mut **tx.as_mut())
        .await
        .unwrap();

    let locks = locks(tx.as_mut(), setup.course, user).await;
    assert_eq!(locks[&setup.chapters[0]], None);
    assert_eq!(
        locks[&setup.chapters[1]],
        Some(ChapterLock::RequiresPreviousCompleted {
            chapter: Some(preceding(&setup, 0)),
        })
    );
    assert_eq!(
        locks[&setup.chapters[3]],
        Some(ChapterLock::RequiresPreviousCompleted { chapter: None })
    );
}

#[tokio::test]
async fn chapter_locks_are_empty_without_chapter_locking() {
    insert_data!(:tx, :user, :org, :course, instance: _instance, :course_module);
    let setup = points_course(tx.as_mut(), course, course_module.id, user).await;
    sqlx::query("UPDATE courses SET chapter_locking_enabled = FALSE WHERE id = $1")
        .bind(setup.course)
        .execute(&mut **tx.as_mut())
        .await
        .unwrap();

    assert!(locks(tx.as_mut(), setup.course, user).await.is_empty());
}

/// The status as the submit check reads it, which settles a stored `not_unlocked_yet` first.
async fn settled_status(
    conn: &mut PgConnection,
    course: Uuid,
    user: Uuid,
    chapter: Uuid,
) -> ChapterLockingStatus {
    user_chapter_locking_statuses::get_or_init_status_row(
        conn,
        user,
        chapter,
        Some(course),
        Some(true),
    )
    .await
    .unwrap()
    .unwrap()
    .status
}

/// Asserts that the derived statuses and the settled stored ones agree on every chapter.
async fn assert_derived_matches_settled(conn: &mut PgConnection, course: Uuid, user: Uuid) {
    let course_row = courses::get_course(conn, course).await.unwrap();
    let derived =
        user_chapter_locking_statuses::get_or_derive_all_for_course(conn, user, &course_row)
            .await
            .unwrap();
    for (chapter, status) in derived {
        assert_eq!(
            settled_status(conn, course, user, chapter).await,
            status,
            "chapter {chapter}"
        );
    }
}

async fn use_lock_previous(conn: &mut PgConnection, course: Uuid) {
    sqlx::query("UPDATE courses SET chapter_unlock_rule = 'lock_previous' WHERE id = $1")
        .bind(course)
        .execute(&mut *conn)
        .await
        .unwrap();
}

#[tokio::test]
async fn a_missed_opening_is_stored_when_the_status_is_read() {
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
    assert_eq!(
        status(tx.as_mut(), user, setup.chapters[1]).await,
        ChapterLockingStatus::NotUnlockedYet
    );

    assert_eq!(
        settled_status(tx.as_mut(), setup.course, user, setup.chapters[1]).await,
        ChapterLockingStatus::Unlocked
    );
    assert_eq!(
        status(tx.as_mut(), user, setup.chapters[1]).await,
        ChapterLockingStatus::Unlocked
    );
    assert_derived_matches_settled(tx.as_mut(), setup.course, user).await;
}

#[tokio::test]
async fn deleting_the_first_chapter_opens_the_new_first_one() {
    for lock_previous in [false, true] {
        insert_data!(:tx, :user, :org, :course, instance: _instance, :course_module);
        let setup = points_course(tx.as_mut(), course, course_module.id, user).await;
        if lock_previous {
            use_lock_previous(tx.as_mut(), setup.course).await;
        }
        give_points(tx.as_mut(), &setup, user, setup.exercises[0], 4.0).await;

        chapters::delete_chapter(
            tx.as_mut(),
            setup.chapters[0],
            crate::entity_history::HistoryAuthor::user(user),
        )
        .await
        .unwrap();

        let course_row = courses::get_course(tx.as_mut(), setup.course)
            .await
            .unwrap();
        let derived = user_chapter_locking_statuses::get_or_derive_all_for_course(
            tx.as_mut(),
            user,
            &course_row,
        )
        .await
        .unwrap();
        assert!(!derived.contains_key(&setup.chapters[0]), "{lock_previous}");
        assert_eq!(
            derived[&setup.chapters[1]],
            ChapterLockingStatus::Unlocked,
            "{lock_previous}"
        );
        assert_eq!(
            derived[&setup.chapters[2]],
            ChapterLockingStatus::NotUnlockedYet,
            "{lock_previous}"
        );
        assert_derived_matches_settled(tx.as_mut(), setup.course, user).await;
    }
}

#[tokio::test]
async fn a_chapter_added_in_front_opens_as_a_starting_chapter() {
    for lock_previous in [false, true] {
        insert_data!(:tx, :user, :org, :course, instance: _instance, :course_module);
        let setup = points_course(tx.as_mut(), course, course_module.id, user).await;
        if lock_previous {
            use_lock_previous(tx.as_mut(), setup.course).await;
        }
        let (prepended, _) = with_unlock_settings_change(
            tx.as_mut(),
            setup.course,
            async |conn: &mut PgConnection| {
                ModelResult::Ok(add_chapter(conn, setup.course, setup.base_module, 0, user).await)
            },
        )
        .await
        .unwrap();

        assert_eq!(
            settled_status(tx.as_mut(), setup.course, user, prepended).await,
            ChapterLockingStatus::Unlocked,
            "{lock_previous}"
        );
        assert_eq!(
            status(tx.as_mut(), user, setup.chapters[0]).await,
            ChapterLockingStatus::Unlocked,
            "{lock_previous}"
        );
        assert_derived_matches_settled(tx.as_mut(), setup.course, user).await;
    }
}

#[tokio::test]
async fn a_chapter_a_teacher_marks_done_opens_nothing_without_the_points() {
    insert_data!(:tx, :user, :org, :course, instance: _instance, :course_module);
    let setup = points_course(tx.as_mut(), course, course_module.id, user).await;
    sqlx::query("UPDATE chapters SET unlock_points_percentage_override = 0 WHERE id = $1")
        .bind(setup.chapters[1])
        .execute(&mut **tx.as_mut())
        .await
        .unwrap();

    user_chapter_locking_statuses::set_status_by_teacher(
        tx.as_mut(),
        user,
        setup.chapters[1],
        setup.course,
        ChapterLockingStatus::CompletedAndLocked,
    )
    .await
    .unwrap();

    assert_eq!(
        settled_status(tx.as_mut(), setup.course, user, setup.chapters[2]).await,
        ChapterLockingStatus::NotUnlockedYet
    );
    let system_logs: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM chapter_lock_action_logs WHERE target_user_id = $1 AND actor_user_id IS NULL",
    )
    .bind(user)
    .fetch_one(&mut **tx.as_mut())
    .await
    .unwrap();
    assert_eq!(system_logs, 0);
    assert_derived_matches_settled(tx.as_mut(), setup.course, user).await;
}

#[tokio::test]
async fn a_chapter_a_teacher_marks_done_opens_what_its_points_open() {
    insert_data!(:tx, :user, :org, :course, instance: _instance, :course_module);
    let setup = points_course(tx.as_mut(), course, course_module.id, user).await;
    give_points(tx.as_mut(), &setup, user, setup.exercises[1], 10.0).await;

    let marked = user_chapter_locking_statuses::set_status_by_teacher(
        tx.as_mut(),
        user,
        setup.chapters[1],
        setup.course,
        ChapterLockingStatus::CompletedAndLocked,
    )
    .await
    .unwrap();

    assert!(!marked.locked_by_teacher);
    assert_eq!(
        settled_status(tx.as_mut(), setup.course, user, setup.chapters[2]).await,
        ChapterLockingStatus::Unlocked
    );
    assert_derived_matches_settled(tx.as_mut(), setup.course, user).await;
}

#[tokio::test]
async fn the_students_view_shows_what_a_save_opened() {
    insert_data!(:tx, :user, :org, :course, instance: _instance, :course_module);
    let setup = points_course(tx.as_mut(), course, course_module.id, user).await;
    let newcomer = crate::users::insert(
        tx.as_mut(),
        PKeyPolicy::Generate,
        "newcomer@example.com",
        None,
        None,
    )
    .await
    .unwrap();
    sqlx::query("UPDATE course_modules SET chapter_unlock_points_percentage = 80 WHERE id = $1")
        .bind(setup.base_module)
        .execute(&mut **tx.as_mut())
        .await
        .unwrap();
    give_points(tx.as_mut(), &setup, user, setup.exercises[0], 5.0).await;
    save(
        tx.as_mut(),
        setup.course,
        "UPDATE course_modules SET chapter_unlock_points_percentage = 50 WHERE id = $1",
        setup.base_module,
    )
    .await
    .unwrap();

    let progress = crate::library::students_view::get_progress_for_users(
        tx.as_mut(),
        setup.course,
        &[user, newcomer],
    )
    .await
    .unwrap();

    let statuses: HashMap<Uuid, ChapterLockingStatus> = progress
        .user_chapter_locking_statuses
        .iter()
        .filter(|s| s.user_id == user)
        .map(|s| (s.chapter_id, s.status))
        .collect();
    assert_eq!(statuses[&setup.chapters[1]], ChapterLockingStatus::Unlocked);
    assert_eq!(
        statuses[&setup.chapters[2]],
        ChapterLockingStatus::NotUnlockedYet
    );
    assert!(
        progress
            .user_chapter_locking_statuses
            .iter()
            .all(|s| s.user_id != newcomer)
    );
}

#[tokio::test]
async fn an_external_score_counts_in_its_chapter_and_opens_the_next_one() {
    insert_data!(:tx, :user, :org, :course, instance: _instance, :course_module);
    let conn: &mut PgConnection = tx.as_mut();
    let setup = points_course(conn, course, course_module.id, user).await;
    let slide = crate::exercise_slides::insert(conn, PKeyPolicy::Generate, setup.exercises[0], 0)
        .await
        .unwrap();
    crate::exercise_tasks::insert(
        conn,
        PKeyPolicy::Generate,
        crate::exercise_tasks::NewExerciseTask {
            exercise_slide_id: slide,
            exercise_type: crate::exercises::LTI_TOOL_EXERCISE_TYPE.to_string(),
            assignment: vec![],
            public_spec: None,
            private_spec: None,
            model_solution_spec: None,
            order_number: 0,
        },
    )
    .await
    .unwrap();
    let exercise = crate::exercises::get_by_id(conn, setup.exercises[0])
        .await
        .unwrap();

    // A chapter that was opened stays open when the score drops.
    for (fraction, points, expected) in [
        (0.4, 4.0, ChapterLockingStatus::NotUnlockedYet),
        (0.5, 5.0, ChapterLockingStatus::Unlocked),
        (0.1, 1.0, ChapterLockingStatus::Unlocked),
    ] {
        grading::lock_state_for_external_score(conn, &exercise, user)
            .await
            .unwrap();
        let score = grading::ExternalScore {
            fraction: Some(fraction),
            comment: None,
            raw: serde_json::Value::Null,
        };
        grading::apply_external_score(conn, &exercise, user, &score)
            .await
            .unwrap();

        let standings =
            crate::user_exercise_states::get_user_chapter_standings(conn, &[course], &[user], None)
                .await
                .unwrap();
        let standing = standings
            .iter()
            .find(|standing| standing.chapter_id == setup.chapters[0])
            .unwrap();
        assert_eq!(standing.score_given, points);
        // The stored status, since reading it through `status` could open the chapter.
        let stored = user_chapter_locking_statuses::get_all_for_user_and_course(conn, user, course)
            .await
            .unwrap()
            .into_iter()
            .find(|status| status.chapter_id == setup.chapters[1])
            .unwrap();
        assert_eq!(stored.status, expected);
    }
}
