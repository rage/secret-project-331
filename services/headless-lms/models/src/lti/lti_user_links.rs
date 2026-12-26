//! Which account a platform's `sub` belongs to, one to one per registration.

use secrecy::{ExposeSecret, SecretString};
use sqlx::PgTransaction;
use utoipa::ToSchema;

use super::target::LtiTarget;
use crate::prelude::*;

/// The constraint [`insert`] reports when the platform's user is already linked.
pub const SUB_CONSTRAINT: &str = "lti_user_links_registration_sub";
/// The constraint [`insert`] reports when the account is already linked to another of the
/// platform's users.
pub const USER_CONSTRAINT: &str = "lti_user_links_registration_user";

/// The link between an account and a platform's user.
#[derive(Debug, Clone)]
pub struct LtiUserLink {
    pub id: Uuid,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
    pub lti_platform_registration_id: Uuid,
    pub sub: DbSecret,
    pub user_id: Uuid,
    pub last_used_at: DateTime<Utc>,
    pub unlinked_by: Option<Uuid>,
}

/// Call only after the learner has confirmed the link. Either uniqueness direction fails with a
/// `DatabaseConstraint` error naming one of the constants above.
pub async fn insert(
    conn: &mut PgConnection,
    registration_id: Uuid,
    sub: &SecretString,
    user_id: Uuid,
) -> ModelResult<LtiUserLink> {
    let res = sqlx::query_as!(
        LtiUserLink,
        r#"
INSERT INTO lti_user_links (
    lti_platform_registration_id,
    sub,
    user_id
  )
VALUES ($1, $2, $3)
RETURNING *
        "#,
        registration_id,
        sub.expose_secret(),
        user_id
    )
    .fetch_one(conn)
    .await?;
    Ok(res)
}

/// The link of the platform's user, also when the account has been deleted.
pub async fn get_by_registration_and_sub(
    conn: &mut PgConnection,
    registration_id: Uuid,
    sub: &SecretString,
) -> ModelResult<Option<LtiUserLink>> {
    let res = sqlx::query_as!(
        LtiUserLink,
        r#"
SELECT *
FROM lti_user_links
WHERE lti_platform_registration_id = $1
  AND sub = $2
  AND deleted_at IS NULL
        "#,
        registration_id,
        sub.expose_secret()
    )
    .fetch_optional(conn)
    .await?;
    Ok(res)
}

/// The account's link in the platform.
pub async fn get_by_registration_and_user(
    conn: &mut PgConnection,
    registration_id: Uuid,
    user_id: Uuid,
) -> ModelResult<Option<LtiUserLink>> {
    let res = sqlx::query_as!(
        LtiUserLink,
        r#"
SELECT *
FROM lti_user_links
WHERE lti_platform_registration_id = $1
  AND user_id = $2
  AND deleted_at IS NULL
        "#,
        registration_id,
        user_id
    )
    .fetch_optional(conn)
    .await?;
    Ok(res)
}

/// A link with the name of its platform, for listing.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct LtiUserLinkWithPlatform {
    pub id: Uuid,
    pub created_at: DateTime<Utc>,
    pub user_id: Uuid,
    /// The link is then only there because the account has exam history.
    pub is_account_deleted: bool,
    /// `None`, like the other details, once the account has been deleted.
    pub account_email: Option<String>,
    pub account_first_name: Option<String>,
    pub account_last_name: Option<String>,
    pub lti_platform_registration_id: Uuid,
    pub platform_name: String,
    /// The platform's id for the user.
    #[schema(value_type = String)]
    pub sub: OutboundSecret,
    pub last_used_at: DateTime<Utc>,
}

