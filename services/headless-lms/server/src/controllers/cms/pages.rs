//! Controllers for requests starting with `/api/v0/cms/pages`.

use models::{
    CourseOrExamId,
    agent_changesets::{self, AgentChangeset},
    page_history::HistoryChangeReason,
    pages::{
        CmsPageSave, ContentManagementPage, PageInfo, PageNavigationInformation, PageUpdateArgs,
        PageVisibility,
    },
};

use std::collections::HashSet;

use crate::{
    controllers::main_frontend::courses::language_versions::{
        authorize_edit_on_language_versions, load_snapshot,
    },
    domain::{
        authorization::{authorize_with_fetched_list_of_roles, fetch_user_roles},
        models_requests::{self, JwtKey},
        request_id::RequestId,
    },
    prelude::*,
};
use models::{
    library::language_versions::{
        linking::{self, LinkedItemKind},
        snapshot::{self, LanguageGroupSnapshot, StudentCounts},
        suggestions,
        types::{
            CounterpartLinkChange, LanguageVersionPage, LinkPageCounterpartRequest,
            PageLanguageVersion, PageLanguageVersions, PageLinkCandidate, SuggestionSureness,
        },
    },
    roles::Role,
};
use utoipa::OpenApi;

#[derive(OpenApi)]
#[openapi(paths(
    get_page,
    get_page_info,
    update_page,
    get_page_navigation,
    get_exercises_with_submissions,
    get_pending_agent_changes,
    get_page_language_versions,
    link_page_counterpart
))]
pub(crate) struct CmsPagesApiDoc;

/**
GET `/api/v0/cms/pages/:page_id` - Get a page with exercises and exercise tasks by id.

Request: `GET /api/v0/cms/pages/40ca9bcf-8eaa-41ba-940e-0fd5dd0c3c02`
*/
#[instrument(skip_all, fields(page_id = ?page_id))]
#[utoipa::path(
    get,
    path = "/{page_id}",
    operation_id = "getCmsPage",
    tag = "cms_pages",
    params(
        ("page_id" = Uuid, Path, description = "Page id")
    ),
    responses(
        (status = 200, description = "CMS page with exercises and peer review data", body = ContentManagementPage)
    )
)]
async fn get_page(
    page_id: web::Path<Uuid>,
    pool: web::Data<PgPool>,
    user: AuthUser,
) -> ControllerResult<web::Json<ContentManagementPage>> {
    let mut conn = pool.acquire().await?;
    let token = authorize(&mut conn, Act::Edit, Some(user.id), Res::Page(*page_id)).await?;

    let cms_page = models::pages::get_page_with_exercises(&mut conn, *page_id).await?;
    token.authorized_ok(web::Json(cms_page))
}

/**
GET `/api/v0/cms/pages/:page_id/info` - Get a pages's course id, course name, organization slug

Request: `GET /api/v0/cms/pages/40ca9bcf-8eaa-41ba-940e-0fd5dd0c3c02/info`
*/
#[utoipa::path(
    get,
    path = "/{page_id}/info",
    operation_id = "getCmsPageInfo",
    tag = "cms_pages",
    params(
        ("page_id" = Uuid, Path, description = "Page id")
    ),
    responses(
        (status = 200, description = "Page info", body = PageInfo)
    )
)]
async fn get_page_info(
    page_id: web::Path<Uuid>,
    pool: web::Data<PgPool>,
    user: AuthUser,
) -> ControllerResult<web::Json<PageInfo>> {
    let mut conn = pool.acquire().await?;
    let token = authorize(&mut conn, Act::Edit, Some(user.id), Res::Page(*page_id)).await?;

    let cms_page_info = models::pages::get_page_info(&mut conn, *page_id).await?;
    token.authorized_ok(web::Json(cms_page_info))
}

