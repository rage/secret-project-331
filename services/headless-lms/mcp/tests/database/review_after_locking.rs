use headless_lms_models::{
    course_modules,
    courses::{self, ChapterUnlockRule},
    exercises,
};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::fixture::{Fixture, TestExercise, changeset_id, refusal};

impl Fixture {
    async fn live_review_after_locking(&self, exercise: &TestExercise) -> bool {
        let mut conn = self.pool.acquire().await.unwrap();
        exercises::get_by_id(&mut conn, exercise.id)
            .await
            .unwrap()
            .teacher_reviews_answer_after_locking
    }

    async fn set_review_after_locking(&self, exercise: &TestExercise, is_on: bool) -> Value {
        self.call_result(
            "patch_exercise",
            json!({
                "course": self.course_id,
                "exercise": exercise.id,
                "teacher_reviews_answer_after_locking": is_on,
            }),
        )
        .await
    }

    async fn patch_settings(&self, ops: Value) -> Value {
        self.call_result(
            "patch_course_settings",
            json!({"course": self.course_id, "ops": ops}),
        )
        .await
    }
}

fn open_by_points_ops(module_id: Uuid) -> Vec<Value> {
    vec![
        json!({"op": "replace", "path": "/course/chapter_unlock_rule", "value": "points_in_previous"}),
        json!({"op": "replace", "path": format!("/{module_id}/chapter_unlock_points_percentage"), "value": 50}),
    ]
}

fn review_after_locking_off_op() -> Value {
    json!({"op": "replace", "path": "/course/all_exercises/teacher_reviews_answer_after_locking", "value": false})
}

#[tokio::test]
async fn patch_exercise_sets_review_after_locking_and_publish_saves_it() {
    let fixture = Fixture::new().await;
    let exercise = fixture.add_exercise(false).await;
    assert!(fixture.live_review_after_locking(&exercise).await);

    let staged = fixture.set_review_after_locking(&exercise, false).await;
    assert_eq!(staged["isError"], json!(false), "{staged}");
    let staged = &staged["structuredContent"];
    assert_eq!(staged["teacher_reviews_answer_after_locking"], json!(false));
    let read = fixture
        .call(
            "get_exercise",
            json!({"course": fixture.course_id, "exercise": exercise.id}),
        )
        .await;
    assert_eq!(
        read["exercise"]["teacher_reviews_answer_after_locking"],
        json!(false),
        "{read}"
    );
    assert!(fixture.live_review_after_locking(&exercise).await);

    fixture.publish(staged).await;
    assert!(!fixture.live_review_after_locking(&exercise).await);
}

#[tokio::test]
async fn turning_review_after_locking_off_everywhere_lets_chapters_open_by_points() {
    let fixture = Fixture::new().await;
    let first = fixture.add_exercise(false).await;
    let second = fixture.add_exercise(true).await;
    fixture
        .update_course(|update| update.chapter_locking_enabled = true)
        .await;

    let refused = fixture
        .patch_settings(json!(open_by_points_ops(fixture.module_id)))
        .await;
    assert!(
        refusal(&refused).contains("Chapters can't open by points"),
        "{refused}"
    );

    let mut ops = open_by_points_ops(fixture.module_id);
    ops.push(review_after_locking_off_op());
    let staged = fixture.patch_settings(json!(ops)).await;
    assert_eq!(staged["isError"], json!(false), "{staged}");
    let staged = &staged["structuredContent"];
    assert_eq!(
        staged["teacher_reviews_answer_after_locking_changed_exercise_count"],
        json!(2),
        "{staged}"
    );

    fixture.publish(staged).await;
    assert!(!fixture.live_review_after_locking(&first).await);
    assert!(!fixture.live_review_after_locking(&second).await);
    let mut conn = fixture.pool.acquire().await.unwrap();
    let course = courses::get_course(&mut conn, fixture.course_id)
        .await
        .unwrap();
    assert_eq!(
        course.chapter_unlock_rule,
        ChapterUnlockRule::PointsInPrevious
    );
}

