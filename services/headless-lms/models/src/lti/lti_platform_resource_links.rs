//! Links in a platform that open a target here, with the service URLs as received.

use utoipa::ToSchema;

use sqlx::PgTransaction;

use super::lti_score_changes::{self, ScoreChangeKind};
use super::target::LtiTarget;
use crate::prelude::*;

/// Allows sending scores.
pub const SCOPE_SCORE: &str = "https://purl.imsglobal.org/spec/lti-ags/scope/score";
/// A platform's title of a link can be of any length, and staff see it in lists and dialogs.
pub(super) const MAX_SHOWN_TITLE_CHARS: i32 = 255;

/// One link in the platform, and what is known about its line item.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct LtiPlatformResourceLink {
    pub id: Uuid,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
    pub lti_platform_deployment_id: Uuid,
    /// The platform's own id, not this row's.
    pub resource_link_id: String,
    #[schema(value_type = String)]
    pub target: LtiTarget,
    pub title: Option<String>,
    pub context_id: Option<String>,
    pub context_title: Option<String>,
    /// Where scores go. The platform has said that it is this link's.
    pub line_item_url: Option<String>,
    /// Another one that a launch has named.
    pub named_line_item_url: Option<String>,
    /// Why the named one gets no scores. `None` while it is unchecked.
    pub line_item_problem: Option<LtiLineItemProblem>,
    pub line_item_checked_at: Option<DateTime<Utc>>,
    pub line_items_url: Option<String>,
    pub ags_scopes: Vec<String>,
    /// `None` while scores are sent.
    pub scores_stopped_at: Option<DateTime<Utc>>,
}

/// Why no score goes to a line item that a launch named.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type, ToSchema)]
#[sqlx(type_name = "lti_line_item_problem", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum LtiLineItemProblem {
    AnotherLink,
    /// The platform does not say whose it is.
    NoOwner,
    /// The platform does not let this app ask whose it is.
    NoScope,
    /// It is not on the platform's own site.
    AnotherSite,
    Gone,
}

/// Whether a link has a line item for its scores.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type, ToSchema)]
#[sqlx(type_name = "text", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum LtiLineItemStatus {
    Confirmed,
    /// A launch has named one, which has not been found to be the link's.
    Named,
    Missing,
}

/// A link as a launch describes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NewLtiPlatformResourceLink<'a> {
    pub lti_platform_deployment_id: Uuid,
    /// The platform's own id.
    pub resource_link_id: &'a str,
    pub target: LtiTarget,
    pub title: Option<&'a str>,
    pub context_id: Option<&'a str>,
    pub context_title: Option<&'a str>,
    /// Checked before it is used.
    pub line_item_url: Option<&'a str>,
    pub line_items_url: Option<&'a str>,
    pub ags_scopes: &'a [String],
}

