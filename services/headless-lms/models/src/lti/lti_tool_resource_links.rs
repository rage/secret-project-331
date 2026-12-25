//! Placements of a tool in course content.

use std::collections::{BTreeMap, HashMap, HashSet};

use headless_lms_utils::document_schema_processor::{GutenbergBlock, walk};
use utoipa::ToSchema;

use crate::exercises::Exercise;
use crate::lti::lti_tool_registrations;
use crate::prelude::*;

/// The block that places a tool on a page. Its only attribute is [`LINK_ID_ATTRIBUTE`].
pub const LTI_TOOL_BLOCK: &str = "moocfi/lti-tool";
pub const LINK_ID_ATTRIBUTE: &str = "resourceLinkId";

/// The kind of place where a tool is in a course.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type, ToSchema)]
#[sqlx(type_name = "lti_tool_placement", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum LtiToolPlacement {
    /// A block in a page.
    Block,
    /// An exercise whose score the tool reports.
    Exercise,
    /// A link of the whole course.
    CourseLink,
}

/// The id is the resource link id the tool sees.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct LtiToolResourceLink {
    pub id: Uuid,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
    pub lti_tool_registration_id: Uuid,
    pub course_id: Uuid,
    pub placement: LtiToolPlacement,
    /// Only for [`LtiToolPlacement::Exercise`]; `None` until the exercise has been saved.
    pub exercise_id: Option<Uuid>,
    pub title: String,
    pub description: Option<String>,
    /// `None` opens the tool's own `target_link_uri`.
    pub target_link_uri: Option<String>,
    /// An object of strings. The tool's own win over them.
    pub custom_parameters: serde_json::Value,
    pub opens_in_new_window: bool,
}

impl LtiToolResourceLink {
    /// The line item of a saved exercise has the id of its link.
    pub fn has_line_item(&self) -> bool {
        self.exercise_id.is_some()
    }
}

/// A placement to add. Only one with the placement `Exercise` may have an `exercise_id`.
#[derive(Debug, Clone, PartialEq)]
pub struct NewLtiToolResourceLink {
    pub lti_tool_registration_id: Uuid,
    pub course_id: Uuid,
    pub placement: LtiToolPlacement,
    pub exercise_id: Option<Uuid>,
    pub title: String,
    pub description: Option<String>,
    pub target_link_uri: Option<String>,
    pub custom_parameters: BTreeMap<String, String>,
    pub opens_in_new_window: bool,
}

/// How a link opens, which teachers edit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LtiToolResourceLinkSettings {
    pub title: String,
    pub description: Option<String>,
    /// `None` opens the tool's own start page.
    pub target_link_uri: Option<String>,
    pub custom_parameters: BTreeMap<String, String>,
    pub opens_in_new_window: bool,
}

/// Adds a placement. Does not check that the tool is available in the course.
pub async fn insert(
    conn: &mut PgConnection,
    pkey_policy: PKeyPolicy<Uuid>,
    new: &NewLtiToolResourceLink,
) -> ModelResult<LtiToolResourceLink> {
    let res = sqlx::query_as!(
        LtiToolResourceLink,
        r#"
INSERT INTO lti_tool_resource_links (
    id,
    lti_tool_registration_id,
    course_id,
    placement,
    exercise_id,
    title,
    description,
    target_link_uri,
    custom_parameters,
    opens_in_new_window
  )
VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
RETURNING *
        "#,
        pkey_policy.into_uuid(),
        new.lti_tool_registration_id,
        new.course_id,
        new.placement as LtiToolPlacement,
        new.exercise_id,
        new.title,
        new.description,
        new.target_link_uri,
        serde_json::to_value(&new.custom_parameters)?,
        new.opens_in_new_window
    )
    .fetch_one(conn)
    .await?;
    Ok(res)
}

/// The live row. An error if there is none.
pub async fn get_by_id(conn: &mut PgConnection, id: Uuid) -> ModelResult<LtiToolResourceLink> {
    let res = sqlx::query_as!(
        LtiToolResourceLink,
        r#"
SELECT *
FROM lti_tool_resource_links
WHERE id = $1
  AND deleted_at IS NULL
        "#,
        id
    )
    .fetch_one(conn)
    .await?;
    Ok(res)
}