#[tokio::test]
async fn review_after_locking_cant_be_turned_on_in_a_chapter_that_needs_points() {
    let fixture = Fixture::new().await;
    let exercise = fixture.add_exercise(false).await;
    fixture
        .update_course(|update| update.chapter_locking_enabled = true)
        .await;
    let mut ops = open_by_points_ops(fixture.module_id);
    ops.push(review_after_locking_off_op());
    let staged = fixture.patch_settings(json!(ops)).await;
    assert_eq!(staged["isError"], json!(false), "{staged}");

    let refused = fixture.set_review_after_locking(&exercise, true).await;
    assert!(
        refusal(&refused).contains("Turn off review after locking in these exercises"),
        "{refused}"
    );
    let refused = fixture
        .patch_settings(json!([{"op": "replace", "path": "/course/all_exercises/teacher_reviews_answer_after_locking", "value": true}]))
        .await;
    assert_eq!(refused["isError"], json!(true), "{refused}");
}

impl Fixture {
    /// Opens the course's chapters by points, with review after locking off in every exercise,
    /// through the web UI's save paths.
    async fn open_chapters_by_points_live(&self) {
        let mut conn = self.pool.acquire().await.unwrap();
        for exercise in exercises::get_exercises_by_course_id(&mut conn, self.course_id)
            .await
            .unwrap()
        {
            exercises::update_teacher_reviews_answer_after_locking(&mut conn, exercise.id, false)
                .await
                .unwrap();
        }
        let mut module = self
            .live_state()
            .await
            .modules
            .into_iter()
            .find(|module| module.id == self.module_id)
            .unwrap();
        module.chapter_unlock_points_percentage = Some(50);
        course_modules::upsert_from_snapshot(&mut conn, &module, self.user_id)
            .await
            .unwrap();
        drop(conn);
        self.update_course(|update| {
            update.chapter_locking_enabled = true;
            update.chapter_unlock_rule = ChapterUnlockRule::PointsInPrevious;
        })
        .await;
    }
}

#[tokio::test]
async fn turning_locking_off_and_review_on_in_one_changeset_publishes() {
    let fixture = Fixture::new().await;
    let exercise = fixture.add_exercise(false).await;
    fixture.open_chapters_by_points_live().await;
    fixture.set_draft(true).await;

    let staged = fixture
        .patch_settings(
            json!([{"op": "replace", "path": "/course/chapter_locking_enabled", "value": false}]),
        )
        .await;
    assert_eq!(staged["isError"], json!(false), "{staged}");
    let staged = fixture.set_review_after_locking(&exercise, true).await;
    assert_eq!(staged["isError"], json!(false), "{staged}");

    fixture.publish(&staged["structuredContent"]).await;
    assert!(fixture.live_review_after_locking(&exercise).await);
    let mut conn = fixture.pool.acquire().await.unwrap();
    let course = courses::get_course(&mut conn, fixture.course_id)
        .await
        .unwrap();
    assert!(!course.chapter_locking_enabled);
}

#[tokio::test]
async fn publish_refuses_review_after_locking_that_the_published_course_no_longer_allows() {
    let fixture = Fixture::new().await;
    let exercise = fixture.add_exercise(false).await;
    fixture.set_draft(true).await;
    let mut conn = fixture.pool.acquire().await.unwrap();
    exercises::update_teacher_reviews_answer_after_locking(&mut conn, exercise.id, false)
        .await
        .unwrap();
    drop(conn);
    let staged = fixture.set_review_after_locking(&exercise, true).await;
    assert_eq!(staged["isError"], json!(false), "{staged}");

    fixture.open_chapters_by_points_live().await;
    let arguments = fixture
        .publish_arguments(
            fixture.course_id,
            changeset_id(&staged["structuredContent"]),
        )
        .await;
    let refused = fixture.call_result("publish_changeset", arguments).await;
    assert!(
        refusal(&refused).contains("Turn off review after locking in these exercises"),
        "{refused}"
    );
    assert!(!fixture.live_review_after_locking(&exercise).await);
}

#[tokio::test]
async fn staging_refuses_a_page_publishing_would_refuse_for_review_after_locking() {
    let fixture = Fixture::new().await;
    let exercise = fixture.add_exercise(false).await;
    fixture.open_chapters_by_points_live().await;
    let mut conn = fixture.pool.acquire().await.unwrap();
    exercises::update_teacher_reviews_answer_after_locking(&mut conn, exercise.id, true)
        .await
        .unwrap();
    drop(conn);

    let refused = fixture
        .call_result(
            "patch_page_content",
            json!({
                "course": fixture.course_id,
                "page": fixture.page_id,
                "ops": [{"op": "replace", "path": format!("/{}/attributes/content", fixture.paragraph_id), "value": "Loops repeat."}],
            }),
        )
        .await;
    assert!(
        refusal(&refused).contains("Turn off review after locking in these exercises"),
        "{refused}"
    );
}
