use headless_lms_models::{
    courses::{self, ChapterUnlockRule},
    pages,
};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::fixture::{Fixture, TestExercise};

impl Fixture {
    async fn live_review_after_locking(&self, exercise: &TestExercise) -> bool {
        let mut conn = self.pool.acquire().await.unwrap();
        let exercises = pages::exercises_of_pages(&mut conn, &[self.page_id])
            .await
            .unwrap();
        exercises[&self.page_id]
            .exercises
            .iter()
            .find(|e| e.id == exercise.id)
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

fn error_message(result: &Value) -> String {
    result["structuredContent"]["error"]["message"]
        .as_str()
        .unwrap_or_default()
        .to_string()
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
    assert_eq!(refused["isError"], json!(true), "{refused}");
    assert!(
        error_message(&refused).contains("Chapters can't open by points"),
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
    assert_eq!(refused["isError"], json!(true), "{refused}");
    assert!(
        error_message(&refused).contains("Turn off review after locking in these exercises"),
        "{refused}"
    );
    let refused = fixture
        .patch_settings(json!([{"op": "replace", "path": "/course/all_exercises/teacher_reviews_answer_after_locking", "value": true}]))
        .await;
    assert_eq!(refused["isError"], json!(true), "{refused}");
}
