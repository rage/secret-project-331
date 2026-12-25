//! Tools placed on course pages: who may open them and what a teacher may save.

use std::borrow::Borrow;
use std::collections::BTreeSet;

use headless_lms_authorization::{
    Action, Resource, authorize, authorize_access_to_course_exercise,
    authorize_access_to_course_material, can_user_view_chapter,
};
use headless_lms_base::error::backend_error::BackendError;
use headless_lms_models::PKeyPolicy;
use headless_lms_models::courses::{self, Course};
use headless_lms_models::error::TryToOptional;
use headless_lms_models::exercises::{self, Exercise};
use headless_lms_models::lti::lti_tool_registrations::LtiToolRegistration;
use headless_lms_models::lti::lti_tool_resource_links::named_link;
use headless_lms_models::lti::lti_tool_resource_links::{
    self, LtiToolPlacement, LtiToolResourceLink, LtiToolResourceLinkSettings,
    NewLtiToolResourceLink,
};
use headless_lms_models::lti::{lti_tool_deployments, lti_tool_resource_link_users};
use headless_lms_models::pages::{self, Page};
use headless_lms_models::user_chapter_locking_statuses::{self, ChapterLockingStatus};
use headless_lms_utils::document_schema_processor::{GutenbergBlock, walk};
use sqlx::PgConnection;
use url::Url;
use uuid::Uuid;

use super::exercise::is_in_course;
use crate::error::{LtiError, LtiErrorType, LtiResult, is_allowed};

pub use headless_lms_models::lti::lti_tool_resource_links::{LINK_ID_ATTRIBUTE, LTI_TOOL_BLOCK};

/// A link and the page the user opens it from.
#[derive(Debug, Clone, PartialEq)]
pub struct PlacedLink {
    pub link: LtiToolResourceLink,
    pub course: Course,
    pub page: Page,
}

/// Places a tool in a course. `None` if the tool is not available there. The caller has checked the
/// settings and that the user may edit the course.
pub async fn create(
    conn: &mut PgConnection,
    course_id: Uuid,
    tool_registration_id: Uuid,
    placement: LtiToolPlacement,
    settings: LtiToolResourceLinkSettings,
) -> LtiResult<Option<LtiToolResourceLink>> {
    if !is_tool_available(conn, course_id, tool_registration_id).await? {
        return Ok(None);
    }
    let new = NewLtiToolResourceLink {
        lti_tool_registration_id: tool_registration_id,
        course_id,
        placement,
        exercise_id: None,
        title: settings.title,
        description: settings.description,
        target_link_uri: settings.target_link_uri,
        custom_parameters: settings.custom_parameters,
        opens_in_new_window: settings.opens_in_new_window,
    };
    let link = lti_tool_resource_links::insert(conn, PKeyPolicy::Generate, &new).await?;
    Ok(Some(link))
}

/// The tool, if it is active and made available in the course, by whichever deployment.
pub async fn available_tool(
    conn: &mut PgConnection,
    course_id: Uuid,
    tool_registration_id: Uuid,
) -> LtiResult<Option<LtiToolRegistration>> {
    let tools = lti_tool_deployments::get_tools_available_in_course(conn, course_id).await?;
    Ok(tools
        .into_iter()
        .find(|tool| tool.id == tool_registration_id))
}

/// Whether the tool is active and a deployment covers the course.
pub async fn is_tool_available(
    conn: &mut PgConnection,
    course_id: Uuid,
    tool_registration_id: Uuid,
) -> LtiResult<bool> {
    let tool = available_tool(conn, course_id, tool_registration_id).await?;
    Ok(tool.is_some())
}

/// An exercise's link and the exercise, which the user may see.
#[derive(Debug, Clone, PartialEq)]
pub struct ExerciseLink {
    pub placed: PlacedLink,
    pub exercise: Exercise,
}

/// Why a user may not open the tool of an exercise that they see.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExerciseObstacle {
    /// The user does not take this language version of the course.
    NotInCourse,
    /// The user has not unlocked the chapter, and has not opened the tool before.
    ChapterNotUnlocked,
}