/**
PUT `/api/v0/cms/pages/:page_id` - Update a page by id.

Please note that this endpoint will change all the exercise and exercise task ids you've created. Make sure the use the updated ids from the response object.

If optional property front_page_of_chapter_id is set, this page will become the front page of the specified course part.

# Example: OUTDATED

Request:

```http
PUT /api/v0/cms/pages/40ca9bcf-8eaa-41ba-940e-0fd5dd0c3c02 HTTP/1.1
Content-Type: application/json

{
  "content": [{"type": "x"}],
  "url_path": "/part-1/hello-world",
  "title": "Hello world!",
  "chapter_id": "2495ffa3-7ea9-4615-baa5-828023688c79"
}
```
*/

#[instrument(skip_all, fields(request_id = ?request_id, page_id = ?page_id))]
#[utoipa::path(
    put,
    path = "/{page_id}",
    operation_id = "updateCmsPage",
    tag = "cms_pages",
    params(
        ("page_id" = Uuid, Path, description = "Page id")
    ),
    request_body = CmsPageSave,
    responses(
        (status = 200, description = "Updated CMS page", body = ContentManagementPage),
        (status = 422, description = "`stale_version`: the page changed after the editor loaded it")
    )
)]
async fn update_page(
    request_id: RequestId,
    payload: web::Json<CmsPageSave>,
    page_id: web::Path<Uuid>,
    pool: web::Data<PgPool>,
    jwt_key: web::Data<JwtKey>,
    app_conf: web::Data<ApplicationConfiguration>,
    user: AuthUser,
) -> ControllerResult<web::Json<ContentManagementPage>> {
    let mut conn = pool.acquire().await?;
    let token = authorize(&mut conn, Act::Edit, Some(user.id), Res::Page(*page_id)).await?;

    let CmsPageSave {
        page: cms_page_update,
        expected_updated_at,
    } = payload.0;
    domain::authorization::ensure_user_can_add_exercise_tasks(
        &mut conn,
        user.id,
        Some(*page_id),
        &cms_page_update.exercise_tasks,
    )
    .await?;
    let course_or_exam_id = models::pages::get_course_and_exam_id(&mut conn, *page_id).await?;
    let is_exam_page = matches!(course_or_exam_id, CourseOrExamId::Exam(_));
    let (expected_course_id, expected_exam_id) = match course_or_exam_id {
        CourseOrExamId::Course(course_id) => (Some(course_id), None),
        CourseOrExamId::Exam(exam_id) => (None, Some(exam_id)),
    };
    let saved = models::pages::update_by_id_in_parent_context(
        &mut conn,
        PageUpdateArgs {
            page_id: *page_id,
            author: models::entity_history::HistoryAuthor::user(user.id),
            cms_page_update,
            retain_ids: false,
            history_change_reason: HistoryChangeReason::PageSaved,
            is_exam_page,
        },
        expected_course_id,
        expected_exam_id,
        expected_updated_at,
        models_requests::make_spec_fetcher(
            app_conf.base_url.clone(),
            request_id.0,
            jwt_key.into_inner(),
        ),
        models_requests::fetch_service_info,
    )
    .await?;
    token.authorized_ok(web::Json(saved))
}

/**
POST `/api/v0/cms/pages/:page_id/exercises-with-submissions` - Given a set of exercise ids, returns
the subset that has at least one existing submission. Used by the editor to warn the teacher before
saving a page edit that would remove one of these exercises, since that soft-deletes it and orphans
its submissions.
*/
#[instrument(skip_all, fields(exercise_ids = ?exercise_ids, page_id = ?page_id))]
#[utoipa::path(
    post,
    path = "/{page_id}/exercises-with-submissions",
    operation_id = "getExercisesWithSubmissions",
    tag = "cms_pages",
    params(
        ("page_id" = Uuid, Path, description = "Page id")
    ),
    request_body = Vec<Uuid>,
    responses(
        (status = 200, description = "Exercise ids, among the given ones, that have submissions", body = Vec<Uuid>)
    )
)]
async fn get_exercises_with_submissions(
    exercise_ids: web::Json<Vec<Uuid>>,
    page_id: web::Path<Uuid>,
    pool: web::Data<PgPool>,
    user: AuthUser,
) -> ControllerResult<web::Json<Vec<Uuid>>> {
    let mut conn = pool.acquire().await?;
    let token = authorize(&mut conn, Act::Edit, Some(user.id), Res::Page(*page_id)).await?;

    let exercise_ids_with_submissions =
        models::exercise_slide_submissions::get_exercise_ids_with_any_submissions(
            &mut conn,
            *page_id,
            &exercise_ids.0,
        )
        .await?;

    token.authorized_ok(web::Json(exercise_ids_with_submissions))
}