/// Includes links to platforms that have been deactivated or deleted, so they can still be removed.
pub async fn get_by_user_with_platform(
    conn: &mut PgConnection,
    user_id: Uuid,
) -> ModelResult<Vec<LtiUserLinkWithPlatform>> {
    let res = sqlx::query_as!(
        LtiUserLinkWithPlatform,
        r#"
SELECT ul.id,
  ul.created_at,
  ul.user_id,
  u.deleted_at IS NOT NULL AS "is_account_deleted!",
  ud.email AS "account_email?",
  ud.first_name AS "account_first_name?",
  ud.last_name AS "account_last_name?",
  ul.lti_platform_registration_id,
  pr.name AS platform_name,
  ul.sub,
  ul.last_used_at
FROM lti_user_links ul
  JOIN lti_platform_registrations pr ON pr.id = ul.lti_platform_registration_id
  JOIN users u ON u.id = ul.user_id
  LEFT JOIN user_details ud ON ud.user_id = ul.user_id
WHERE ul.user_id = $1
  AND ul.deleted_at IS NULL
ORDER BY ul.created_at
        "#,
        user_id
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

/// The link of a platform's user, also to an account that has been deleted.
pub async fn get_by_registration_and_sub_with_platform(
    conn: &mut PgConnection,
    registration_id: Uuid,
    sub: &SecretString,
) -> ModelResult<Option<LtiUserLinkWithPlatform>> {
    let res = sqlx::query_as!(
        LtiUserLinkWithPlatform,
        r#"
SELECT ul.id,
  ul.created_at,
  ul.user_id,
  u.deleted_at IS NOT NULL AS "is_account_deleted!",
  ud.email AS "account_email?",
  ud.first_name AS "account_first_name?",
  ud.last_name AS "account_last_name?",
  ul.lti_platform_registration_id,
  pr.name AS platform_name,
  ul.sub,
  ul.last_used_at
FROM lti_user_links ul
  JOIN lti_platform_registrations pr ON pr.id = ul.lti_platform_registration_id
  JOIN users u ON u.id = ul.user_id
  LEFT JOIN user_details ud ON ud.user_id = ul.user_id
WHERE ul.lti_platform_registration_id = $1
  AND ul.sub = $2
  AND ul.deleted_at IS NULL
        "#,
        registration_id,
        sub.expose_secret()
    )
    .fetch_optional(conn)
    .await?;
    Ok(res)
}

/// The user's link, locked until the transaction ends, so that a launch cannot use it meanwhile.
/// `RecordNotFound` if the user has no such link.
pub async fn get_for_update(
    tx: &mut PgTransaction<'_>,
    id: Uuid,
    user_id: Uuid,
) -> ModelResult<LtiUserLink> {
    let res = sqlx::query_as!(
        LtiUserLink,
        r#"
SELECT *
FROM lti_user_links
WHERE id = $1
  AND user_id = $2
  AND deleted_at IS NULL
FOR UPDATE
        "#,
        id,
        user_id
    )
    .fetch_one(&mut **tx)
    .await?;
    Ok(res)
}

/// Whether the account has opened an exam from the platform, or has started one that is or was
/// published to it. Teachers testing an exam do not count.
pub async fn has_exam_history(
    conn: &mut PgConnection,
    registration_id: Uuid,
    user_id: Uuid,
) -> ModelResult<bool> {
    let opened = sqlx::query_scalar!(
        r#"
SELECT DISTINCT lu.target
FROM lti_platform_link_users lu
  JOIN lti_platform_resource_links rl ON rl.id = lu.lti_platform_resource_link_id
  JOIN lti_platform_deployments d ON d.id = rl.lti_platform_deployment_id
WHERE lu.user_id = $2
  AND lu.deleted_at IS NULL
  AND d.lti_platform_registration_id = $1
        "#,
        registration_id,
        user_id
    )
    .fetch_all(&mut *conn)
    .await?;
    if opened
        .iter()
        .any(|target| matches!(target, LtiTarget::Exam(_)))
    {
        return Ok(true);
    }
    let res = sqlx::query_scalar!(
        r#"
SELECT EXISTS (
    SELECT 1
    FROM exam_enrollments ee
      JOIN lti_exam_publications ep ON ep.exam_id = ee.exam_id
    WHERE ee.user_id = $2
      AND NOT ee.is_teacher_testing
      AND ee.deleted_at IS NULL
      AND ep.lti_platform_registration_id = $1
  ) AS "exists!"
        "#,
        registration_id,
        user_id
    )
    .fetch_one(conn)
    .await?;
    Ok(res)
}

/// `false` if the link has been removed. Locks the link until the transaction ends.
pub async fn mark_used(conn: &mut PgConnection, id: Uuid) -> ModelResult<bool> {
    let updated = sqlx::query!(
        r#"
UPDATE lti_user_links
SET last_used_at = now()
WHERE id = $1
  AND deleted_at IS NULL
        "#,
        id
    )
    .execute(conn)
    .await?;
    Ok(updated.rows_affected() > 0)
}

/// Removes the user's link and keeps the row as the record of who was linked and who removed it.
/// `RecordNotFound` if the user has no such link.
pub async fn unlink(
    conn: &mut PgConnection,
    id: Uuid,
    user_id: Uuid,
    unlinked_by: Uuid,
) -> ModelResult<LtiUserLink> {
    let res = sqlx::query_as!(
        LtiUserLink,
        r#"
UPDATE lti_user_links
SET deleted_at = now(),
  unlinked_by = $3
WHERE id = $1
  AND user_id = $2
  AND deleted_at IS NULL
RETURNING *
        "#,
        id,
        user_id,
        unlinked_by
    )
    .fetch_one(conn)
    .await?;
    Ok(res)
}

/// Deletes for good the links of a deleted account, before its exam history goes. A link with exam history
/// stays, so that the platform's user cannot take the exam again with a new account.
pub async fn delete_for_deleted_account(conn: &mut PgConnection, user_id: Uuid) -> ModelResult<()> {
    // Locked, so that a launch that is opening an exam is seen.
    let links = sqlx::query!(
        r#"
SELECT id,
  lti_platform_registration_id
FROM lti_user_links
WHERE user_id = $1
  AND deleted_at IS NULL
ORDER BY id
FOR UPDATE
        "#,
        user_id
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut kept = Vec::new();
    for link in links {
        if has_exam_history(conn, link.lti_platform_registration_id, user_id).await? {
            kept.push(link.id);
        }
    }
    sqlx::query!(
        "DELETE FROM lti_user_links WHERE user_id = $1 AND id <> ALL($2)",
        user_id,
        &kept
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// Deletes for good the links that were removed more than the retention period ago, and returns how many.
pub async fn delete_expired(conn: &mut PgConnection, retention_days: i32) -> ModelResult<u64> {
    let deleted = sqlx::query!(
        r#"
DELETE FROM lti_user_links
WHERE deleted_at < now() - make_interval(days => $1)
        "#,
        retention_days
    )
    .execute(conn)
    .await?;
    Ok(deleted.rows_affected())
}

/// Removes the link as if it had been done at `deleted_at`.
///
/// Only for test setup: [`unlink`] also records who removed it.
pub async fn set_deleted_at_for_testing(
    conn: &mut PgConnection,
    id: Uuid,
    deleted_at: DateTime<Utc>,
) -> ModelResult<()> {
    sqlx::query!(
        "UPDATE lti_user_links SET deleted_at = $2 WHERE id = $1",
        id,
        deleted_at
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// The platform's links, also the removed ones that have not expired.
pub async fn get_by_registration_including_removed(
    conn: &mut PgConnection,
    registration_id: Uuid,
) -> ModelResult<Vec<LtiUserLink>> {
    let res = sqlx::query_as!(
        LtiUserLink,
        "
SELECT *
FROM lti_user_links
WHERE lti_platform_registration_id = $1
ORDER BY id
        ",
        registration_id
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lti::{
        lti_exam_publications, lti_platform_link_users,
        target::{CourseContent, LtiTarget},
    };
    use crate::test_helper::*;

    fn violated(result: ModelResult<LtiUserLink>) -> String {
        match result.unwrap_err().error_type() {
            ModelErrorType::DatabaseConstraint { constraint, .. } => constraint.clone(),
            other => panic!("wrong error type: {other:?}"),
        }
    }

    #[tokio::test]
    async fn links_are_one_to_one_within_a_registration() {
        insert_data!(:tx, :user);
        insert_data!(tx: tx; user: other_user);
        let registration = insert_lti_platform_registration(tx.as_mut()).await.id;
        let other_registration = insert_lti_platform_registration(tx.as_mut()).await.id;
        let link = insert(tx.as_mut(), registration, &"7".into(), user)
            .await
            .unwrap();

        let mut savepoint = tx.begin().await;
        let result = insert(savepoint.as_mut(), registration, &"7".into(), other_user).await;
        assert_eq!(violated(result), SUB_CONSTRAINT);
        savepoint.rollback().await;
        let mut savepoint = tx.begin().await;
        let result = insert(savepoint.as_mut(), registration, &"8".into(), user).await;
        assert_eq!(violated(result), USER_CONSTRAINT);
        savepoint.rollback().await;

        insert(tx.as_mut(), other_registration, &"7".into(), user)
            .await
            .unwrap();

        unlink(tx.as_mut(), link.id, user, other_user)
            .await
            .unwrap();
        assert!(
            get_by_registration_and_sub(tx.as_mut(), registration, &"7".into())
                .await
                .unwrap()
                .is_none()
        );
        let relinked = insert(tx.as_mut(), registration, &"7".into(), other_user)
            .await
            .unwrap();
        let found = get_by_registration_and_user(tx.as_mut(), registration, other_user)
            .await
            .unwrap();
        assert_eq!(found.unwrap().id, relinked.id);
    }

    #[tokio::test]
    async fn only_the_owners_link_is_removed_and_only_once() {
        insert_data!(:tx, :user);
        insert_data!(tx: tx; user: other_user);
        let registration = insert_lti_platform_registration(tx.as_mut()).await;
        let link = insert(tx.as_mut(), registration.id, &"7".into(), user)
            .await
            .unwrap();
        let not_found = |result: ModelResult<LtiUserLink>| {
            assert_eq!(
                result.unwrap_err().error_type(),
                &ModelErrorType::RecordNotFound
            );
        };

        not_found(unlink(tx.as_mut(), link.id, other_user, other_user).await);
        let listed = get_by_user_with_platform(tx.as_mut(), user).await.unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].platform_name, registration.name);

        let removed = unlink(tx.as_mut(), link.id, user, user).await.unwrap();
        assert!(removed.deleted_at.is_some());
        assert_eq!(removed.unlinked_by, Some(user));
        not_found(unlink(tx.as_mut(), link.id, user, user).await);
        assert!(
            get_by_user_with_platform(tx.as_mut(), user)
                .await
                .unwrap()
                .is_empty()
        );

        let again = insert(tx.as_mut(), registration.id, &"7".into(), user)
            .await
            .unwrap();
        assert_ne!(again.id, link.id);
    }

    #[tokio::test]
    async fn exam_history_is_a_launch_or_an_attempt_on_that_platform() {
        insert_data!(:tx, user: opener, :org);
        insert_data!(tx: tx; user: taker);
        insert_data!(tx: tx; user: tester);
        let registration = insert_lti_platform_registration(tx.as_mut()).await.id;
        let other_registration = insert_lti_platform_registration(tx.as_mut()).await.id;
        let exam = insert_lti_test_exam(tx.as_mut(), org).await;
        let publication = lti_exam_publications::upsert(tx.as_mut(), exam, registration, true)
            .await
            .unwrap();

        let page = LtiTarget::Content(CourseContent::Page(Uuid::new_v4()));
        for (opened, expected) in [(page, false), (LtiTarget::Exam(exam), true)] {
            let link = insert_lti_platform_resource_link(tx.as_mut(), registration, opened).await;
            lti_platform_link_users::record(tx.as_mut(), link.id, opener, opened, true)
                .await
                .unwrap();
            let has_history = has_exam_history(tx.as_mut(), registration, opener).await;
            assert_eq!(has_history.unwrap(), expected, "{opened}");
        }
        for (user, is_teacher_testing) in [(taker, false), (tester, true)] {
            crate::exams::enroll(tx.as_mut(), exam, user, is_teacher_testing)
                .await
                .unwrap();
        }
        // Unpublishing does not undo an attempt.
        lti_exam_publications::delete(tx.as_mut(), publication.id)
            .await
            .unwrap();
        for (platform, user, expected) in [
            (registration, taker, true),
            (registration, tester, false),
            (other_registration, opener, false),
            (other_registration, taker, false),
        ] {
            let has_history = has_exam_history(tx.as_mut(), platform, user).await;
            assert_eq!(has_history.unwrap(), expected);
        }
    }

    /// Two accounts linked with `sub`s 1 and 2, of which only the first has exam history: from an attempt,
    /// or from opening the exam from the platform.
    async fn link_two(conn: &mut PgConnection, org: Uuid, users: [Uuid; 2], opens: bool) -> Uuid {
        let registration = insert_lti_platform_registration(conn).await.id;
        for (sub, user) in ["1", "2"].into_iter().zip(users) {
            insert(conn, registration, &sub.into(), user).await.unwrap();
        }
        let exam = insert_lti_test_exam(conn, org).await;
        if opens {
            let target = LtiTarget::Exam(exam);
            insert_opened_lti_platform_link(conn, registration, target, &users[..1]).await;
        } else {
            lti_exam_publications::upsert(conn, exam, registration, true)
                .await
                .unwrap();
            crate::exams::enroll(conn, exam, users[0], false)
                .await
                .unwrap();
        }
        registration
    }

    #[tokio::test]
    async fn a_deleted_account_with_exam_history_cannot_be_replaced() {
        for opens in [true, false] {
            insert_data!(:tx, user: taker, :org);
            insert_data!(tx: tx; user: other);
            insert_data!(tx: tx; user: next);
            let conn = tx.as_mut();
            let registration = link_two(conn, org, [taker, other], opens).await;
            for user in [taker, other] {
                crate::users::delete_user(conn, user).await.unwrap();
            }
            // As if a day had passed with no retention.
            delete_expired(conn, -1).await.unwrap();

            let found = async |conn: &mut PgConnection, sub: &str| {
                get_by_registration_and_sub_with_platform(conn, registration, &sub.into())
                    .await
                    .unwrap()
            };
            let kept = found(conn, "1").await.unwrap();
            assert_eq!((kept.user_id, kept.is_account_deleted), (taker, true));
            assert!(found(conn, "2").await.is_none());
            insert(conn, registration, &"2".into(), next).await.unwrap();
            unlink_all(conn, next).await;
            let mut savepoint = tx.begin().await;
            let result = insert(savepoint.as_mut(), registration, &"1".into(), next).await;
            assert_eq!(violated(result), SUB_CONSTRAINT);
            savepoint.rollback().await;

            // An admin can still free the platform's user.
            unlink(tx.as_mut(), kept.id, taker, next).await.unwrap();
            insert(tx.as_mut(), registration, &"1".into(), next)
                .await
                .unwrap();
        }
    }

    async fn unlink_all(conn: &mut PgConnection, user: Uuid) {
        for link in get_by_user_with_platform(conn, user).await.unwrap() {
            unlink(conn, link.id, user, user).await.unwrap();
        }
    }
}