/// The link, if its block is on the page and the user may see that page now. `None` does not say
/// which of these fails. Links of exercises are not opened this way.
pub async fn get_visible_link(
    conn: &mut PgConnection,
    user_id: Option<Uuid>,
    link_id: Uuid,
    page_id: Uuid,
) -> LtiResult<Option<PlacedLink>> {
    let link = lti_tool_resource_links::get_by_id(conn, link_id)
        .await
        .optional()?
        .filter(|link| link.placement != LtiToolPlacement::Exercise);
    let page = pages::get_page(conn, page_id).await.optional()?;
    let (Some(link), Some(page)) = (link, page) else {
        return Ok(None);
    };
    let Some(course) = courses::get_course(conn, link.course_id).await.optional()? else {
        return Ok(None);
    };
    if page.deleted_at.is_some()
        || page.course_id != Some(link.course_id)
        || !can_view_page(conn, user_id, link.course_id, &page).await?
    {
        return Ok(None);
    }
    // Leaves out blocks that the user has not unlocked.
    let page = pages::filter_course_material_page(conn, user_id, page).await?;
    Ok(has_link(&page, link_id)?.then_some(PlacedLink { link, course, page }))
}

/// The link of an exercise, if the user may see the exercise now. `None` does not say what fails.
/// [`exercise_obstacle`] says whether the user may also open the tool.
pub async fn get_visible_exercise_link(
    conn: &mut PgConnection,
    user_id: Option<Uuid>,
    exercise_id: Uuid,
) -> LtiResult<Option<ExerciseLink>> {
    let exercise = exercises::get_non_deleted_by_id(conn, exercise_id)
        .await
        .optional()?
        .filter(|exercise| exercise.uses_lti_tool && exercise.exam_id.is_none());
    let Some(exercise) = exercise else {
        return Ok(None);
    };
    let link = lti_tool_resource_links::get_by_exercise(conn, exercise_id)
        .await?
        .filter(|link| {
            link.placement == LtiToolPlacement::Exercise
                && exercise.course_id == Some(link.course_id)
        });
    let Some(link) = link else {
        return Ok(None);
    };
    let Some(course) = courses::get_course(conn, link.course_id).await.optional()? else {
        return Ok(None);
    };
    let page = pages::get_page(conn, exercise.page_id)
        .await
        .optional()?
        .filter(|page| page.deleted_at.is_none() && page.course_id == Some(link.course_id));
    let Some(page) = page else {
        return Ok(None);
    };
    let access =
        authorize_access_to_course_exercise(conn, user_id, link.course_id, exercise.chapter_id)
            .await;
    if !is_allowed(access)? || !can_view_if_hidden(conn, user_id, link.course_id, &page).await? {
        return Ok(None);
    }
    Ok(Some(ExerciseLink {
        placed: PlacedLink { link, course, page },
        exercise,
    }))
}

/// `None` if the user may open the tool, which those who may edit the course always may. A passed
/// deadline or a finished chapter stops nobody: learners can still look at their work.
pub async fn exercise_obstacle(
    conn: &mut PgConnection,
    user_id: Uuid,
    ExerciseLink { placed, exercise }: &ExerciseLink,
) -> LtiResult<Option<ExerciseObstacle>> {
    let course = &placed.course;
    let obstacle = if !is_in_course(conn, user_id, course.id).await? {
        ExerciseObstacle::NotInCourse
    } else if !is_chapter_unlocked(conn, user_id, exercise, course).await?
        && !lti_tool_resource_link_users::has_launched(conn, placed.link.id, user_id).await?
    {
        ExerciseObstacle::ChapterNotUnlocked
    } else {
        return Ok(None);
    };
    Ok((!can_edit_course(conn, user_id, course.id).await?).then_some(obstacle))
}

