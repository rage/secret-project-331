//! Where a tool is available: globally, in an organization or in a course.

use utoipa::ToSchema;

use crate::lti::lti_tool_registrations::LtiToolRegistration;
use crate::prelude::*;

/// One place where a tool is available.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct LtiToolDeployment {
    pub id: Uuid,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
    pub lti_tool_registration_id: Uuid,
    /// At most one of this and `course_id` is set; neither means everywhere.
    pub organization_id: Option<Uuid>,
    pub course_id: Option<Uuid>,
}

/// Where a deployment makes a tool available.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LtiToolDeploymentScope {
    Global,
    Organization(Uuid),
    Course(Uuid),
}

/// The unique index that allows one live deployment of a tool per place.
pub const PLACE_CONSTRAINT: &str = "lti_tool_deployments_tool_place";

/// Makes the tool available in the scope. Violates [`PLACE_CONSTRAINT`] if it already is
/// by a deployment of the same scope.
pub async fn insert(
    conn: &mut PgConnection,
    pkey_policy: PKeyPolicy<Uuid>,
    registration_id: Uuid,
    scope: LtiToolDeploymentScope,
) -> ModelResult<LtiToolDeployment> {
    let (organization_id, course_id) = match scope {
        LtiToolDeploymentScope::Global => (None, None),
        LtiToolDeploymentScope::Organization(id) => (Some(id), None),
        LtiToolDeploymentScope::Course(id) => (None, Some(id)),
    };
    let res = sqlx::query_as!(
        LtiToolDeployment,
        r#"
INSERT INTO lti_tool_deployments (
    id,
    lti_tool_registration_id,
    organization_id,
    course_id
  )
VALUES ($1, $2, $3, $4)
RETURNING *
        "#,
        pkey_policy.into_uuid(),
        registration_id,
        organization_id,
        course_id
    )
    .fetch_one(conn)
    .await?;
    Ok(res)
}

/// The live row. An error if there is none.
pub async fn get_by_id(conn: &mut PgConnection, id: Uuid) -> ModelResult<LtiToolDeployment> {
    let res = sqlx::query_as!(
        LtiToolDeployment,
        r#"
SELECT *
FROM lti_tool_deployments
WHERE id = $1
  AND deleted_at IS NULL
        "#,
        id
    )
    .fetch_one(conn)
    .await?;
    Ok(res)
}

