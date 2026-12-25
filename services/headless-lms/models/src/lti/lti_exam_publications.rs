//! Exams published to a platform registration.

use utoipa::ToSchema;

use super::LtiRegistrationState;
use crate::prelude::*;

/// Lets a platform open the exam.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct LtiExamPublication {
    pub id: Uuid,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
    pub exam_id: Uuid,
    pub lti_platform_registration_id: Uuid,
    pub grade_sync: bool,
}

/// A platform that the exam is or can be published to.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct ExamPublicationPlatform {
    pub registration_id: Uuid,
    pub name: String,
    pub state: LtiRegistrationState,
    /// Whether scores are sent to the platform. `None` when the exam is not published to it.
    pub grade_sync: Option<bool>,
}

/// Publishes the exam to the platform, or changes the settings if it already is.
pub async fn upsert(
    conn: &mut PgConnection,
    exam_id: Uuid,
    registration_id: Uuid,
    grade_sync: bool,
) -> ModelResult<LtiExamPublication> {
    let res = sqlx::query_as!(
        LtiExamPublication,
        r#"
INSERT INTO lti_exam_publications (
    exam_id,
    lti_platform_registration_id,
    grade_sync
  )
VALUES ($1, $2, $3)
ON CONFLICT (exam_id, lti_platform_registration_id, deleted_at) DO UPDATE
SET grade_sync = EXCLUDED.grade_sync
RETURNING *
        "#,
        exam_id,
        registration_id,
        grade_sync
    )
    .fetch_one(conn)
    .await?;
    Ok(res)
}

/// `None` means a launch from the platform into the exam must be refused.
pub async fn get_by_exam_and_registration(
    conn: &mut PgConnection,
    exam_id: Uuid,
    registration_id: Uuid,
) -> ModelResult<Option<LtiExamPublication>> {
    let res = sqlx::query_as!(
        LtiExamPublication,
        r#"
SELECT *
FROM lti_exam_publications
WHERE exam_id = $1
  AND lti_platform_registration_id = $2
  AND deleted_at IS NULL
        "#,
        exam_id,
        registration_id
    )
    .fetch_optional(conn)
    .await?;
    Ok(res)
}

/// The publication, locked until the transaction ends, so that changes to it come one after another.
pub async fn get_for_update(
    conn: &mut PgConnection,
    exam_id: Uuid,
    registration_id: Uuid,
) -> ModelResult<Option<LtiExamPublication>> {
    let res = sqlx::query_as!(
        LtiExamPublication,
        r#"
SELECT *
FROM lti_exam_publications
WHERE exam_id = $1
  AND lti_platform_registration_id = $2
  AND deleted_at IS NULL FOR
UPDATE
        "#,
        exam_id,
        registration_id
    )
    .fetch_optional(conn)
    .await?;
    Ok(res)
}