/// Every placement in the course, oldest first.
pub async fn get_by_course(
    conn: &mut PgConnection,
    course_id: Uuid,
) -> ModelResult<Vec<LtiToolResourceLink>> {
    let res = sqlx::query_as!(
        LtiToolResourceLink,
        r#"
SELECT *
FROM lti_tool_resource_links
WHERE course_id = $1
  AND deleted_at IS NULL
ORDER BY created_at
        "#,
        course_id
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

/// The placement whose tool the exercise uses.
pub async fn get_by_exercise(
    conn: &mut PgConnection,
    exercise_id: Uuid,
) -> ModelResult<Option<LtiToolResourceLink>> {
    let res = sqlx::query_as!(
        LtiToolResourceLink,
        r#"
SELECT *
FROM lti_tool_resource_links
WHERE exercise_id = $1
  AND deleted_at IS NULL
        "#,
        exercise_id
    )
    .fetch_optional(conn)
    .await?;
    Ok(res)
}

/// The ids of those links for which a live page of their course has a block, at any depth, with the
/// link's id in its attribute.
pub async fn get_ids_in_blocks_on_course_pages(
    conn: &mut PgConnection,
    links: &[&LtiToolResourceLink],
    block_name: &str,
    id_attribute: &str,
) -> ModelResult<HashSet<Uuid>> {
    if links.is_empty() {
        return Ok(HashSet::new());
    }
    let ids: Vec<Uuid> = links.iter().map(|link| link.id).collect();
    let course_ids: Vec<Uuid> = links.iter().map(|link| link.course_id).collect();
    // Materialized, so that each page is searched once and not once per link.
    let res = sqlx::query_scalar!(
        r#"
WITH placed AS MATERIALIZED (
  SELECT p.course_id,
    block->'attributes'->$4::text AS link_id
  FROM pages p
    CROSS JOIN LATERAL jsonb_path_query(
      p.content,
      'strict $.** ? (@.name == $name)',
      jsonb_build_object('name', $3::text)
    ) AS block
  WHERE p.course_id = ANY($2::uuid [])
    AND p.deleted_at IS NULL
)
SELECT DISTINCT link.id AS "id!"
FROM UNNEST($1::uuid [], $2::uuid []) AS link(id, course_id)
  JOIN placed ON placed.course_id = link.course_id
  AND placed.link_id = to_jsonb(link.id::text)
        "#,
        &ids,
        &course_ids,
        block_name,
        id_attribute
    )
    .fetch_all(conn)
    .await?;
    Ok(res.into_iter().collect())
}

/// The ids of those links whose exercise is in their course, still uses a tool, and is live with its
/// page.
pub async fn get_ids_with_live_exercises(
    conn: &mut PgConnection,
    links: &[&LtiToolResourceLink],
) -> ModelResult<HashSet<Uuid>> {
    if links.is_empty() {
        return Ok(HashSet::new());
    }
    let ids: Vec<Uuid> = links.iter().map(|link| link.id).collect();
    let exercise_ids: Vec<Option<Uuid>> = links.iter().map(|link| link.exercise_id).collect();
    let course_ids: Vec<Uuid> = links.iter().map(|link| link.course_id).collect();
    let res = sqlx::query_scalar!(
        r#"
SELECT link.id AS "id!"
FROM UNNEST($1::uuid [], $2::uuid [], $3::uuid []) AS link(id, exercise_id, course_id)
  JOIN exercises e ON e.id = link.exercise_id
  AND e.course_id = link.course_id
  JOIN pages p ON p.id = e.page_id
WHERE e.uses_lti_tool
  AND e.deleted_at IS NULL
  AND p.deleted_at IS NULL
        "#,
        &ids,
        &exercise_ids as &[Option<Uuid>],
        &course_ids
    )
    .fetch_all(conn)
    .await?;
    Ok(res.into_iter().collect())
}

/// The courses that a course was copied from, the nearest first. Deleted ones count.
pub async fn get_copy_history(conn: &mut PgConnection, course_id: Uuid) -> ModelResult<Vec<Uuid>> {
    let res = sqlx::query_scalar!(
        r#"
WITH RECURSIVE history AS (
  SELECT copied_from AS course_id,
    1 AS distance
  FROM courses
  WHERE id = $1
  UNION ALL
  SELECT c.copied_from,
    h.distance + 1
  FROM history h
    JOIN courses c ON c.id = h.course_id
  WHERE h.distance < 100
)
SELECT course_id AS "course_id!"
FROM history
WHERE course_id IS NOT NULL
ORDER BY distance
        "#,
        course_id
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

/// The links that a link came from when its course was copied, the nearest first. Deleted ones count.
/// Copying a course makes each new id from the course's and the source's, so no link stores its source.
pub async fn get_link_copy_history(conn: &mut PgConnection, id: Uuid) -> ModelResult<Vec<Uuid>> {
    let res = sqlx::query_scalar!(
        r#"
WITH RECURSIVE history AS (
  SELECT id,
    course_id,
    0 AS distance
  FROM lti_tool_resource_links
  WHERE id = $1
  UNION ALL
  SELECT source.id,
    source.course_id,
    h.distance + 1
  FROM history h
    JOIN courses c ON c.id = h.course_id
    JOIN lti_tool_resource_links source ON source.course_id = c.copied_from
    AND uuid_generate_v5(c.id, source.id::text) = h.id
  WHERE h.distance < 100
)
SELECT id AS "id!"
FROM history
WHERE distance > 0
ORDER BY distance
        "#,
        id
    )
    .fetch_all(conn)
    .await?;
    Ok(res)
}

/// Changes only what a teacher edits, so that an exercise that the link got since it was read stays.
pub async fn update_settings(
    conn: &mut PgConnection,
    id: Uuid,
    settings: &LtiToolResourceLinkSettings,
) -> ModelResult<LtiToolResourceLink> {
    let res = sqlx::query_as!(
        LtiToolResourceLink,
        r#"
UPDATE lti_tool_resource_links
SET title = $2,
  description = $3,
  target_link_uri = $4,
  custom_parameters = $5,
  opens_in_new_window = $6
WHERE id = $1
  AND deleted_at IS NULL
RETURNING *
        "#,
        id,
        settings.title,
        settings.description,
        settings.target_link_uri,
        serde_json::to_value(&settings.custom_parameters)?,
        settings.opens_in_new_window
    )
    .fetch_one(conn)
    .await?;
    Ok(res)
}

/// Deletes the placement: the tool can no longer be opened through it, nor send scores for it. Does nothing
/// if it is already deleted.
pub async fn delete(conn: &mut PgConnection, id: Uuid) -> ModelResult<()> {
    sqlx::query!(
        r#"
UPDATE lti_tool_resource_links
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

/// Makes the link the exercise's own and returns the id to store in the task: that of a copy if the
/// link is deleted or another exercise's. `None` means that the link cannot be used and nothing was
/// changed; the caller must refuse the save. An exam's exercise is an error.
///
/// `stored_link_id` is what the task held before: that link is accepted even when deleted.
pub async fn attach_exercise(
    conn: &mut PgConnection,
    link_id: Uuid,
    stored_link_id: Option<Uuid>,
    exercise: &Exercise,
) -> ModelResult<Option<Uuid>> {
    let course_id = exercise.get_course_id()?;
    let link = sqlx::query_as!(
        LtiToolResourceLink,
        r#"
SELECT *
FROM lti_tool_resource_links
WHERE id = $1
FOR NO KEY UPDATE
        "#,
        link_id
    )
    .fetch_optional(&mut *conn)
    .await?;
    let is_live = link.as_ref().is_some_and(|link| link.deleted_at.is_none());
    if !is_live && stored_link_id == Some(link_id) {
        return Ok(Some(link_id));
    }
    let Some(link) = link
        .filter(|link| link.course_id == course_id && link.placement == LtiToolPlacement::Exercise)
    else {
        return Ok(None);
    };
    if is_live && link.exercise_id == Some(exercise.id) {
        return Ok(Some(link.id));
    }

    // Restoring a page brings its tool back only while the tool exists.
    if !is_live
        && lti_tool_registrations::get_by_id(conn, link.lti_tool_registration_id)
            .await
            .optional()?
            .is_none()
    {
        return Ok(None);
    }

    let own_link_id = if is_live && link.exercise_id.is_none() {
        link.id
    } else {
        let Some(clone_id) = clone_for_exercise(conn, link.id, course_id).await? else {
            return Ok(None);
        };
        clone_id
    };
    // An exercise has at most one live link.
    if let Some(current) = get_by_exercise(conn, exercise.id).await? {
        delete(conn, current.id).await?;
    }
    set_exercise(conn, own_link_id, exercise.id).await?;
    Ok(Some(own_link_id))
}

/// Copies an exercise's link, even a deleted one, for an exercise of the target course that is not
/// saved yet. `None` if there is no such exercise link.
pub async fn clone_for_exercise(
    conn: &mut PgConnection,
    link_id: Uuid,
    target_course_id: Uuid,
) -> ModelResult<Option<Uuid>> {
    copy_settings(conn, link_id, target_course_id, true).await
}

/// Copies the links that the tool blocks name from one course to another, and points the blocks at
/// the copies. Blocks with the same link share its copy. A block whose link is deleted or not of
/// the source course is dropped, as in a course copy.
pub async fn copy_links_of_blocks(
    conn: &mut PgConnection,
    blocks: Vec<GutenbergBlock>,
    source_course_id: Uuid,
    target_course_id: Uuid,
) -> ModelResult<Vec<GutenbergBlock>> {
    let mut link_ids = HashSet::new();
    walk(&blocks, &mut |block, _| {
        link_ids.extend(named_link(block).and_then(|id| id.parse::<Uuid>().ok()));
    });
    let mut copies = HashMap::new();
    for link_id in link_ids {
        let is_copied = get_by_id(conn, link_id)
            .await
            .optional()?
            .is_some_and(|link| link.course_id == source_course_id);
        if is_copied
            && let Some(copy_id) = copy_settings(conn, link_id, target_course_id, false).await?
        {
            copies.insert(link_id, copy_id);
        }
    }
    Ok(point_at_copies(blocks, &copies))
}

fn point_at_copies(
    blocks: Vec<GutenbergBlock>,
    copies: &HashMap<Uuid, Uuid>,
) -> Vec<GutenbergBlock> {
    blocks
        .into_iter()
        .filter_map(|mut block| {
            if let Some(link_id) = named_link(&block) {
                let copy_id = copies.get(&link_id.parse().ok()?)?;
                let copy_id = serde_json::Value::String(copy_id.to_string());
                block
                    .attributes
                    .insert(LINK_ID_ATTRIBUTE.to_string(), copy_id);
            }
            block.inner_blocks = point_at_copies(block.inner_blocks, copies);
            Some(block)
        })
        .collect()
}

/// The id in a tool block. `None` for other blocks and before a tool has been picked.
pub fn named_link(block: &GutenbergBlock) -> Option<&str> {
    (block.name == LTI_TOOL_BLOCK)
        .then(|| block.attributes.get(LINK_ID_ATTRIBUTE)?.as_str())
        .flatten()
}

/// The `clientId` of a tool block, at any depth, whose link is not one of the course's, deleted
/// ones included.
pub async fn find_block_with_foreign_link(
    conn: &mut PgConnection,
    blocks: &[GutenbergBlock],
    course_id: Option<Uuid>,
) -> ModelResult<Option<Uuid>> {
    let mut named = Vec::new();
    walk(blocks, &mut |block, _| {
        if let Some(link_id) = named_link(block).and_then(|id| id.parse::<Uuid>().ok()) {
            named.push((block.client_id, link_id));
        }
    });
    if named.is_empty() {
        return Ok(None);
    }
    let link_ids: Vec<Uuid> = named.iter().map(|(_, link_id)| *link_id).collect();
    let own: HashSet<Uuid> = sqlx::query_scalar!(
        r#"
SELECT id
FROM lti_tool_resource_links
WHERE id = ANY($1)
  AND course_id = $2
        "#,
        &link_ids,
        course_id
    )
    .fetch_all(conn)
    .await?
    .into_iter()
    .collect();
    Ok(named
        .into_iter()
        .find(|(_, link_id)| !own.contains(link_id))
        .map(|(block_id, _)| block_id))
}

/// A new link in the target course with the settings of `link_id`, live even if that is deleted.
async fn copy_settings(
    conn: &mut PgConnection,
    link_id: Uuid,
    target_course_id: Uuid,
    is_of_exercise: bool,
) -> ModelResult<Option<Uuid>> {
    let copy_id = sqlx::query_scalar!(
        r#"
INSERT INTO lti_tool_resource_links (
    lti_tool_registration_id,
    course_id,
    placement,
    title,
    description,
    target_link_uri,
    custom_parameters,
    opens_in_new_window
  )
SELECT rl.lti_tool_registration_id,
  c.id,
  rl.placement,
  rl.title,
  rl.description,
  rl.target_link_uri,
  rl.custom_parameters,
  rl.opens_in_new_window
FROM lti_tool_resource_links rl
  JOIN courses c ON c.id = $2
WHERE rl.id = $1
  AND (rl.placement = 'exercise') = $3
RETURNING id
        "#,
        link_id,
        target_course_id,
        is_of_exercise
    )
    .fetch_optional(conn)
    .await?;
    Ok(copy_id)
}

async fn set_exercise(conn: &mut PgConnection, id: Uuid, exercise_id: Uuid) -> ModelResult<()> {
    sqlx::query!(
        r#"
UPDATE lti_tool_resource_links
SET exercise_id = $2
WHERE id = $1
  AND deleted_at IS NULL
        "#,
        id,
        exercise_id
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// Moves the link to another tool, course, placement or exercise, or deletes or restores it, as `edit`
/// does. Changes to other fields are ignored: use [`update_settings`] for them.
///
/// Only for test setup: a link otherwise stays where it was made.
pub async fn edit_for_testing(
    conn: &mut PgConnection,
    id: Uuid,
    edit: impl FnOnce(&mut LtiToolResourceLink),
) -> ModelResult<()> {
    let mut row = sqlx::query_as!(
        LtiToolResourceLink,
        "
SELECT *
FROM lti_tool_resource_links
WHERE id = $1
        ",
        id
    )
    .fetch_one(&mut *conn)
    .await?;
    edit(&mut row);
    sqlx::query!(
        "
UPDATE lti_tool_resource_links
SET deleted_at = $2,
  lti_tool_registration_id = $3,
  course_id = $4,
  placement = $5,
  exercise_id = $6
WHERE id = $1
        ",
        id,
        row.deleted_at,
        row.lti_tool_registration_id,
        row.course_id,
        row.placement as LtiToolPlacement,
        row.exercise_id
    )
    .execute(conn)
    .await?;
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::exercises;
    use crate::test_helper::*;

    /// An exercise link that no exercise has.
    pub(crate) async fn insert_link(conn: &mut PgConnection, course: Uuid) -> LtiToolResourceLink {
        let tool = insert_lti_tool_registration(conn).await.id;
        insert(
            conn,
            PKeyPolicy::Generate,
            &NewLtiToolResourceLink {
                lti_tool_registration_id: tool,
                course_id: course,
                placement: LtiToolPlacement::Exercise,
                exercise_id: None,
                title: "Simulation".to_string(),
                description: None,
                target_link_uri: Some("https://tool.example.com/1".to_string()),
                custom_parameters: BTreeMap::from([("level".to_string(), "2".to_string())]),
                opens_in_new_window: true,
            },
        )
        .await
        .unwrap()
    }

    /// The link of a tool block.
    pub(crate) async fn insert_block_link(
        conn: &mut PgConnection,
        course: Uuid,
    ) -> LtiToolResourceLink {
        let id = insert_link(conn, course).await.id;
        edit_for_testing(conn, id, |it| it.placement = LtiToolPlacement::Block)
            .await
            .unwrap();
        get_by_id(conn, id).await.unwrap()
    }

    async fn new_exercise(
        conn: &mut PgConnection,
        course: Uuid,
        page: Uuid,
        chapter: Uuid,
        order_number: i32,
    ) -> Exercise {
        let id = exercises::insert(
            conn,
            PKeyPolicy::Generate,
            course,
            "Exercise",
            page,
            chapter,
            order_number,
        )
        .await
        .unwrap();
        exercises::get_by_id(conn, id).await.unwrap()
    }

    #[tokio::test]
    async fn a_free_link_is_attached_once_and_replaces_the_earlier_one() {
        insert_data!(:tx, :user, :org, :course, instance: _i, :course_module, :chapter, :page);
        let conn: &mut PgConnection = tx.as_mut();
        let exercise = new_exercise(conn, course, page, chapter, 0).await;
        let first = insert_link(conn, course).await;

        for stored in [None, Some(first.id)] {
            assert_eq!(
                attach_exercise(conn, first.id, stored, &exercise)
                    .await
                    .unwrap(),
                Some(first.id)
            );
        }
        let attached = get_by_exercise(conn, exercise.id).await.unwrap().unwrap();
        assert_eq!(attached.id, first.id);

        let second = insert_link(conn, course).await;
        assert_eq!(
            attach_exercise(conn, second.id, Some(first.id), &exercise)
                .await
                .unwrap(),
            Some(second.id)
        );
        assert!(get_by_id(conn, first.id).await.is_err());
    }

    #[tokio::test]
    async fn a_link_of_another_exercise_is_cloned() {
        insert_data!(:tx, :user, :org, :course, instance: _i, :course_module, :chapter, :page);
        let conn: &mut PgConnection = tx.as_mut();
        let original = new_exercise(conn, course, page, chapter, 0).await;
        let copy = new_exercise(conn, course, page, chapter, 1).await;
        let link = insert_link(conn, course).await;
        attach_exercise(conn, link.id, None, &original)
            .await
            .unwrap();

        let clone_id = attach_exercise(conn, link.id, None, &copy)
            .await
            .unwrap()
            .unwrap();
        assert_ne!(clone_id, link.id);
        let clone = get_by_id(conn, clone_id).await.unwrap();
        assert_eq!(clone.exercise_id, Some(copy.id));
        assert_eq!(clone.target_link_uri, link.target_link_uri);
        assert_eq!(clone.custom_parameters, link.custom_parameters);
        assert!(clone.opens_in_new_window);
        let kept = get_by_id(conn, link.id).await.unwrap();
        assert_eq!(kept.exercise_id, Some(original.id));
    }

    #[tokio::test]
    async fn a_deleted_link_stays_as_it_is_or_is_cloned() {
        insert_data!(:tx, :user, :org, :course, instance: _i, :course_module, :chapter, :page);
        let conn: &mut PgConnection = tx.as_mut();
        let exercise = new_exercise(conn, course, page, chapter, 0).await;
        let link = insert_link(conn, course).await;
        attach_exercise(conn, link.id, None, &exercise)
            .await
            .unwrap();
        delete(conn, link.id).await.unwrap();

        assert_eq!(
            attach_exercise(conn, link.id, Some(link.id), &exercise)
                .await
                .unwrap(),
            Some(link.id)
        );
        assert!(get_by_exercise(conn, exercise.id).await.unwrap().is_none());

        // Restoring page history names a link that the task no longer has.
        let restored = attach_exercise(conn, link.id, None, &exercise)
            .await
            .unwrap()
            .unwrap();
        assert_ne!(restored, link.id);

        lti_tool_registrations::delete(conn, link.lti_tool_registration_id)
            .await
            .unwrap();
        assert_eq!(
            attach_exercise(conn, link.id, None, &exercise)
                .await
                .unwrap(),
            None
        );
    }

    #[tokio::test]
    async fn links_of_other_courses_and_placements_are_refused() {
        insert_data!(:tx, :user, :org, :course, instance: _i, :course_module, :chapter, :page);
        insert_data!(tx: tx, user: user, org: org; course: other_course);
        let conn: &mut PgConnection = tx.as_mut();
        let exercise = new_exercise(conn, course, page, chapter, 0).await;
        let foreign = insert_link(conn, other_course).await;
        let block = insert_block_link(conn, course).await;

        for link_id in [foreign.id, block.id, Uuid::new_v4()] {
            assert_eq!(
                attach_exercise(conn, link_id, None, &exercise)
                    .await
                    .unwrap(),
                None
            );
        }
    }

    #[tokio::test]
    async fn an_unusable_link_leaves_the_current_one() {
        insert_data!(:tx, :user, :org, :course, instance: _i, :course_module, :chapter, :page);
        let conn: &mut PgConnection = tx.as_mut();
        let exercise = new_exercise(conn, course, page, chapter, 0).await;
        let current = insert_link(conn, course).await;
        attach_exercise(conn, current.id, None, &exercise)
            .await
            .unwrap();
        // Deleted together with its tool, so it cannot be restored.
        let gone = insert_link(conn, course).await;
        delete(conn, gone.id).await.unwrap();
        lti_tool_registrations::delete(conn, gone.lti_tool_registration_id)
            .await
            .unwrap();

        for link_id in [gone.id, Uuid::new_v4()] {
            assert_eq!(
                attach_exercise(conn, link_id, Some(current.id), &exercise)
                    .await
                    .unwrap(),
                None
            );
            let kept = get_by_exercise(conn, exercise.id).await.unwrap().unwrap();
            assert_eq!(kept.id, current.id);
        }
    }

    #[tokio::test]
    async fn saving_the_settings_keeps_what_the_link_got_meanwhile() {
        insert_data!(:tx, :user, :org, :course, instance: _i, :course_module, :chapter, :page, :exercise);
        let conn: &mut PgConnection = tx.as_mut();
        let read = insert_link(conn, course).await;
        edit_for_testing(conn, read.id, |it| {
            it.exercise_id = Some(exercise);
            it.placement = LtiToolPlacement::Exercise;
        })
        .await
        .unwrap();

        let settings = LtiToolResourceLinkSettings {
            title: "Changed".to_string(),
            description: Some("Text".to_string()),
            target_link_uri: Some("https://tool.example.com/item".to_string()),
            custom_parameters: BTreeMap::from([("level".to_string(), "3".to_string())]),
            opens_in_new_window: !read.opens_in_new_window,
        };
        let saved = update_settings(conn, read.id, &settings).await.unwrap();
        assert_eq!(saved.exercise_id, Some(exercise));
        assert_eq!(saved.placement, LtiToolPlacement::Exercise);
        assert_eq!(saved.title, "Changed");
        assert_eq!(saved.description, settings.description);
        assert_eq!(saved.target_link_uri, settings.target_link_uri);
        assert_eq!(saved.custom_parameters, serde_json::json!({ "level": "3" }));
        assert_ne!(saved.opens_in_new_window, read.opens_in_new_window);
    }

    #[tokio::test]
    async fn the_copy_history_lists_the_nearest_course_first() {
        insert_data!(:tx, :user, :org, course: original);
        insert_data!(tx: tx, user: user, org: org; course: copy);
        insert_data!(tx: tx, user: user, org: org; course: copy_of_copy);
        for (course, copied_from) in [(copy, original), (copy_of_copy, copy)] {
            crate::courses::edit_for_testing(tx.as_mut(), course, |it| {
                it.copied_from = Some(copied_from);
            })
            .await
            .unwrap();
        }
        for (course, expected) in [
            (original, vec![]),
            (copy, vec![original]),
            (copy_of_copy, vec![copy, original]),
        ] {
            let history = get_copy_history(tx.as_mut(), course).await.unwrap();
            assert_eq!(history, expected);
        }
    }

    #[tokio::test]
    async fn a_copy_of_a_removed_tool_can_be_saved_as_removed() {
        insert_data!(:tx, :user, :org, :course, instance: _i, :course_module, :chapter, :page);
        insert_data!(tx: tx, user: user, org: org; course: target, instance: _i, course_module: _m, chapter: target_chapter, page: target_page);
        let conn: &mut PgConnection = tx.as_mut();
        let source = new_exercise(conn, course, page, chapter, 0).await;
        let copy = new_exercise(conn, target, target_page, target_chapter, 0).await;
        let link = insert_link(conn, course).await;
        attach_exercise(conn, link.id, None, &source).await.unwrap();
        delete(conn, link.id).await.unwrap();

        let clone_id = clone_for_exercise(conn, link.id, target)
            .await
            .unwrap()
            .unwrap();
        attach_exercise(conn, clone_id, None, &copy).await.unwrap();
        delete(conn, clone_id).await.unwrap();

        assert_eq!(
            attach_exercise(conn, clone_id, Some(clone_id), &copy)
                .await
                .unwrap(),
            Some(clone_id)
        );
        assert!(get_by_exercise(conn, copy.id).await.unwrap().is_none());

        let picked_again = insert_link(conn, target).await;
        assert_eq!(
            attach_exercise(conn, picked_again.id, Some(clone_id), &copy)
                .await
                .unwrap(),
            Some(picked_again.id)
        );
    }
}