/// A chapter that the user has finished counts as unlocked.
async fn is_chapter_unlocked(
    conn: &mut PgConnection,
    user_id: Uuid,
    exercise: &Exercise,
    course: &Course,
) -> LtiResult<bool> {
    let Some(chapter_id) = exercise
        .chapter_id
        .filter(|_| course.chapter_locking_enabled)
    else {
        return Ok(true);
    };
    let statuses =
        user_chapter_locking_statuses::get_or_derive_all_for_course(conn, user_id, course).await?;
    Ok(statuses
        .get(&chapter_id)
        .is_some_and(|status| *status != ChapterLockingStatus::NotUnlockedYet))
}

/// The tool's links in the course that give access. None if the course does not exist.
pub(super) async fn links_giving_access(
    conn: &mut PgConnection,
    tool_registration_id: Uuid,
    course_id: Uuid,
) -> LtiResult<Vec<LtiToolResourceLink>> {
    let mut links = lti_tool_resource_links::get_by_course(conn, course_id).await?;
    links.retain(|link| link.lti_tool_registration_id == tool_registration_id);
    retain_giving_access(conn, tool_registration_id, course_id, &mut links).await?;
    Ok(links)
}

/// Whether the link lets its tool read its line items and send scores.
pub(super) async fn gives_access(
    conn: &mut PgConnection,
    link: &LtiToolResourceLink,
) -> LtiResult<bool> {
    let mut links = vec![link];
    retain_giving_access(
        conn,
        link.lti_tool_registration_id,
        link.course_id,
        &mut links,
    )
    .await?;
    Ok(!links.is_empty())
}

/// Keeps those of the tool's links in the course that give access: the course exists and uses them,
/// and the tool is available there. The only place that decides it.
async fn retain_giving_access<L: Borrow<LtiToolResourceLink>>(
    conn: &mut PgConnection,
    tool_registration_id: Uuid,
    course_id: Uuid,
    links: &mut Vec<L>,
) -> LtiResult<()> {
    if links.is_empty() {
        return Ok(());
    }
    let course = courses::get_course(conn, course_id).await.optional()?;
    if course.is_none() || !is_tool_available(conn, course_id, tool_registration_id).await? {
        links.clear();
        return Ok(());
    }
    retain_in_use(conn, links).await
}

/// Keeps the links that their course still uses. The row outlives a block that was removed or never
/// saved, and an exercise that was removed or no longer uses a tool. Hidden pages count, whoever asks.
async fn retain_in_use<L: Borrow<LtiToolResourceLink>>(
    conn: &mut PgConnection,
    links: &mut Vec<L>,
) -> LtiResult<()> {
    links.retain(|link| link.borrow().deleted_at.is_none());
    let (of_exercises, in_blocks): (Vec<&LtiToolResourceLink>, Vec<_>) = links
        .iter()
        .map(Borrow::borrow)
        .partition(|link| link.placement == LtiToolPlacement::Exercise);
    let with_exercises =
        lti_tool_resource_links::get_ids_with_live_exercises(conn, &of_exercises).await?;
    let placed_links = lti_tool_resource_links::get_ids_in_blocks_on_course_pages(
        conn,
        &in_blocks,
        LTI_TOOL_BLOCK,
        LINK_ID_ATTRIBUTE,
    )
    .await?;
    links.retain(|link| {
        let link = link.borrow();
        match link.placement {
            // The editor uses `CourseLink` for blocks on pages without a chapter.
            LtiToolPlacement::Block | LtiToolPlacement::CourseLink => {
                placed_links.contains(&link.id)
            }
            LtiToolPlacement::Exercise => with_exercises.contains(&link.id),
        }
    });
    Ok(())
}

fn has_link(page: &Page, link_id: Uuid) -> LtiResult<bool> {
    let blocks: Vec<GutenbergBlock> =
        serde_json::from_value(page.content.clone()).map_err(|error| {
            LtiError::new(
                LtiErrorType::Configuration,
                "The content of a page is not a list of blocks",
                Some(error.into()),
            )
        })?;
    let mut is_found = false;
    walk(&blocks, &mut |block, _| {
        is_found |= named_link(block).and_then(|id| id.parse().ok()) == Some(link_id);
    });
    Ok(is_found)
}

