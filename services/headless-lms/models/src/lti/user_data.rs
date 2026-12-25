//! Deletion of a user's LTI data. Every LTI table with a `user_id` must be covered here.

use crate::prelude::*;

/// Deletes the user's LTI data for good, because `sub`s are personal data. Only an account link with exam
/// history and the launch log stay, the log without the user and the claims.
pub async fn delete_all(tx: &mut PgConnection, user_id: Uuid) -> ModelResult<()> {
    // Before the links go: launches made while signed out have the `sub` but no user.
    sqlx::query!(
        r#"
UPDATE lti_launches
SET claims = NULL
FROM lti_user_links
WHERE lti_user_links.user_id = $1
  AND lti_launches.lti_platform_registration_id = lti_user_links.lti_platform_registration_id
  AND lti_launches.claims->>'sub' = lti_user_links.sub
        "#,
        user_id
    )
    .execute(&mut *tx)
    .await?;
    // Before what tells that an exam was opened.
    crate::lti::lti_user_links::delete_for_deleted_account(tx, user_id).await?;
    sqlx::query!("DELETE FROM lti_score_changes WHERE user_id = $1", user_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query!("DELETE FROM lti_scores WHERE user_id = $1", user_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query!(
        "DELETE FROM lti_platform_link_users WHERE user_id = $1",
        user_id
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        "DELETE FROM lti_tool_resource_link_users WHERE user_id = $1",
        user_id
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!("DELETE FROM lti_tool_notices WHERE user_id = $1", user_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query!(
        "DELETE FROM lti_tool_score_log_entries WHERE user_id = $1",
        user_id
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!("DELETE FROM lti_tool_user_ids WHERE user_id = $1", user_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query!(
        "UPDATE lti_launches SET user_id = NULL, claims = NULL WHERE user_id = $1",
        user_id
    )
    .execute(&mut *tx)
    .await?;
    Ok(())
}

/// How many rows each table that [`delete_all`] empties of the user has of them, by table name.
pub async fn count_rows_by_table(
    conn: &mut PgConnection,
    user_id: Uuid,
) -> ModelResult<Vec<(String, i64)>> {
    let rows = sqlx::query!(
        r#"
SELECT 'lti_launches' AS "table_name!",
  COUNT(*) AS "count!"
FROM lti_launches
WHERE user_id = $1
UNION ALL
SELECT 'lti_platform_link_users',
  COUNT(*)
FROM lti_platform_link_users
WHERE user_id = $1
UNION ALL
SELECT 'lti_score_changes',
  COUNT(*)
FROM lti_score_changes
WHERE user_id = $1
UNION ALL
SELECT 'lti_scores',
  COUNT(*)
FROM lti_scores
WHERE user_id = $1
UNION ALL
SELECT 'lti_tool_notices',
  COUNT(*)
FROM lti_tool_notices
WHERE user_id = $1
UNION ALL
SELECT 'lti_tool_resource_link_users',
  COUNT(*)
FROM lti_tool_resource_link_users
WHERE user_id = $1
UNION ALL
SELECT 'lti_tool_score_log_entries',
  COUNT(*)
FROM lti_tool_score_log_entries
WHERE user_id = $1
UNION ALL
SELECT 'lti_tool_user_ids',
  COUNT(*)
FROM lti_tool_user_ids
WHERE user_id = $1
ORDER BY 1
        "#,
        user_id
    )
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| (row.table_name, row.count))
        .collect())
}

/// The table and column names of everything in the LTI tables that names a user: the columns called
/// `user_id`, and whatever else refers to `users`.
pub async fn get_user_columns(conn: &mut PgConnection) -> ModelResult<Vec<(String, String)>> {
    let rows = sqlx::query!(
        r#"
SELECT table_name::text AS "table_name!",
  column_name::text AS "column_name!"
FROM information_schema.columns
WHERE table_schema = 'public'
  AND table_name LIKE 'lti\_%'
  AND column_name = 'user_id'
UNION
SELECT c.relname::text,
  a.attname::text
FROM pg_constraint fk
  JOIN pg_class c ON c.oid = fk.conrelid
  JOIN pg_attribute a ON a.attrelid = fk.conrelid
  AND a.attnum = ANY(fk.conkey)
WHERE fk.contype = 'f'
  AND fk.confrelid = 'public.users'::regclass
  AND c.relname LIKE 'lti\_%'
        "#
    )
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| (row.table_name, row.column_name))
        .collect())
}

/// The names of the LTI tables that hold a platform's or tool's id for a person.
pub async fn get_tables_with_a_sub(conn: &mut PgConnection) -> ModelResult<Vec<String>> {
    let res = sqlx::query_scalar!(
        r#"
SELECT DISTINCT table_name::text AS "table_name!"
FROM information_schema.columns
WHERE table_schema = 'public'
  AND table_name LIKE 'lti\_%'
  AND (
    column_name IN ('sub', 'platform_user_id')
    OR column_name LIKE '%\_sub'
  )
ORDER BY 1
        "#
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use secrecy::ExposeSecret;

    use super::*;
    use crate::lti::lti_launches::{self, LtiLaunchOutcome, NewLtiLaunch};
    use crate::lti::lti_score_changes::{self, ScoreChangeKind};
    use crate::lti::lti_scores;
    use crate::lti::lti_service_calls::{self, LtiPlatformService, NewLtiServiceCall};
    use crate::lti::lti_tool_score_log_entries::{self, NewLtiToolScoreLogEntry};
    use crate::lti::{
        LtiRole, lti_platform_link_users, lti_tool_notices, lti_tool_resource_link_users,
        lti_tool_user_ids, lti_user_links, target::LtiTarget,
    };
    use crate::test_helper::*;

    /// Tables whose rows of a deleted account are removed for good.
    const TABLES_WITH_A_USER: [&str; 8] = [
        "lti_launches",
        "lti_platform_link_users",
        "lti_score_changes",
        "lti_scores",
        "lti_tool_notices",
        "lti_tool_resource_link_users",
        "lti_tool_score_log_entries",
        "lti_tool_user_ids",
    ];

    /// Tables of which a deleted account's rows may stay.
    const KEPT: [&str; 1] = ["lti_user_links"];

    #[tokio::test]
    async fn deleting_the_account_takes_its_lti_data() {
        insert_data!(:tx, :user, :org, :course);
        insert_data!(tx: tx; user: other_user);
        let registration = insert_lti_platform_registration(tx.as_mut()).await.id;
        let tool = insert_lti_tool_registration(tx.as_mut()).await.id;
        let placement = insert_lti_tool_resource_link(tx.as_mut(), tool, course)
            .await
            .id;
        let exam = Uuid::new_v4();
        let target = LtiTarget::Exam(exam);
        let link = insert_lti_platform_resource_link(tx.as_mut(), registration, target)
            .await
            .id;
        let mut launches = Vec::new();
        for (who, sub) in [(user, "1"), (other_user, "2")] {
            lti_user_links::insert(tx.as_mut(), registration, &sub.into(), who)
                .await
                .unwrap();
            lti_platform_link_users::record(tx.as_mut(), link, who, target, true)
                .await
                .unwrap();
            lti_tool_user_ids::sub_for(tx.as_mut(), tool, who)
                .await
                .unwrap();
            lti_tool_notices::record(tx.as_mut(), who, tool, Default::default())
                .await
                .unwrap();
            lti_tool_resource_link_users::record(tx.as_mut(), placement, who)
                .await
                .unwrap();
            let entry = NewLtiToolScoreLogEntry {
                lti_tool_resource_link_id: placement,
                user_id: Some(who),
                outcome: "locked",
                tool_timestamp: Utc::now(),
                score_given: Some(1.0),
                score_maximum: Some(1.0),
                received_at: Utc::now(),
            };
            lti_tool_score_log_entries::record(tx.as_mut(), entry)
                .await
                .unwrap();
            let changed = ScoreChangeKind::Changed;
            lti_score_changes::link_changed(tx.as_mut(), link, Some(who), changed)
                .await
                .unwrap();
            lti_score_changes::merge(tx.as_mut(), registration)
                .await
                .unwrap();
            // This one is not merged yet.
            lti_score_changes::link_changed(tx.as_mut(), link, Some(who), changed)
                .await
                .unwrap();
            let claims = serde_json::json!({ "sub": sub });
            let launch = NewLtiLaunch {
                role: LtiRole::Tool,
                registration_id: Some(registration),
                deployment_id: None,
                message_type: None,
                target: Some(&target.to_string()),
                outcome: LtiLaunchOutcome::Succeeded,
                error_code: None,
                error_detail: None,
                user_id: Some(who),
                claims: Some(&claims),
            };
            let signed_out = NewLtiLaunch {
                user_id: None,
                ..launch
            };
            for launch in [launch, signed_out] {
                launches.push(lti_launches::record(tx.as_mut(), launch).await.unwrap());
            }
        }
        let score = lti_scores::get_by_exam(tx.as_mut(), exam)
            .await
            .unwrap()
            .into_iter()
            .find(|score| score.user_id == user)
            .unwrap();
        let call = lti_service_calls::insert(
            tx.as_mut(),
            NewLtiServiceCall {
                lti_platform_registration_id: registration,
                lti_score_id: Some(score.id),
                service: LtiPlatformService::Scores,
                http_method: "POST",
                url: "https://moodle.example.com/scores",
                http_status: Some(200),
                duration_ms: 5,
                succeeded: true,
                error_message: None,
                started_at: Utc::now(),
            },
        )
        .await
        .unwrap();
        assert_eq!(call.lti_score_id, Some(score.id));

        crate::users::delete_user(tx.as_mut(), user).await.unwrap();

        for (who, expected) in [(user, 0), (other_user, 1)] {
            let counts = count_rows_by_table(tx.as_mut(), who).await.unwrap();
            assert_eq!(
                counts,
                TABLES_WITH_A_USER.map(|table| (table.to_string(), expected))
            );
        }
        // They opened an exam.
        for (who, sub) in [(user, "1"), (other_user, "2")] {
            let links = lti_user_links::get_by_user_with_platform(tx.as_mut(), who)
                .await
                .unwrap();
            let subs: Vec<_> = links.iter().map(|link| link.sub.expose_secret()).collect();
            assert_eq!(subs, [sub]);
        }
        let mut users_and_claims = Vec::new();
        for id in launches {
            let launch = lti_launches::get_by_id(tx.as_mut(), id).await.unwrap();
            users_and_claims.push((launch.user_id, launch.claims.is_some()));
        }
        assert_eq!(
            users_and_claims,
            [
                (None, false),
                (None, false),
                (Some(other_user), true),
                (None, true)
            ]
        );
    }

    /// Columns that name a user but are not the row's subject: the row outlives that account.
    const KEPT_REFERENCES: [(&str, &str); 1] = [("lti_user_links", "unlinked_by")];

    /// Fails when a new LTI table names a user: cover it in `delete_all` and in the test above.
    #[tokio::test]
    async fn every_table_with_a_user_is_covered() {
        insert_data!(:tx);
        let columns = get_user_columns(tx.as_mut()).await.unwrap();
        let columns: BTreeSet<(&str, &str)> = columns
            .iter()
            .map(|(table, column)| (table.as_str(), column.as_str()))
            .collect();
        let covered: BTreeSet<(&str, &str)> = TABLES_WITH_A_USER
            .iter()
            .chain(&KEPT)
            .map(|table| (*table, "user_id"))
            .chain(KEPT_REFERENCES)
            .collect();
        assert_eq!(columns, covered);
    }

    /// Tables that hold a platform's or tool's id for a person. `delete_all` finds these rows
    /// through the user's links and tool identities.
    const TABLES_WITH_A_SUB: [&str; 2] = ["lti_tool_user_ids", "lti_user_links"];

    /// A `sub` names a person without a `user_id`. Cover a new table in `delete_all`, then list it.
    #[tokio::test]
    async fn every_table_with_a_sub_is_covered() {
        insert_data!(:tx);
        let tables = get_tables_with_a_sub(tx.as_mut()).await.unwrap();
        assert_eq!(tables, TABLES_WITH_A_SUB);
    }
}
