use crate::prelude::*;

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone)]
pub struct JoinCodeUses {
    pub id: Uuid,
    pub user_id: Uuid,
    pub course_id: Uuid,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
}

pub async fn insert(
    conn: &mut PgConnection,
    pkey_policy: PKeyPolicy<Uuid>,
    user_id: Uuid,
    course_id: Uuid,
) -> ModelResult<Uuid> {
    let res = sqlx::query!(
        "
INSERT INTO join_code_uses (id, user_id, course_id)
VALUES ($1, $2, $3)
RETURNING *
        ",
        pkey_policy.into_uuid(),
        user_id,
        course_id
    )
    .fetch_one(conn)
    .await?;
    Ok(res.id)
}

/// Gives the user access to the course and its other current language versions, as if they had used
/// the join code of each. Adds nothing where they already have access.
pub async fn insert_for_language_versions(
    conn: &mut PgConnection,
    user_id: Uuid,
    course_id: Uuid,
) -> ModelResult<()> {
    sqlx::query!(
        r#"
INSERT INTO join_code_uses (user_id, course_id)
SELECT $1,
  versions.id
FROM courses
  JOIN courses versions ON versions.course_language_group_id = courses.course_language_group_id
WHERE courses.id = $2
  AND versions.deleted_at IS NULL
  AND NOT EXISTS (
    SELECT 1
    FROM join_code_uses uses
    WHERE uses.user_id = $1
      AND uses.course_id = versions.id
  )
        "#,
        user_id,
        course_id
    )
    .execute(conn)
    .await?;
    Ok(())
}

pub async fn check_if_user_has_access_to_course(
    conn: &mut PgConnection,
    user_id: Uuid,
    course_id: Uuid,
) -> ModelResult<Uuid> {
    let res = sqlx::query!(
        "
SELECT id
FROM join_code_uses
WHERE user_id = $1
AND course_id = $2
        ",
        user_id,
        course_id
    )
    .fetch_one(conn)
    .await?;
    Ok(res.id)
}

/// The courses that the user may open without the join code.
pub async fn get_course_ids_by_user_id(
    conn: &mut PgConnection,
    user_id: Uuid,
) -> ModelResult<Vec<Uuid>> {
    let res = sqlx::query_scalar!(
        "
SELECT course_id
FROM join_code_uses
WHERE user_id = $1
  AND deleted_at IS NULL
        ",
        user_id
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

/// The users who may open the course without the join code.
pub async fn get_user_ids_by_course_id(
    conn: &mut PgConnection,
    course_id: Uuid,
) -> ModelResult<Vec<Uuid>> {
    let res = sqlx::query_scalar!(
        "
SELECT user_id
FROM join_code_uses
WHERE course_id = $1
  AND deleted_at IS NULL
        ",
        course_id
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}