/// The same rules as when the page itself is shown.
async fn can_view_page(
    conn: &mut PgConnection,
    user_id: Option<Uuid>,
    course_id: Uuid,
    page: &Page,
) -> LtiResult<bool> {
    let material = authorize_access_to_course_material(conn, user_id, course_id).await;
    if !is_allowed(material)? {
        return Ok(false);
    }
    if !can_view_if_hidden(conn, user_id, course_id, page).await? {
        return Ok(false);
    }
    Ok(can_user_view_chapter(conn, user_id, Some(course_id), page.chapter_id).await?)
}

/// Hidden pages are only for those who may see unpublished material.
async fn can_view_if_hidden(
    conn: &mut PgConnection,
    user_id: Option<Uuid>,
    course_id: Uuid,
    page: &Page,
) -> LtiResult<bool> {
    if !page.hidden {
        return Ok(true);
    }
    let course = Resource::Course(course_id);
    is_allowed(authorize(conn, Action::ViewMaterial, user_id, course).await)
}

pub(crate) async fn can_edit_course(
    conn: &mut PgConnection,
    user_id: Uuid,
    course_id: Uuid,
) -> LtiResult<bool> {
    is_allowed(
        authorize(
            conn,
            Action::Edit,
            Some(user_id),
            Resource::Course(course_id),
        )
        .await,
    )
}

/// Every origin the tool is registered with: the only ones its frame may send messages from.
pub fn tool_origins(tool: &LtiToolRegistration) -> Vec<String> {
    let origins: BTreeSet<String> = tool
        .redirect_uris
        .iter()
        .chain([&tool.login_url, &tool.target_link_uri])
        .chain(&tool.deep_linking_url)
        .filter_map(|url| Url::parse(url).ok())
        .map(|url| url.origin())
        .filter(|origin| origin.is_tuple())
        .map(|origin| origin.ascii_serialization())
        .collect();
    origins.into_iter().collect()
}