/// What the platform may open.
pub async fn get_by_registration(
    conn: &mut PgConnection,
    registration_id: Uuid,
) -> ModelResult<Vec<LtiExamPublication>> {
    let res = sqlx::query_as!(
        LtiExamPublication,
        r#"
SELECT *
FROM lti_exam_publications
WHERE lti_platform_registration_id = $1
  AND deleted_at IS NULL
ORDER BY created_at
        "#,
        registration_id
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

/// The active platforms, and any other the exam is published to.
pub async fn get_platforms_for_exam(
    conn: &mut PgConnection,
    exam_id: Uuid,
) -> ModelResult<Vec<ExamPublicationPlatform>> {
    let res = sqlx::query_as!(
        ExamPublicationPlatform,
        r#"
SELECT registrations.id AS registration_id,
  registrations.name,
  registrations.state,
  publications.grade_sync AS "grade_sync?"
FROM exams
  JOIN lti_platform_registrations registrations ON registrations.deleted_at IS NULL
  LEFT JOIN lti_exam_publications publications ON publications.exam_id = exams.id
  AND publications.lti_platform_registration_id = registrations.id
  AND publications.deleted_at IS NULL
WHERE exams.id = $1
  AND exams.deleted_at IS NULL
  AND (
    registrations.state = 'active'
    OR publications.id IS NOT NULL
  )
ORDER BY registrations.name,
  registrations.id
        "#,
        exam_id
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

/// Unpublishes the exam. The platform's links and the scores it has stay.
pub async fn delete(conn: &mut PgConnection, id: Uuid) -> ModelResult<()> {
    sqlx::query!(
        r#"
UPDATE lti_exam_publications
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
    use crate::lti::lti_platform_registrations;
    use crate::test_helper::*;

    #[tokio::test]
    async fn publishing_twice_changes_the_settings() {
        insert_data!(:tx, user: _user, :org);
        let registration = insert_lti_platform_registration(tx.as_mut()).await.id;
        let exam = insert_lti_test_exam(tx.as_mut(), org).await;
        let first = upsert(tx.as_mut(), exam, registration, false)
            .await
            .unwrap();
        let second = upsert(tx.as_mut(), exam, registration, true).await.unwrap();
        assert_eq!(first.id, second.id);
        assert!(second.grade_sync);

        delete(tx.as_mut(), second.id).await.unwrap();
        assert_eq!(
            get_by_exam_and_registration(tx.as_mut(), exam, registration)
                .await
                .unwrap(),
            None
        );
        let third = upsert(tx.as_mut(), exam, registration, true).await.unwrap();
        assert_ne!(first.id, third.id);
    }

    #[tokio::test]
    async fn a_platform_lists_only_what_is_still_published_to_it() {
        insert_data!(:tx, user: _user, :org);
        let platform = insert_lti_platform_registration(tx.as_mut()).await.id;
        let other = insert_lti_platform_registration(tx.as_mut()).await.id;
        let exam = insert_lti_test_exam(tx.as_mut(), org).await;
        let removed = insert_lti_test_exam(tx.as_mut(), org).await;
        let elsewhere = insert_lti_test_exam(tx.as_mut(), org).await;
        let published = upsert(tx.as_mut(), exam, platform, true).await.unwrap();
        let old = upsert(tx.as_mut(), removed, platform, true).await.unwrap();
        delete(tx.as_mut(), old.id).await.unwrap();
        upsert(tx.as_mut(), elsewhere, other, true).await.unwrap();
        let publications = get_by_registration(tx.as_mut(), platform).await.unwrap();
        assert_eq!(publications, [published]);
    }

    #[tokio::test]
    async fn an_exam_lists_the_active_platforms_and_those_it_is_published_to() {
        insert_data!(:tx, user: _user, :org);
        let exam = insert_lti_test_exam(tx.as_mut(), org).await;
        let other_exam = insert_lti_test_exam(tx.as_mut(), org).await;
        let mut registrations = Vec::new();
        for state in [
            LtiRegistrationState::Active,
            LtiRegistrationState::Inactive,
            LtiRegistrationState::Inactive,
            LtiRegistrationState::Pending,
        ] {
            let id = insert_lti_platform_registration(tx.as_mut()).await.id;
            lti_platform_registrations::set_state(tx.as_mut(), id, state)
                .await
                .unwrap();
            registrations.push(id);
        }
        let (active, published) = (registrations[0], registrations[1]);
        upsert(tx.as_mut(), other_exam, active, true).await.unwrap();
        upsert(tx.as_mut(), exam, published, true).await.unwrap();

        let mut platforms: Vec<_> = get_platforms_for_exam(tx.as_mut(), exam)
            .await
            .unwrap()
            .into_iter()
            .map(|platform| (platform.registration_id, platform.grade_sync))
            .filter(|(id, _)| registrations.contains(id))
            .collect();
        let mut expected = vec![(active, None), (published, Some(true))];
        platforms.sort();
        expected.sort();
        assert_eq!(platforms, expected);
    }
}