/// Stores the link as a launch describes it. Service URLs that the launch leaves out are cleared, but the
/// line item stays until another has been checked, and so do the platform's course and course title. A new
/// target or new scopes get everyone's scores looked at.
pub async fn store_launched(
    conn: &mut PgConnection,
    new: NewLtiPlatformResourceLink<'_>,
) -> ModelResult<LtiPlatformResourceLink> {
    let mut tx = conn.begin().await?;
    // Locked, so that only one of simultaneous launches sees the change.
    let earlier = sqlx::query!(
        "
SELECT target,
  ags_scopes
FROM lti_platform_resource_links
WHERE lti_platform_deployment_id = $1
  AND resource_link_id = $2
  AND deleted_at IS NULL FOR NO KEY UPDATE
        ",
        new.lti_platform_deployment_id,
        new.resource_link_id
    )
    .fetch_optional(&mut *tx)
    .await?;
    let link = sqlx::query_as!(
        LtiPlatformResourceLink,
        r#"
INSERT INTO lti_platform_resource_links AS rl (
    lti_platform_deployment_id,
    resource_link_id,
    target,
    title,
    context_id,
    context_title,
    named_line_item_url,
    line_items_url,
    ags_scopes
  )
VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
ON CONFLICT (lti_platform_deployment_id, resource_link_id, deleted_at) DO UPDATE
SET target = EXCLUDED.target,
  title = EXCLUDED.title,
  context_id = COALESCE(EXCLUDED.context_id, rl.context_id),
  context_title = CASE
    WHEN EXCLUDED.context_id IS NULL THEN COALESCE(EXCLUDED.context_title, rl.context_title)
    ELSE EXCLUDED.context_title
  END,
  line_items_url = EXCLUDED.line_items_url,
  ags_scopes = EXCLUDED.ags_scopes
RETURNING *
        "#,
        new.lti_platform_deployment_id,
        new.resource_link_id,
        new.target as LtiTarget,
        new.title,
        new.context_id,
        new.context_title,
        new.line_item_url,
        new.line_items_url,
        new.ags_scopes
    )
    .fetch_one(&mut *tx)
    .await?;
    let mut has_new_scopes = false;
    if let Some(earlier) = earlier {
        has_new_scopes = link
            .ags_scopes
            .iter()
            .any(|scope| !earlier.ags_scopes.contains(scope));
        if earlier.target != link.target {
            lti_score_changes::link_changed(&mut tx, link.id, None, ScoreChangeKind::Reset).await?;
        } else if has_new_scopes {
            lti_score_changes::link_changed(&mut tx, link.id, None, ScoreChangeKind::Changed)
                .await?;
        }
    }
    let link = name_line_item(&mut tx, link, new.line_item_url, has_new_scopes).await?;
    tx.commit().await?;
    Ok(link)
}

/// Remembers the line item that a launch names, to be checked before a score goes there. One that has a
/// problem is not checked anew, except with other scopes.
async fn name_line_item(
    tx: &mut PgTransaction<'_>,
    link: LtiPlatformResourceLink,
    url: Option<&str>,
    has_new_scopes: bool,
) -> ModelResult<LtiPlatformResourceLink> {
    let is_known = match url {
        None => true,
        Some(url) if link.named_line_item_url.as_deref() == Some(url) => true,
        // Another that was named meanwhile is forgotten, unless it has a problem to show.
        Some(url) => {
            link.line_item_url.as_deref() == Some(url)
                && (link.named_line_item_url.is_none() || link.line_item_problem.is_some())
        }
    };
    if is_known && !(has_new_scopes && link.line_item_problem.is_some()) {
        return Ok(link);
    }
    let named = if is_known {
        link.named_line_item_url.as_deref()
    } else {
        url.filter(|url| link.line_item_url.as_deref() != Some(*url))
    };
    let res = sqlx::query_as!(
        LtiPlatformResourceLink,
        r#"
UPDATE lti_platform_resource_links
SET line_item_url = NULLIF(line_item_url, named_line_item_url),
  named_line_item_url = $2,
  line_item_problem = NULL,
  line_item_checked_at = NULL
WHERE id = $1
RETURNING *
        "#,
        link.id,
        named
    )
    .fetch_one(&mut **tx)
    .await?;
    Ok(res)
}

/// The platform says that the named line item is the link's, so everyone's scores go there from now on. Does
/// nothing if a launch has named another meanwhile. Returns whether scores went elsewhere or nowhere before.
pub async fn confirm_line_item(
    tx: &mut PgTransaction<'_>,
    id: Uuid,
    url: &str,
) -> ModelResult<bool> {
    let is_new = sqlx::query_scalar!(
        r#"
UPDATE lti_platform_resource_links rl
SET line_item_url = $2,
  named_line_item_url = NULL,
  line_item_problem = NULL,
  line_item_checked_at = NULL
FROM (
    SELECT id,
      line_item_url
    FROM lti_platform_resource_links
    WHERE id = $1 FOR NO KEY UPDATE
  ) before
WHERE rl.id = before.id
  AND rl.named_line_item_url = $2
RETURNING before.line_item_url IS DISTINCT FROM $2 AS "is_new!"
        "#,
        id,
        url
    )
    .fetch_optional(&mut **tx)
    .await?
    .unwrap_or(false);
    if is_new {
        lti_score_changes::link_changed(tx, id, None, ScoreChangeKind::Changed).await?;
    }
    Ok(is_new)
}

