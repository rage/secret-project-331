use crate::library::oauth::Digest;
use crate::prelude::*;
use utoipa::ToSchema;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]

pub struct User {
    pub id: Uuid,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
    pub upstream_id: Option<i32>,
    pub email_domain: Option<String>,
}

/// The domain part of an address, as stored in `users.email_domain`.
///
/// Every writer of `user_details.email` must use this, or the derived column drifts silently.
pub fn email_domain_from_email(email: &str) -> Option<&str> {
    email.trim().split('@').next_back()
}

pub async fn insert(
    conn: &mut PgConnection,
    pkey_policy: PKeyPolicy<Uuid>,
    email: &str,
    first_name: Option<&str>,
    last_name: Option<&str>,
) -> ModelResult<Uuid> {
    let mut tx = conn.begin().await?;
    let email_domain = email_domain_from_email(email);
    let res = sqlx::query!(
        "
INSERT INTO users (id, email_domain)
VALUES ($1, $2)
RETURNING *
",
        pkey_policy.into_uuid(),
        email_domain
    )
    .fetch_one(&mut *tx)
    .await?;

    let _res2 = sqlx::query!(
        "
INSERT INTO user_details (user_id, email, first_name, last_name)
VALUES ($1, $2, $3, $4)
",
        res.id,
        email,
        first_name,
        last_name
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(res.id)
}

pub async fn insert_with_upstream_id_and_moocfi_id(
    conn: &mut PgConnection,
    email: &str,
    first_name: Option<&str>,
    last_name: Option<&str>,
    upstream_id: i32,
    moocfi_id: Uuid,
) -> ModelResult<User> {
    info!("The user is not in the database yet, inserting");
    let email_domain = email_domain_from_email(email);
    let mut tx = conn.begin().await?;
    let user = sqlx::query_as!(
        User,
        r#"
INSERT INTO
  users (id, upstream_id, email_domain)
VALUES ($1, $2, $3)
RETURNING *;
          "#,
        moocfi_id,
        upstream_id,
        email_domain
    )
    .fetch_one(&mut *tx)
    .await?;

    let _res2 = sqlx::query!(
        "
INSERT INTO user_details (user_id, email, first_name, last_name)
VALUES ($1, $2, $3, $4)
",
        user.id,
        email,
        first_name,
        last_name
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(user)
}

/// Looks up a user by email (case-insensitive) using the `lower(email)` index on `user_details`.
pub async fn get_by_email(conn: &mut PgConnection, email: &str) -> ModelResult<User> {
    let user = sqlx::query_as!(
        User,
        "
SELECT users.*
FROM user_details
JOIN users ON (user_details.user_id = users.id)
WHERE lower(user_details.email) = lower($1)
        ",
        email
    )
    .fetch_one(conn)
    .await?;
    Ok(user)
}

pub async fn get_by_id(conn: &mut PgConnection, id: Uuid) -> ModelResult<User> {
    let user = sqlx::query_as!(
        User,
        "
SELECT *
FROM users
WHERE id = $1
        ",
        id
    )
    .fetch_one(conn)
    .await?;
    Ok(user)
}

pub async fn get_by_ids(conn: &mut PgConnection, ids: &[Uuid]) -> ModelResult<Vec<User>> {
    let users = sqlx::query_as!(
        User,
        "
SELECT *
FROM users
WHERE id = ANY($1)
  AND deleted_at IS NULL
        ",
        ids
    )
    .fetch_all(conn)
    .await?;
    Ok(users)
}

/// Like [`get_by_id`], but only returns a user that is not soft-deleted.
///
/// A soft-deleted (banned/removed) user yields `RecordNotFound`, the same as a nonexistent id,
/// so callers that must reject deleted accounts can treat both cases identically. [`get_by_id`]
/// deliberately does not filter, since some callers fetch a user's own deleted row.
pub async fn get_active_by_id(conn: &mut PgConnection, id: Uuid) -> ModelResult<User> {
    let user = sqlx::query_as!(
        User,
        "
SELECT *
FROM users
WHERE id = $1
  AND deleted_at IS NULL
        ",
        id
    )
    .fetch_one(conn)
    .await?;
    Ok(user)
}

pub async fn find_by_upstream_id(
    conn: &mut PgConnection,
    upstream_id: i32,
) -> ModelResult<Option<User>> {
    let user = sqlx::query_as!(
        User,
        "SELECT * FROM users WHERE upstream_id = $1 AND deleted_at IS NULL",
        upstream_id
    )
    .fetch_optional(conn)
    .await?;
    Ok(user)
}

/// Includes all users who have returned an exercise on a course course instance
pub async fn get_all_user_ids_with_user_exercise_states_on_course(
    conn: &mut PgConnection,
    course_id: Uuid,
) -> ModelResult<Vec<Uuid>> {
    let res = sqlx::query!(
        "
SELECT DISTINCT user_id
FROM user_exercise_states
WHERE course_id = $1
  AND deleted_at IS NULL
        ",
        course_id
    )
    .map(|x| x.user_id)
    .fetch_all(conn)
    .await?;
    Ok(res)
}

pub async fn get_users_by_course_instance_enrollment(
    conn: &mut PgConnection,
    course_instance_id: Uuid,
) -> ModelResult<Vec<User>> {
    let res = sqlx::query_as!(
        User,
        "
SELECT *
FROM users
WHERE id IN (
    SELECT user_id
    FROM course_instance_enrollments
    WHERE course_instance_id = $1
      AND deleted_at IS NULL
  )
ORDER BY id
",
        course_instance_id,
    )
    .fetch_all(&mut *conn)
    .await?;
    Ok(res)
}

pub async fn get_users_ids_in_db_from_upstream_ids(
    conn: &mut PgConnection,
    upstream_ids: &[i32],
) -> ModelResult<Vec<Uuid>> {
    let res = sqlx::query!(
        "
SELECT *
FROM users
WHERE upstream_id IN (
    SELECT UNNEST($1::integer [])
  )
AND deleted_at IS NULL
",
        upstream_ids,
    )
    .fetch_all(&mut *conn)
    .await?;
    Ok(res.iter().map(|x| x.id).collect::<Vec<_>>())
}

/// Writes the new email onto `user_details` and keeps `users.email_domain` in step, within an
/// already-open transaction. The `clear_email_verification` trigger drops proof of the old
/// address as part of the `user_details` update.
async fn apply_email_update(
    tx: &mut PgConnection,
    user_id: Uuid,
    new_email: &str,
) -> ModelResult<()> {
    sqlx::query!(
        "UPDATE user_details SET email = $1 WHERE user_id = $2",
        new_email,
        user_id,
    )
    .execute(&mut *tx)
    .await?;

    let email_domain = email_domain_from_email(new_email);
    sqlx::query!(
        "UPDATE users SET email_domain = $1 WHERE id = $2",
        email_domain,
        user_id,
    )
    .execute(&mut *tx)
    .await?;

    Ok(())
}

/// Points the account with this upstream id at a new address. The returned local user id lets
/// the caller mail a fresh link.
pub async fn update_email_for_user(
    conn: &mut PgConnection,
    upstream_id: &i32,
    new_email: String,
) -> ModelResult<Uuid> {
    info!("Updating user (Upstream id: {upstream_id})");
    let mut tx = conn.begin().await?;

    let user = sqlx::query_as!(
        User,
        "SELECT * FROM users WHERE upstream_id = $1 AND deleted_at IS NULL",
        upstream_id
    )
    .fetch_one(&mut *tx)
    .await?;

    apply_email_update(&mut tx, user.id, &new_email).await?;

    tx.commit().await?;

    info!("Email change succeeded");
    Ok(user.id)
}

/// Points the account at a new address by user id rather than upstream id, for accounts (e.g.
/// local-only ones) that have no upstream id. Same effect as [update_email_for_user] otherwise.
pub async fn update_email_for_user_by_id(
    conn: &mut PgConnection,
    user_id: Uuid,
    new_email: &str,
) -> ModelResult<()> {
    let mut tx = conn.begin().await?;
    apply_email_update(&mut tx, user_id, new_email).await?;
    tx.commit().await?;
    Ok(())
}

/// Soft-deletes the user and takes their OAuth credentials and share links down with the account.
///
/// Returns the digests of the deleted access tokens so a caller holding the exercise-services
/// token cache can evict them; otherwise a deleted account keeps authenticating that API from a
/// cache hit until the entry ages out (see `domain::exercise_services::token`).
pub async fn delete_user(conn: &mut PgConnection, id: Uuid) -> ModelResult<Vec<Digest>> {
    info!("Deleting user {id}");
    let mut tx = conn.begin().await?;
    crate::email_deliveries::soft_delete_unsent_retryable_deliveries_for_user(&mut tx, id).await?;
    crate::completion_registration_credit_justifications::delete_all_by_user_id(&mut tx, id)
        .await?;
    crate::credit_registration_enrolment_routes::delete_all_by_user_id(&mut tx, id).await?;
    crate::lti::user_data::delete_all(&mut tx, id).await?;
    sqlx::query!("DELETE FROM user_details WHERE user_id = $1", id,)
        .execute(&mut *tx)
        .await?;
    sqlx::query!("DELETE FROM user_passwords WHERE user_id = $1", id,)
        .execute(&mut *tx)
        .await?;
    crate::staff_security_verified_browsers::delete_all_for_user_with_networks(&mut tx, id).await?;
    sqlx::query!(
        "UPDATE users set deleted_at = now() WHERE id = $1 AND deleted_at IS NULL",
        id,
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        "UPDATE roles set deleted_at = now() WHERE user_id = $1 AND deleted_at IS NULL",
        id,
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        "UPDATE exercise_slide_submission_shares SET deleted_at = now() WHERE created_by = $1 AND deleted_at IS NULL",
        id,
    )
    .execute(&mut *tx)
    .await?;
    let revoked_access_digests =
        crate::oauth_refresh_tokens::OAuthRefreshTokens::revoke_all_grants_of_user_in_transaction(
            &mut tx, id,
        )
        .await?;
    tx.commit().await?;
    info!("Deletion succeeded");
    Ok(revoked_access_digests)
}

/// Marks the user as deleted and leaves everything else that is stored about them.
///
/// Only for test setup: [`delete_user`] also removes personal data and access.
pub async fn mark_deleted_for_testing(conn: &mut PgConnection, id: Uuid) -> ModelResult<()> {
    sqlx::query!(
        "UPDATE users SET deleted_at = now() WHERE id = $1 AND deleted_at IS NULL",
        id
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// Ids of every user that is not deleted.
pub async fn get_all_ids(conn: &mut PgConnection) -> ModelResult<Vec<Uuid>> {
    let ids = sqlx::query_scalar!(
        r#"
SELECT id
FROM users
WHERE deleted_at IS NULL
        "#
    )
    .fetch_all(conn)
    .await?;
    Ok(ids)
}