/**
GET /api/v0/cms/pages/:page_id/page-navigation - tells what's the next page, previous page, and the chapter front page given a page id.
*/
#[instrument(skip_all, fields(page_id = ?page_id))]
#[utoipa::path(
    get,
    path = "/{page_id}/page-navigation",
    operation_id = "getCmsPageNavigation",
    tag = "cms_pages",
    params(
        ("page_id" = Uuid, Path, description = "Page id")
    ),
    responses(
        (status = 200, description = "Page navigation", body = PageNavigationInformation)
    )
)]
async fn get_page_navigation(
    page_id: web::Path<Uuid>,
    pool: web::Data<PgPool>,
    user: AuthUser,
) -> ControllerResult<web::Json<PageNavigationInformation>> {
    let mut conn = pool.acquire().await?;
    // Lists hidden pages too, so only editors may see it.
    let token = authorize(&mut conn, Act::Edit, Some(user.id), Res::Page(*page_id)).await?;
    let res =
        models::pages::get_page_navigation_data(&mut conn, *page_id, None, PageVisibility::Any)
            .await?;

    token.authorized_ok(web::Json(res))
}

/**
GET `/api/v0/cms/pages/:page_id/pending-agent-changes` - Whether the signed-in user has
unpublished AI agent changes on the page, for the notice in the page editor. `null` if not.
*/
#[instrument(skip_all, fields(page_id = ?page_id))]
#[utoipa::path(
    get,
    path = "/{page_id}/pending-agent-changes",
    operation_id = "getCmsPagePendingAgentChanges",
    tag = "cms_pages",
    params(
        ("page_id" = Uuid, Path, description = "Page id")
    ),
    responses(
        (status = 200, description = "The open changeset changing the page, if any", body = Option<AgentChangeset>)
    )
)]
async fn get_pending_agent_changes(
    page_id: web::Path<Uuid>,
    pool: web::Data<PgPool>,
    user: AuthUser,
) -> ControllerResult<web::Json<Option<AgentChangeset>>> {
    let mut conn = pool.acquire().await?;
    let token = authorize(&mut conn, Act::Edit, Some(user.id), Res::Page(*page_id)).await?;
    let changeset = agent_changesets::get_open_changing_page(&mut conn, user.id, *page_id).await?;
    token.authorized_ok(web::Json(changeset))
}

/**
GET `/api/v0/cms/pages/:page_id/language-versions` - The page's counterparts in the course's other language versions.
*/
#[instrument(skip_all, fields(page_id = ?page_id))]
#[utoipa::path(
    get,
    path = "/{page_id}/language-versions",
    operation_id = "getCmsPageLanguageVersions",
    tag = "cms_pages",
    params(("page_id" = Uuid, Path, description = "Page id")),
    responses((status = 200, description = "The page's counterparts", body = PageLanguageVersions))
)]
async fn get_page_language_versions(
    page_id: web::Path<Uuid>,
    pool: web::Data<PgPool>,
    user: AuthUser,
) -> ControllerResult<web::Json<PageLanguageVersions>> {
    let mut conn = pool.acquire().await?;
    let roles = fetch_user_roles(&mut conn, Some(user.id)).await?;
    let token =
        authorize_with_fetched_list_of_roles(&mut conn, Act::Edit, Res::Page(*page_id), &roles)
            .await?;
    let course_id = get_course_id_of_page(&mut conn, *page_id).await?;
    let course_language_group_id =
        models::courses::get_course_language_group_id(&mut conn, course_id).await?;
    let res = get_language_versions_of_page(&mut conn, &roles, course_language_group_id, *page_id)
        .await?;
    token.authorized_ok(web::Json(res))
}

