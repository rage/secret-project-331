use std::collections::HashMap;

use futures::future::BoxFuture;
use url::Url;
use utoipa::ToSchema;

use crate::{
    exercise_service_info::ExerciseServiceInfoApi,
    exercise_tasks::{self, CourseMaterialExerciseTask},
    prelude::*,
};

pub struct NewExerciseSlide {
    exercise_id: Uuid,
    order_number: i32,
}

#[derive(Debug, Serialize, Deserialize, FromRow, PartialEq, Clone)]

pub struct ExerciseSlide {
    pub id: Uuid,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
    pub exercise_id: Uuid,
    pub order_number: i32,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]

pub struct CourseMaterialExerciseSlide {
    pub id: Uuid,
    pub exercise_tasks: Vec<CourseMaterialExerciseTask>,
}

pub async fn insert(
    conn: &mut PgConnection,
    pkey_policy: PKeyPolicy<Uuid>,
    exercise_id: Uuid,
    order_number: i32,
) -> ModelResult<Uuid> {
    let res = sqlx::query!(
        "
INSERT INTO exercise_slides (id, exercise_id, order_number)
VALUES ($1, $2, $3)
RETURNING id
        ",
        pkey_policy.into_uuid(),
        exercise_id,
        order_number
    )
    .fetch_one(conn)
    .await?;
    Ok(res.id)
}

pub async fn insert_exercise_slide(
    conn: &mut PgConnection,
    new_slide: NewExerciseSlide,
) -> ModelResult<ExerciseSlide> {
    let res = sqlx::query_as!(
        ExerciseSlide,
        "
INSERT INTO exercise_slides (exercise_id, order_number)
VALUES ($1, $2)
RETURNING *;
    ",
        new_slide.exercise_id,
        new_slide.order_number
    )
    .fetch_one(conn)
    .await?;
    Ok(res)
}

pub async fn upsert(
    conn: &mut PgConnection,
    id: Uuid,
    exercise_id: Uuid,
    order_number: i32,
) -> ModelResult<Uuid> {
    let res = sqlx::query!(
        "
INSERT INTO exercise_slides (id, exercise_id, order_number)
VALUES ($1, $2, $3) ON CONFLICT (id) DO
UPDATE
SET exercise_id = $2,
    order_number = $3,
    deleted_at = NULL
RETURNING id;
    ",
        id,
        exercise_id,
        order_number
    )
    .fetch_one(conn)
    .await?;
    Ok(res.id)
}