/// Checks what a teacher typed in. The error says what to fix. Tools often use the address as their
/// `redirect_uri`, so one on an origin that is not registered would fail when a learner opens it.
pub fn validate_link(
    title: &str,
    target_link_uri: Option<&str>,
    tool: &LtiToolRegistration,
) -> Result<(), String> {
    if title.trim().is_empty() {
        return Err("Title is required.".to_string());
    }
    let Some(uri) = target_link_uri else {
        return Ok(());
    };
    let url = Url::parse(uri)
        .ok()
        .filter(|url| matches!(url.scheme(), "https" | "http"))
        .filter(|url| url.username().is_empty() && url.password().is_none())
        .ok_or("Target link URI is not a valid URL.")?;
    let origins = tool_origins(tool);
    if !origins.contains(&url.origin().ascii_serialization()) {
        return Err(format!(
            "Target link URI must be on one of the tool's own addresses: {}.",
            origins.join(", ")
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use headless_lms_models::library::language_versions::{
        counterpart::create_counterpart, types::CreateCounterpartRequest,
    };
    use headless_lms_models::lti::lti_tool_deployments::LtiToolDeploymentScope;
    use headless_lms_models::test_helper::*;
    use serde_json::{Value, json};

    use super::super::claims::test_tool;
    use sqlx::Connection;

    use super::*;

    async fn set_content(conn: &mut PgConnection, page_id: Uuid, content: Value) {
        pages::update_page_content(conn, page_id, &content)
            .await
            .unwrap();
    }

    fn block(name: &str, attributes: Value, inner_blocks: Value) -> Value {
        json!({
            "clientId": Uuid::new_v4(),
            "name": name,
            "isValid": true,
            "attributes": attributes,
            "innerBlocks": inner_blocks,
        })
    }

    fn tool_block(link_id: Uuid) -> Value {
        block(
            LTI_TOOL_BLOCK,
            json!({ LINK_ID_ATTRIBUTE: link_id }),
            json!([]),
        )
    }

    async fn insert_link(
        conn: &mut PgConnection,
        tool: Uuid,
        course_id: Uuid,
        placement: LtiToolPlacement,
        exercise_id: Option<Uuid>,
    ) -> Uuid {
        let new = NewLtiToolResourceLink {
            lti_tool_registration_id: tool,
            course_id,
            placement,
            exercise_id,
            title: "Simulation".to_string(),
            description: None,
            target_link_uri: None,
            custom_parameters: Default::default(),
            opens_in_new_window: false,
        };
        let link = lti_tool_resource_links::insert(conn, PKeyPolicy::Generate, &new).await;
        link.unwrap().id
    }

    /// The ids of the links that give access. Checks that each link alone gets the same answer.
    async fn giving_access(conn: &mut PgConnection, tool: Uuid, course: Uuid) -> Vec<Uuid> {
        let access: Vec<Uuid> = links_giving_access(conn, tool, course)
            .await
            .unwrap()
            .into_iter()
            .map(|link| link.id)
            .collect();
        let links = lti_tool_resource_links::get_by_course(conn, course)
            .await
            .unwrap();
        for link in links {
            assert_eq!(
                gives_access(conn, &link).await.unwrap(),
                access.contains(&link.id)
            );
        }
        access
    }

    #[tokio::test]
    async fn a_link_gives_access_while_it_is_used_and_its_tool_is_available() {
        insert_data!(:tx, :user, :org, :course, instance: _i, :course_module, :chapter, :page, :exercise);
        insert_data!(tx: tx, user: user, org: org; course: other_course, instance: _oi, course_module: other_module, chapter: other_chapter, page: other_page);
        let conn: &mut PgConnection = tx.as_mut();
        let tool = insert_lti_tool_registration(conn).await.id;
        let in_course = LtiToolDeploymentScope::Course(course);
        let in_course = lti_tool_deployments::insert(conn, PKeyPolicy::Generate, tool, in_course)
            .await
            .unwrap()
            .id;
        let in_organization = LtiToolDeploymentScope::Organization(org);
        lti_tool_deployments::insert(conn, PKeyPolicy::Generate, tool, in_organization)
            .await
            .unwrap();
        use_lti_tool_in_exercise(conn, exercise).await;
        let in_block = insert_link(conn, tool, course, LtiToolPlacement::Block, None).await;
        let on_course = insert_link(conn, tool, course, LtiToolPlacement::CourseLink, None).await;
        let placement = LtiToolPlacement::Exercise;
        let of_exercise = insert_link(conn, tool, course, placement, Some(exercise)).await;
        // Neither the links of unsaved blocks and exercises nor one that only another course's page has.
        insert_link(conn, tool, course, LtiToolPlacement::Block, None).await;
        insert_link(conn, tool, course, placement, None).await;
        let elsewhere = insert_link(conn, tool, course, LtiToolPlacement::Block, None).await;
        set_content(conn, other_page, json!([tool_block(elsewhere)])).await;
        let nested = block("core/group", json!({}), json!([tool_block(on_course)]));
        set_content(conn, page, json!([tool_block(in_block), nested])).await;

        let all = [in_block, on_course, of_exercise];
        let blocks = [in_block, on_course];
        for (change, expected) in [
            (LtiToolChange::WithdrawTool(tool), &[][..]),
            (LtiToolChange::DeactivateTool(tool), &[]),
            (LtiToolChange::DeleteTool(tool), &[]),
            (LtiToolChange::DeleteCourse(course), &[]),
            (LtiToolChange::DeleteLink(of_exercise), &blocks),
            (LtiToolChange::DeleteExercise(exercise), &blocks),
            (LtiToolChange::StopUsingToolInExercise(exercise), &blocks),
            (LtiToolChange::DeletePagesOfCourse(course), &[]),
            (LtiToolChange::HidePagesOfCourse(course), &all),
        ] {
            let mut savepoint = conn.begin().await.unwrap();
            change.apply(&mut savepoint).await.unwrap();
            let links = giving_access(&mut savepoint, tool, course).await;
            assert_eq!(sorted(&links), sorted(expected), "{change:?}");
            savepoint.rollback().await.unwrap();
            let links = giving_access(conn, tool, course).await;
            assert_eq!(sorted(&links), sorted(&all), "{change:?} undone");
        }
        lti_tool_deployments::delete(conn, in_course).await.unwrap();
        let links = giving_access(conn, tool, course).await;
        assert_eq!(
            sorted(&links),
            sorted(&all),
            "the organization's deployment still covers the course"
        );

        for not_naming_it in [
            block(
                LTI_TOOL_BLOCK,
                json!({ LINK_ID_ATTRIBUTE: Uuid::new_v4() }),
                json!([]),
            ),
            block(LTI_TOOL_BLOCK, json!({ "other": in_block }), json!([])),
            block(
                "core/paragraph",
                json!({ LINK_ID_ATTRIBUTE: in_block }),
                json!([]),
            ),
        ] {
            set_content(conn, page, json!([not_naming_it])).await;
            assert_eq!(giving_access(conn, tool, course).await, [of_exercise]);
        }
        exercises::edit_for_testing(conn, exercise, |it| it.course_id = Some(other_course))
            .await
            .unwrap();
        assert_eq!(
            giving_access(conn, tool, course).await,
            Vec::<Uuid>::new(),
            "the exercise is in another course"
        );
    }

    fn sorted(ids: &[Uuid]) -> Vec<Uuid> {
        let mut ids = ids.to_vec();
        ids.sort();
        ids
    }

    #[test]
    fn a_link_needs_a_title_and_a_web_address() {
        let validate = |title, uri| validate_link(title, uri, &test_tool());
        assert!(validate("Simulation", None).is_ok());
        assert!(validate("Simulation", Some("https://tool.example.com/a#b")).is_ok());
        assert!(validate(" ", None).is_err());
        for uri in [
            "",
            "javascript:alert(1)",
            "/item",
            "https://a:b@tool.example.com",
        ] {
            assert!(validate("Simulation", Some(uri)).is_err(), "{uri}");
        }
    }

    #[test]
    fn the_address_must_be_on_a_registered_origin() {
        let mut tool = test_tool();
        tool.redirect_uris = vec!["https://other.example.com:8443/launch".to_string()];
        let validate = |uri| validate_link("Simulation", Some(uri), &tool);
        assert!(validate("https://other.example.com:8443/item").is_ok());
        for uri in [
            "http://tool.example.com/item",
            "https://tool.example.com:444/item",
            "https://tool.example.com.evil.example.com/item",
            "https://other.example.com/item",
        ] {
            let error = validate(uri).unwrap_err();
            assert!(error.contains("https://other.example.com:8443, https://tool.example.com"));
        }
    }

    #[tokio::test]
    async fn a_tool_opens_from_a_page_copied_to_another_language_version() {
        insert_data!(:tx, :user, :org, :course, instance: _i, :course_module, :chapter, :page);
        insert_data!(tx: tx, user: user, org: org; course: target);
        let conn: &mut PgConnection = tx.as_mut();
        let language_group = make_language_version(conn, course, target, "fi").await;
        let tool = insert_lti_tool_registration(conn).await.id;
        let source = insert_lti_tool_resource_link(conn, tool, course).await.id;
        let content = json!([block(
            LTI_TOOL_BLOCK,
            json!({ LINK_ID_ATTRIBUTE: source }),
            json!([])
        )]);
        set_content(conn, page, content).await;

        let copy = create_counterpart(
            conn,
            language_group,
            user,
            &CreateCounterpartRequest {
                source_page_id: page,
                target_course_id: target,
                target_chapter_id: None,
                insert_after_page_id: None,
                title: "Copy".to_string(),
            },
            |_, _, _, _| unimplemented!(),
            |_| unimplemented!(),
        )
        .await
        .unwrap();

        let copied_page = pages::get_page(conn, copy.page.id).await.unwrap();
        let link_id = copied_page.content[0]["attributes"][LINK_ID_ATTRIBUTE]
            .as_str()
            .unwrap()
            .parse()
            .unwrap();
        let placed = get_visible_link(conn, None, link_id, copied_page.id)
            .await
            .unwrap()
            .expect("the copied block opens");
        assert_eq!(placed.link.course_id, target);
        assert_ne!(link_id, source);
    }
}