/**
POST `/api/v0/cms/pages/:page_id/language-versions/link` - Links an existing page of another language version as the page's counterpart.
*/
#[instrument(skip_all, fields(page_id = ?page_id))]
#[utoipa::path(
    post,
    path = "/{page_id}/language-versions/link",
    operation_id = "linkCmsPageCounterpart",
    tag = "cms_pages",
    params(("page_id" = Uuid, Path, description = "Page id")),
    request_body = LinkPageCounterpartRequest,
    responses((status = 200, description = "The page's counterparts after linking", body = PageLanguageVersions))
)]
async fn link_page_counterpart(
    page_id: web::Path<Uuid>,
    payload: web::Json<LinkPageCounterpartRequest>,
    pool: web::Data<PgPool>,
    user: AuthUser,
) -> ControllerResult<web::Json<PageLanguageVersions>> {
    let mut conn = pool.acquire().await?;
    let roles = fetch_user_roles(&mut conn, Some(user.id)).await?;
    authorize_with_fetched_list_of_roles(&mut conn, Act::Edit, Res::Page(*page_id), &roles).await?;
    authorize_with_fetched_list_of_roles(
        &mut conn,
        Act::Edit,
        Res::Page(payload.counterpart_page_id),
        &roles,
    )
    .await?;
    let course_id = get_course_id_of_page(&mut conn, *page_id).await?;
    // Linking can replace counterpart links in any course of the group, as /page-links can.
    let (token, course_language_group_id) =
        authorize_edit_on_language_versions(&mut conn, &roles, course_id, None).await?;
    let snapshot = snapshot::load(&mut conn, course_language_group_id, StudentCounts::Omit).await?;
    let counterpart_course_id = snapshot
        .pages
        .iter()
        .find(|p| p.page.id == payload.counterpart_page_id)
        .map(|p| p.page.course_id);
    // Keeps the page's counterparts in the other languages; one in the counterpart's language
    // is replaced.
    let ids: Vec<Uuid> = [*page_id, payload.counterpart_page_id]
        .into_iter()
        .chain(
            linked_counterparts(&snapshot, *page_id)
                .filter(|p| Some(p.course_id) != counterpart_course_id)
                .map(|p| p.id),
        )
        .collect();
    linking::apply_link_changes(
        &mut conn,
        LinkedItemKind::Page,
        course_language_group_id,
        user.id,
        &[CounterpartLinkChange::Link { ids }],
    )
    .await?;
    let res = get_language_versions_of_page(&mut conn, &roles, course_language_group_id, *page_id)
        .await?;
    token.authorized_ok(web::Json(res))
}

async fn get_course_id_of_page(
    conn: &mut PgConnection,
    page_id: Uuid,
) -> Result<Uuid, ControllerError> {
    match models::pages::get_course_and_exam_id(conn, page_id).await? {
        CourseOrExamId::Course(course_id) => Ok(course_id),
        CourseOrExamId::Exam(_) => Err(controller_err!(
            BadRequest,
            "Only course pages have language versions."
        )),
    }
}

fn live_pages(snapshot: &LanguageGroupSnapshot) -> impl Iterator<Item = &LanguageVersionPage> {
    snapshot
        .pages
        .iter()
        .filter(|p| !p.is_foreign && !p.page.is_deleted)
        .map(|p| &p.page)
}

