//! Which users launched which resource link. Exam eligibility and score delivery read it.

use utoipa::ToSchema;

use super::target::LtiTarget;
use crate::prelude::*;

/// One target that a user has opened through a link.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct LtiPlatformLinkUser {
    pub id: Uuid,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
    pub lti_platform_resource_link_id: Uuid,
    pub user_id: Uuid,
    /// What the user opened.
    #[schema(value_type = String)]
    pub target: LtiTarget,
    /// Whether the last launch had a learner role, or no role that says otherwise.
    pub is_learner: bool,
    pub last_launched_at: DateTime<Utc>,
}

/// Records a launch that reached its target on the linked account. `target` comes from the launch,
/// not from the link, which a later launch may have pointed elsewhere.
pub async fn record(
    conn: &mut PgConnection,
    resource_link_id: Uuid,
    user_id: Uuid,
    target: LtiTarget,
    is_learner: bool,
) -> ModelResult<LtiPlatformLinkUser> {
    let res = sqlx::query_as!(
        LtiPlatformLinkUser,
        r#"
INSERT INTO lti_platform_link_users (
    lti_platform_resource_link_id,
    user_id,
    target,
    is_learner
  )
VALUES ($1, $2, $3, $4)
ON CONFLICT (lti_platform_resource_link_id, user_id, target, deleted_at) DO UPDATE
SET last_launched_at = now(),
  is_learner = EXCLUDED.is_learner
RETURNING *
        "#,
        resource_link_id,
        user_id,
        target as LtiTarget,
        is_learner
    )
    .fetch_one(conn)
    .await?;
    Ok(res)
}

/// Whether the user has opened the exam from a platform. True after the launch log has been purged,
/// and even if the link opens something else by now.
pub async fn has_launched_exam(
    conn: &mut PgConnection,
    exam_id: Uuid,
    user_id: Uuid,
) -> ModelResult<bool> {
    let res = sqlx::query_scalar!(
        r#"
SELECT EXISTS (
    SELECT 1
    FROM lti_platform_link_users
    WHERE user_id = $1
      AND target = $2
      AND deleted_at IS NULL
  ) AS "exists!"
        "#,
        user_id,
        LtiTarget::Exam(exam_id) as LtiTarget
    )
    .fetch_one(conn)
    .await?;
    Ok(res)
}

/// Everything the user has opened from platforms, oldest first.
pub async fn get_by_user(
    conn: &mut PgConnection,
    user_id: Uuid,
) -> ModelResult<Vec<LtiPlatformLinkUser>> {
    let res = sqlx::query_as!(
        LtiPlatformLinkUser,
        r#"
SELECT *
FROM lti_platform_link_users
WHERE user_id = $1
  AND deleted_at IS NULL
ORDER BY created_at
        "#,
        user_id
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

/// Makes it look as if the users had opened `target` through their links.
///
/// Only for test setup: a launch of another target adds a row instead.
pub async fn set_target_for_testing(
    conn: &mut PgConnection,
    user_ids: &[Uuid],
    target: LtiTarget,
) -> ModelResult<()> {
    sqlx::query!(
        "
UPDATE lti_platform_link_users
SET target = $2
WHERE user_id = ANY($1)
  AND deleted_at IS NULL
        ",
        user_ids,
        target as LtiTarget
    )
    .execute(conn)
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lti::lti_platform_resource_links::{self, NewLtiPlatformResourceLink};
    use crate::lti::{lti_exam_publications, lti_user_links};
    use crate::test_helper::*;

    #[tokio::test]
    async fn a_launch_counts_only_for_the_exam_it_opened() {
        insert_data!(:tx, :user);
        insert_data!(tx: tx; user: other_user);
        let registration = insert_lti_platform_registration(tx.as_mut()).await.id;
        let [first_exam, second_exam] = [Uuid::new_v4(), Uuid::new_v4()];
        let [first, second] = [LtiTarget::Exam(first_exam), LtiTarget::Exam(second_exam)];
        let link = insert_lti_platform_resource_link(tx.as_mut(), registration, first).await;
        let opened = record(tx.as_mut(), link.id, user, first, true)
            .await
            .unwrap();
        let again = record(tx.as_mut(), link.id, user, first, true)
            .await
            .unwrap();
        assert_eq!(opened.id, again.id);

        // A teacher points the link at another exam.
        let moved = lti_platform_resource_links::store_launched(
            tx.as_mut(),
            NewLtiPlatformResourceLink {
                lti_platform_deployment_id: link.lti_platform_deployment_id,
                resource_link_id: &link.resource_link_id,
                target: second,
                title: None,
                context_id: None,
                context_title: None,
                line_item_url: None,
                line_items_url: None,
                ags_scopes: &[],
            },
        )
        .await
        .unwrap();
        assert_eq!(moved.id, link.id);
        assert_eq!(moved.target, second);

        for (exam, who, expected) in [
            (first_exam, user, true),
            (second_exam, user, false),
            (first_exam, other_user, false),
        ] {
            assert_eq!(
                has_launched_exam(tx.as_mut(), exam, who).await.unwrap(),
                expected
            );
        }
    }

    /// Unpublishing stops new launches only, and the exam stays with the account that opened it.
    #[tokio::test]
    async fn a_launch_counts_after_the_exam_is_unpublished_and_the_account_unlinked() {
        insert_data!(:tx, :user, :org);
        let registration = insert_lti_platform_registration(tx.as_mut()).await.id;
        let exam = insert_lti_test_exam(tx.as_mut(), org).await;
        let publication = lti_exam_publications::upsert(tx.as_mut(), exam, registration, true)
            .await
            .unwrap();
        let user_link = lti_user_links::insert(tx.as_mut(), registration, &"42".into(), user)
            .await
            .unwrap();
        let target = LtiTarget::Exam(exam);
        let link = insert_lti_platform_resource_link(tx.as_mut(), registration, target).await;
        record(tx.as_mut(), link.id, user, target, true)
            .await
            .unwrap();

        lti_exam_publications::delete(tx.as_mut(), publication.id)
            .await
            .unwrap();
        assert!(has_launched_exam(tx.as_mut(), exam, user).await.unwrap());
        lti_user_links::unlink(tx.as_mut(), user_link.id, user, user)
            .await
            .unwrap();
        assert!(has_launched_exam(tx.as_mut(), exam, user).await.unwrap());
    }
}