pub async fn get_exercise_slides(conn: &mut PgConnection) -> ModelResult<Vec<ExerciseSlide>> {
    let res = sqlx::query_as!(
        ExerciseSlide,
        "
SELECT *
FROM exercise_slides
WHERE deleted_at IS NULL;
    "
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

pub async fn get_exercise_slides_by_exercise_ids(
    conn: &mut PgConnection,
    exercise_ids: &[Uuid],
) -> ModelResult<Vec<ExerciseSlide>> {
    let res = sqlx::query_as!(
        ExerciseSlide,
        "
SELECT *
FROM exercise_slides
WHERE exercise_id = ANY($1)
  AND deleted_at IS NULL;
        ",
        exercise_ids,
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

/// The given exercises that have a slide with at least one task and only tasks whose exercise
/// type is in `exercise_types`.
pub async fn get_exercise_ids_with_slide_of_only_task_types(
    conn: &mut PgConnection,
    exercise_ids: &[Uuid],
    exercise_types: &[String],
) -> ModelResult<Vec<Uuid>> {
    let res = sqlx::query_scalar!(
        "
SELECT DISTINCT s.exercise_id
FROM exercise_slides s
WHERE s.exercise_id = ANY($1)
  AND s.deleted_at IS NULL
  AND EXISTS (
    SELECT 1
    FROM exercise_tasks t
    WHERE t.exercise_slide_id = s.id
      AND t.deleted_at IS NULL
  )
  AND NOT EXISTS (
    SELECT 1
    FROM exercise_tasks t
    WHERE t.exercise_slide_id = s.id
      AND t.deleted_at IS NULL
      AND NOT t.exercise_type = ANY($2)
  )
        ",
        exercise_ids,
        exercise_types,
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

pub async fn get_exercise_slide(conn: &mut PgConnection, id: Uuid) -> ModelResult<ExerciseSlide> {
    let res = sqlx::query_as!(
        ExerciseSlide,
        "
SELECT *
FROM exercise_slides
WHERE id = $1
  AND deleted_at IS NULL;
    ",
        id
    )
    .fetch_one(conn)
    .await?;
    Ok(res)
}

pub async fn get_random_exercise_slide_for_exercise(
    conn: &mut PgConnection,
    exercise_id: Uuid,
) -> ModelResult<ExerciseSlide> {
    let res = sqlx::query_as!(
        ExerciseSlide,
        "
SELECT *
FROM exercise_slides
WHERE exercise_id = $1
  AND deleted_at IS NULL
ORDER BY random()
LIMIT 1;
        ",
        exercise_id
    )
    .fetch_one(conn)
    .await?;
    Ok(res)
}

/// The slide of each exercise that the course site shows the user: the one already selected for
/// them in `course_id`, otherwise a random one, as for anonymous visitors. Read-only: unlike
/// [`crate::exercises::get_or_select_exercise_slide`], a random pick isn't stored, so it can differ
/// between calls. Exercises without slides are left out.
pub async fn get_shown_slide_ids_for_exercises(
    conn: &mut PgConnection,
    user_id: Option<Uuid>,
    course_id: Uuid,
    exercise_ids: &[Uuid],
) -> ModelResult<HashMap<Uuid, Uuid>> {
    let rows = sqlx::query!(
        "
SELECT DISTINCT ON (s.exercise_id) s.exercise_id,
  s.id
FROM exercise_slides s
  LEFT JOIN user_exercise_states ues ON ues.exercise_id = s.exercise_id
  AND ues.user_id = $1
  AND ues.course_id = $2
  AND ues.deleted_at IS NULL
WHERE s.exercise_id = ANY($3)
  AND s.deleted_at IS NULL
ORDER BY s.exercise_id,
  s.id = ues.selected_exercise_slide_id DESC NULLS LAST,
  random()
        ",
        user_id,
        course_id,
        exercise_ids,
    )
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| (row.exercise_id, row.id))
        .collect())
}

pub async fn get_exercise_slide_by_exercise_task_id(
    conn: &mut PgConnection,
    exercise_task_id: Uuid,
) -> ModelResult<Option<ExerciseSlide>> {
    let res = sqlx::query_as!(
        ExerciseSlide,
        "
SELECT s.*
FROM exercise_slides s
  JOIN exercise_tasks t ON (s.id = t.exercise_slide_id)
WHERE t.id = $1
  AND t.deleted_at IS NULL
  AND s.deleted_at IS NULL;
    ",
        exercise_task_id,
    )
    .fetch_optional(conn)
    .await?;
    Ok(res)
}

pub async fn get_exercise_slides_by_exercise_id(
    conn: &mut PgConnection,
    exercise_id: Uuid,
) -> ModelResult<Vec<ExerciseSlide>> {
    let res = sqlx::query_as!(
        ExerciseSlide,
        "
SELECT *
FROM exercise_slides
WHERE exercise_id = $1
  AND deleted_at IS NULL;
    ",
        exercise_id
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

pub async fn get_course_material_exercise_slide_by_id(
    conn: &mut PgConnection,
    id: Uuid,
    user_id: Option<Uuid>,
    fetch_service_info: impl Fn(Url) -> BoxFuture<'static, ModelResult<ExerciseServiceInfoApi>>,
    file_store: &dyn FileStore,
    app_conf: &ApplicationConfiguration,
) -> ModelResult<CourseMaterialExerciseSlide> {
    let exercise_tasks = exercise_tasks::get_course_material_exercise_tasks(
        conn,
        id,
        user_id,
        fetch_service_info,
        file_store,
        app_conf,
    )
    .await?;
    Ok(CourseMaterialExerciseSlide { id, exercise_tasks })
}

pub async fn delete_exercise_slides_by_exercise_ids(
    conn: &mut PgConnection,
    exercise_ids: &[Uuid],
) -> ModelResult<Vec<Uuid>> {
    let deleted_ids = sqlx::query!(
        "
UPDATE exercise_slides
SET deleted_at = now()
WHERE exercise_id = ANY($1)
AND deleted_at IS NULL
RETURNING id;
        ",
        exercise_ids,
    )
    .fetch_all(conn)
    .await?
    .into_iter()
    .map(|x| x.id)
    .collect();
    Ok(deleted_ids)
}