/// The page's live counterpart in each other course of the group; the first one where a course
/// has several.
fn linked_counterparts(
    snapshot: &LanguageGroupSnapshot,
    page_id: Uuid,
) -> impl Iterator<Item = &LanguageVersionPage> {
    let page = live_pages(snapshot).find(|p| p.id == page_id);
    snapshot
        .courses
        .iter()
        .filter(move |c| page.is_some_and(|page| c.id != page.course_id))
        .filter_map(move |course| {
            let group_id = page?.page_language_group_id?;
            live_pages(snapshot)
                .find(|p| p.course_id == course.id && p.page_language_group_id == Some(group_id))
        })
}

/// The page's counterpart in each other live course of its language group, as the user with
/// `roles` sees them.
async fn get_language_versions_of_page(
    conn: &mut PgConnection,
    roles: &[Role],
    course_language_group_id: Uuid,
    page_id: Uuid,
) -> Result<PageLanguageVersions, ControllerError> {
    let (snapshot, can_edit_all_courses) = load_snapshot(
        conn,
        roles,
        course_language_group_id,
        &[],
        StudentCounts::Omit,
    )
    .await?;
    let lineage = suggestions::get_copy_lineage(conn, &snapshot).await?;

    let Some(page) = live_pages(&snapshot).find(|p| p.id == page_id) else {
        return Err(controller_err!(NotFound, "The page is deleted."));
    };
    let suggested_counterparts = suggestions::suggest_page_counterparts(&snapshot, &lineage, page);
    let counterparts: Vec<&LanguageVersionPage> = linked_counterparts(&snapshot, page_id).collect();
    let groups_in_page_language: HashSet<Uuid> = live_pages(&snapshot)
        .filter(|p| p.course_id == page.course_id)
        .filter_map(|p| p.page_language_group_id)
        .collect();

    let versions = snapshot
        .courses
        .iter()
        .filter(|c| c.id != page.course_id)
        .map(|course| {
            let counterpart = counterparts
                .iter()
                .find(|p| p.course_id == course.id)
                .map(|p| (*p).clone());
            let link_candidates = if counterpart.is_some() {
                Vec::new()
            } else {
                let suggested_page_id = suggested_counterparts
                    .get(&course.id)
                    .filter(|(_, sureness)| *sureness != SuggestionSureness::Unsure)
                    .map(|(p, _)| p.id);
                live_pages(&snapshot)
                    .filter(|p| p.course_id == course.id)
                    .map(|p| PageLinkCandidate {
                        page: p.clone(),
                        is_linked: p
                            .page_language_group_id
                            .is_some_and(|g| groups_in_page_language.contains(&g)),
                        is_suggested: Some(p.id) == suggested_page_id,
                    })
                    .collect()
            };
            PageLanguageVersion {
                course_id: course.id,
                course_name: course.name.clone(),
                language_code: course.language_code.clone(),
                can_edit: course.can_edit,
                counterpart,
                link_candidates,
            }
        })
        .collect();
    Ok(PageLanguageVersions {
        page: page.clone(),
        versions,
        can_edit_all_courses,
    })
}

/**
Add a route for each controller in this module.

The name starts with an underline in order to appear before other functions in the module documentation.

We add the routes by calling the route method instead of using the route annotations because this method preserves the function signatures for documentation.
*/
pub fn _add_routes(cfg: &mut ServiceConfig) {
    cfg.route("/{page_id}", web::get().to(get_page))
        .route("/{page_id}/info", web::get().to(get_page_info))
        .route(
            "/{page_id}/page-navigation",
            web::get().to(get_page_navigation),
        )
        .route("/{page_id}", web::put().to(update_page))
        .route(
            "/{page_id}/exercises-with-submissions",
            web::post().to(get_exercises_with_submissions),
        )
        .route(
            "/{page_id}/pending-agent-changes",
            web::get().to(get_pending_agent_changes),
        )
        .route(
            "/{page_id}/language-versions",
            web::get().to(get_page_language_versions),
        )
        .route(
            "/{page_id}/language-versions/link",
            web::post().to(link_page_counterpart),
        );
}