/// The named line item gets no scores now. Without a `problem` the check had no answer.
pub async fn record_line_item_check(
    conn: &mut PgConnection,
    id: Uuid,
    url: &str,
    problem: Option<LtiLineItemProblem>,
) -> ModelResult<()> {
    sqlx::query!(
        "
UPDATE lti_platform_resource_links
SET line_item_url = CASE
    WHEN $3::lti_line_item_problem IS NULL THEN line_item_url
    ELSE NULLIF(line_item_url, named_line_item_url)
  END,
  line_item_problem = $3,
  line_item_checked_at = now()
WHERE id = $1
  AND named_line_item_url = $2
        ",
        id,
        url,
        problem as Option<LtiLineItemProblem>
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// The platform's site has changed, so line items that were not on it are checked again.
pub async fn recheck_line_items_on_another_site(
    conn: &mut PgConnection,
    registration_id: Uuid,
) -> ModelResult<()> {
    sqlx::query!(
        "
WITH rechecked AS (
  UPDATE lti_platform_resource_links rl
  SET line_item_problem = NULL,
    line_item_checked_at = NULL
  FROM lti_platform_deployments pd
  WHERE pd.id = rl.lti_platform_deployment_id
    AND pd.lti_platform_registration_id = $1
    AND rl.line_item_problem = 'another_site'
    AND rl.deleted_at IS NULL
  RETURNING rl.id
)
INSERT INTO lti_score_changes (lti_platform_resource_link_id, kind)
SELECT id,
  'changed'
FROM rechecked
        ",
        registration_id
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// The platform does not find the line item in use, so it is named again (both in use and named) and gets
/// nothing until checked. An unchecked one that a launch named meanwhile replaces it.
pub async fn doubt_line_item(conn: &mut PgConnection, id: Uuid, url: &str) -> ModelResult<()> {
    sqlx::query!(
        "
UPDATE lti_platform_resource_links
SET line_item_url = CASE
    WHEN line_item_problem IS NOT NULL
    OR named_line_item_url IS NULL
    OR named_line_item_url = line_item_url THEN line_item_url
  END,
  named_line_item_url = CASE
    WHEN line_item_problem IS NULL THEN COALESCE(named_line_item_url, line_item_url)
    ELSE line_item_url
  END,
  line_item_problem = NULL,
  line_item_checked_at = NULL
WHERE id = $1
  AND line_item_url = $2
        ",
        id,
        url
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// Staff want the scores of one learner or of everyone sent again. A line item with a problem is checked
/// anew.
pub async fn send_scores_again(
    tx: &mut PgTransaction<'_>,
    id: Uuid,
    user_id: Option<Uuid>,
) -> ModelResult<()> {
    sqlx::query!(
        "
UPDATE lti_platform_resource_links
SET line_item_problem = NULL,
  line_item_checked_at = NULL
WHERE id = $1
        ",
        id
    )
    .execute(&mut **tx)
    .await?;
    sqlx::query!(
        "DELETE FROM lti_delivery_pauses WHERE lti_platform_resource_link_id = $1",
        id
    )
    .execute(&mut **tx)
    .await?;
    lti_score_changes::link_changed(tx, id, user_id, ScoreChangeKind::Resend).await?;
    Ok(())
}

/// Stops the link's scores, or sends them again. What the platform has stays there. Returns `false` if
/// nothing changed.
pub async fn set_scores_stopped(
    tx: &mut PgTransaction<'_>,
    id: Uuid,
    is_stopped: bool,
) -> ModelResult<bool> {
    let res = sqlx::query!(
        "
UPDATE lti_platform_resource_links
SET scores_stopped_at = CASE
    WHEN $2 THEN now()
  END
WHERE id = $1
  AND (scores_stopped_at IS NOT NULL) <> $2
        ",
        id,
        is_stopped
    )
    .execute(&mut **tx)
    .await?;
    let is_changed = res.rows_affected() > 0;
    if is_changed && !is_stopped {
        lti_score_changes::link_changed(tx, id, None, ScoreChangeKind::Changed).await?;
    }
    Ok(is_changed)
}

/// The live row. An error if there is none. `id` is ours, not the platform's.
pub async fn get_by_id(conn: &mut PgConnection, id: Uuid) -> ModelResult<LtiPlatformResourceLink> {
    let res = sqlx::query_as!(
        LtiPlatformResourceLink,
        r#"
SELECT *
FROM lti_platform_resource_links
WHERE id = $1
  AND deleted_at IS NULL
        "#,
        id
    )
    .fetch_one(conn)
    .await?;
    Ok(res)
}

/// Every link in any platform that opens the target now.
pub async fn get_by_target(
    conn: &mut PgConnection,
    target: LtiTarget,
) -> ModelResult<Vec<LtiPlatformResourceLink>> {
    let res = sqlx::query_as!(
        LtiPlatformResourceLink,
        r#"
SELECT *
FROM lti_platform_resource_links
WHERE target = $1
  AND deleted_at IS NULL
ORDER BY created_at
        "#,
        target as LtiTarget
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

/// Deletes the link, which stops its scores. The next launch through it makes a new row. Does nothing if it
/// is already deleted.
pub async fn delete(conn: &mut PgConnection, id: Uuid) -> ModelResult<()> {
    sqlx::query!(
        r#"
UPDATE lti_platform_resource_links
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

/// Changes the link's titles, line items and scopes as `edit` does. Changes to other fields are ignored.
///
/// Only for test setup: a launch or a check of the line item sets these, and notes scores to send.
pub async fn edit_for_testing(
    conn: &mut PgConnection,
    id: Uuid,
    edit: impl FnOnce(&mut LtiPlatformResourceLink),
) -> ModelResult<()> {
    let mut row = sqlx::query_as!(
        LtiPlatformResourceLink,
        "
SELECT *
FROM lti_platform_resource_links
WHERE id = $1
        ",
        id
    )
    .fetch_one(&mut *conn)
    .await?;
    edit(&mut row);
    sqlx::query!(
        "
UPDATE lti_platform_resource_links
SET title = $2,
  context_title = $3,
  line_item_url = $4,
  named_line_item_url = $5,
  line_item_problem = $6,
  line_item_checked_at = $7,
  line_items_url = $8,
  ags_scopes = $9
WHERE id = $1
        ",
        id,
        row.title,
        row.context_title,
        row.line_item_url,
        row.named_line_item_url,
        row.line_item_problem as Option<LtiLineItemProblem>,
        row.line_item_checked_at,
        row.line_items_url,
        &row.ags_scopes
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// The links that launches from the deployment have made, the oldest first.
pub async fn get_by_deployment(
    conn: &mut PgConnection,
    deployment_id: Uuid,
) -> ModelResult<Vec<LtiPlatformResourceLink>> {
    let res = sqlx::query_as!(
        LtiPlatformResourceLink,
        r#"
SELECT *
FROM lti_platform_resource_links
WHERE lti_platform_deployment_id = $1
  AND deleted_at IS NULL
ORDER BY created_at
        "#,
        deployment_id
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lti::target::CourseContent;
    use crate::test_helper::*;

    #[tokio::test]
    async fn only_a_launch_that_changes_the_link_notes_everyone() {
        insert_data!(:tx);
        let conn: &mut PgConnection = tx.as_mut();
        let registration = insert_lti_platform_registration(conn).await.id;
        let [course, page] = [
            LtiTarget::Content(CourseContent::Course {
                language_group: Uuid::new_v4(),
            }),
            LtiTarget::Content(CourseContent::Page(Uuid::new_v4())),
        ];
        let link = insert_lti_platform_resource_link(conn, registration, course).await;
        let [score, line_item] = [SCOPE_SCORE, "lineitem"].map(str::to_string);
        let (other, both) = ([line_item.clone()], [line_item, score]);
        let reversed = [both[1].clone(), both[0].clone()];

        let same = NewLtiPlatformResourceLink {
            lti_platform_deployment_id: link.lti_platform_deployment_id,
            resource_link_id: &link.resource_link_id,
            target: course,
            title: None,
            context_id: None,
            context_title: None,
            line_item_url: link.line_item_url.as_deref(),
            line_items_url: None,
            ags_scopes: &[],
        };
        let scoped = NewLtiPlatformResourceLink {
            ags_scopes: &both,
            ..same
        };
        let with_line_items = NewLtiPlatformResourceLink {
            line_items_url: Some("https://platform.example.com/lineitems"),
            ..scoped
        };
        for (step, new, expected) in [
            ("the same", same, vec![]),
            (
                "another title",
                NewLtiPlatformResourceLink {
                    title: Some("Renamed"),
                    ..same
                },
                vec![],
            ),
            (
                "no line item",
                NewLtiPlatformResourceLink {
                    line_item_url: None,
                    ..same
                },
                vec![],
            ),
            ("the line item again", same, vec![]),
            (
                "another scope",
                NewLtiPlatformResourceLink {
                    ags_scopes: &other,
                    ..same
                },
                vec![ScoreChangeKind::Changed],
            ),
            (
                "the scope for scores",
                scoped,
                vec![ScoreChangeKind::Changed],
            ),
            (
                "the scopes in another order",
                NewLtiPlatformResourceLink {
                    ags_scopes: &reversed,
                    ..same
                },
                vec![],
            ),
            ("line items", with_line_items, vec![]),
            (
                "another line item, not checked yet",
                NewLtiPlatformResourceLink {
                    line_item_url: Some("https://platform.example.com/lineitems/2/lineitem"),
                    ..with_line_items
                },
                vec![],
            ),
            (
                "another target",
                NewLtiPlatformResourceLink {
                    target: page,
                    ..with_line_items
                },
                vec![ScoreChangeKind::Reset],
            ),
            ("back again", with_line_items, vec![ScoreChangeKind::Reset]),
        ] {
            let stored = store_launched(conn, new).await.unwrap();
            assert_eq!(stored.id, link.id, "{step}");
            assert_eq!(
                take_lti_link_score_changes(conn, link.id).await,
                expected,
                "{step}"
            );
        }
    }

    #[tokio::test]
    async fn a_launch_without_the_platforms_course_keeps_the_stored_one() {
        insert_data!(:tx);
        let conn: &mut PgConnection = tx.as_mut();
        let registration = insert_lti_platform_registration(conn).await.id;
        let link =
            insert_lti_platform_resource_link(conn, registration, LtiTarget::Exam(Uuid::new_v4()))
                .await;
        for (id, title, expected) in [
            (Some("1"), Some("Algebra"), (Some("1"), Some("Algebra"))),
            (None, None, (Some("1"), Some("Algebra"))),
            (None, Some("Renamed"), (Some("1"), Some("Renamed"))),
            (Some("2"), None, (Some("2"), None)),
        ] {
            let new = NewLtiPlatformResourceLink {
                lti_platform_deployment_id: link.lti_platform_deployment_id,
                resource_link_id: &link.resource_link_id,
                target: link.target,
                title: None,
                context_id: id,
                context_title: title,
                line_item_url: None,
                line_items_url: None,
                ags_scopes: &[],
            };
            let stored = store_launched(conn, new).await.unwrap();
            let kept = (
                stored.context_id.as_deref(),
                stored.context_title.as_deref(),
            );
            assert_eq!(kept, expected);
        }
    }
}