/// The tool's deployments, oldest first.
pub async fn get_by_registration(
    conn: &mut PgConnection,
    registration_id: Uuid,
) -> ModelResult<Vec<LtiToolDeployment>> {
    let res = sqlx::query_as!(
        LtiToolDeployment,
        r#"
SELECT *
FROM lti_tool_deployments
WHERE lti_tool_registration_id = $1
  AND deleted_at IS NULL
ORDER BY created_at
        "#,
        registration_id
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

/// A deployment with the name of its place.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct LtiToolDeploymentWithPlace {
    pub id: Uuid,
    pub created_at: DateTime<Utc>,
    pub organization_id: Option<Uuid>,
    pub organization_name: Option<String>,
    pub course_id: Option<Uuid>,
    pub course_name: Option<String>,
}

/// Oldest first. The name of a deleted organization or course is given too, so that admins can tell what
/// the deployment was for.
pub async fn get_by_registration_with_places(
    conn: &mut PgConnection,
    registration_id: Uuid,
) -> ModelResult<Vec<LtiToolDeploymentWithPlace>> {
    let res = sqlx::query_as!(
        LtiToolDeploymentWithPlace,
        r#"
SELECT d.id,
  d.created_at,
  d.organization_id,
  o.name AS "organization_name?",
  d.course_id,
  c.name AS "course_name?"
FROM lti_tool_deployments d
  LEFT JOIN organizations o ON o.id = d.organization_id
  LEFT JOIN courses c ON c.id = d.course_id
WHERE d.lti_tool_registration_id = $1
  AND d.deleted_at IS NULL
ORDER BY d.created_at,
  d.id
        "#,
        registration_id
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

/// The active tools that some deployment makes available in the course, by name.
pub async fn get_tools_available_in_course(
    conn: &mut PgConnection,
    course_id: Uuid,
) -> ModelResult<Vec<LtiToolRegistration>> {
    let res = sqlx::query_as!(
        LtiToolRegistration,
        r#"
SELECT *
FROM lti_tool_registrations
WHERE state = 'active'
  AND deleted_at IS NULL
  AND id IN (
    SELECT d.lti_tool_registration_id
    FROM lti_tool_deployments d
      JOIN courses c ON c.id = $1
    WHERE d.deleted_at IS NULL
      AND c.deleted_at IS NULL
      AND (d.course_id IS NULL OR d.course_id = c.id)
      AND (d.organization_id IS NULL OR d.organization_id = c.organization_id)
  )
ORDER BY LOWER(name),
  id
        "#,
        course_id
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

/// Deletes the deployment. The tool stays available in a course that another one covers. Does nothing if it
/// is already deleted.
pub async fn delete(conn: &mut PgConnection, id: Uuid) -> ModelResult<()> {
    sqlx::query!(
        r#"
UPDATE lti_tool_deployments
SET deleted_at = now()
WHERE id = $1
  AND deleted_at IS NULL
        "#,
        id
    )
    .execute(conn)
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lti::{LtiRegistrationState, lti_tool_registrations};
    use crate::test_helper::*;

    async fn is_available(conn: &mut PgConnection, tool: Uuid, course: Uuid) -> bool {
        let tools = get_tools_available_in_course(conn, course).await.unwrap();
        tools.iter().any(|available| available.id == tool)
    }

    #[tokio::test]
    async fn a_tool_is_available_while_any_deployment_covers_the_course() {
        insert_data!(:tx, :user, :org, :course);
        insert_data!(tx: tx, user: user, org: org; course: sibling);
        insert_data!(tx: tx, user: user; org: other_org);
        insert_data!(tx: tx, user: user, org: other_org; course: foreign);
        let conn: &mut PgConnection = tx.as_mut();
        let tool = insert_lti_tool_registration(conn).await.id;
        for (scope, expected) in [
            (LtiToolDeploymentScope::Course(course), [true, false, false]),
            (
                LtiToolDeploymentScope::Organization(org),
                [true, true, false],
            ),
            (LtiToolDeploymentScope::Global, [true, true, true]),
        ] {
            let added = insert(conn, PKeyPolicy::Generate, tool, scope)
                .await
                .unwrap();
            for (course, expected) in [course, sibling, foreign].into_iter().zip(expected) {
                assert_eq!(is_available(conn, tool, course).await, expected);
            }
            if scope == LtiToolDeploymentScope::Global {
                crate::courses::edit_for_testing(conn, sibling, |it| {
                    it.deleted_at = Some(Utc::now());
                })
                .await
                .unwrap();
                assert!(!is_available(conn, tool, sibling).await);
            }
            delete(conn, added.id).await.unwrap();
            assert!(!is_available(conn, tool, course).await);
        }

        // Two cover the course: removing one leaves the other.
        let tool = insert_lti_tool_registration(conn).await.id;
        let everywhere = LtiToolDeploymentScope::Global;
        let only_here = LtiToolDeploymentScope::Course(course);
        insert(conn, PKeyPolicy::Generate, tool, everywhere)
            .await
            .unwrap();
        let first = insert(conn, PKeyPolicy::Generate, tool, only_here)
            .await
            .unwrap();
        delete(conn, first.id).await.unwrap();
        assert!(is_available(conn, tool, course).await);
        lti_tool_registrations::set_state(conn, tool, LtiRegistrationState::Inactive)
            .await
            .unwrap();
        assert!(!is_available(conn, tool, course).await);

        // Last, because the failure aborts the transaction. A concurrent add fails like this.
        insert(
            conn,
            PKeyPolicy::Generate,
            tool,
            LtiToolDeploymentScope::Course(course),
        )
        .await
        .unwrap();
        let taken = insert(
            conn,
            PKeyPolicy::Generate,
            tool,
            LtiToolDeploymentScope::Course(course),
        )
        .await
        .unwrap_err();
        assert!(matches!(
            taken.error_type(),
            ModelErrorType::DatabaseConstraint { constraint, .. }
                if constraint == PLACE_CONSTRAINT
        ));
    }

    #[tokio::test]
    async fn deployments_are_listed_with_the_name_of_their_place() {
        insert_data!(:tx, :user, :org, :course);
        let tool = insert_lti_tool_registration(tx.as_mut()).await.id;
        for scope in [
            LtiToolDeploymentScope::Global,
            LtiToolDeploymentScope::Organization(org),
            LtiToolDeploymentScope::Course(course),
        ] {
            insert(tx.as_mut(), PKeyPolicy::Generate, tool, scope)
                .await
                .unwrap();
        }
        let places = get_by_registration_with_places(tx.as_mut(), tool)
            .await
            .unwrap();
        assert_eq!(places.len(), 3);
        for place in places {
            assert_eq!(
                place.organization_id.is_some(),
                place.organization_name.is_some()
            );
            assert_eq!(place.course_id.is_some(), place.course_name.is_some());
        }
    }
}
