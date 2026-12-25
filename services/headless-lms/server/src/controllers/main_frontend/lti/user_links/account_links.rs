//! Listing and removing account links, for their owner and for global admins.

use headless_lms_lti::tool::linking;
use models::lti::lti_user_links::{self, LtiUserLinkWithPlatform};
use secrecy::SecretString;
use utoipa::{IntoParams, ToSchema};

use crate::controllers::main_frontend::lti::registrations::authorize_admin;
use crate::prelude::*;

/// One of the signed-in user's own links.
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone, ToSchema)]
pub struct OwnLtiLink {
    pub id: Uuid,
    pub platform_name: String,
    pub created_at: DateTime<Utc>,
    pub last_used_at: DateTime<Utc>,
    /// An exam has been opened or taken, so only an admin can remove the link.
    pub is_locked: bool,
}

/**
GET `/api/v0/main-frontend/lti/user-links` - The platforms the signed-in account is linked to.
*/
#[instrument(skip_all)]
#[utoipa::path(
    get,
    path = "",
    operation_id = "getOwnLtiLinks",
    tag = "lti-user-links",
    responses((status = 200, description = "Links", body = Vec<OwnLtiLink>))
)]
pub async fn get_own_lti_links(
    pool: web::Data<PgPool>,
    user: AuthUser,
) -> ControllerResult<web::Json<Vec<OwnLtiLink>>> {
    let token = skip_authorize();
    let mut conn = pool.acquire().await?;
    let mut links = Vec::new();
    for link in lti_user_links::get_by_user_with_platform(&mut conn, user.id).await? {
        let registration_id = link.lti_platform_registration_id;
        links.push(OwnLtiLink {
            id: link.id,
            platform_name: link.platform_name,
            created_at: link.created_at,
            last_used_at: link.last_used_at,
            is_locked: lti_user_links::has_exam_history(&mut conn, registration_id, user.id)
                .await?,
        });
    }
    token.authorized_ok(web::Json(links))
}

/**
DELETE `/api/v0/main-frontend/lti/user-links/{link_id}` - Removes one of the signed-in account's own
links. 404 for anyone else's, 422 for one that only an admin can remove.
*/
#[instrument(skip_all)]
#[utoipa::path(
    delete,
    path = "/{link_id}",
    operation_id = "removeOwnLtiLink",
    tag = "lti-user-links",
    params(("link_id" = Uuid, Path, description = "Link id")),
    responses(
        (status = 200, description = "Removed", body = ()),
        (status = 422, description = "An exam was opened or taken, so only an admin can remove it"),
        (status = 404, description = "The account has no such link")
    )
)]
pub async fn remove_own_lti_link(
    pool: web::Data<PgPool>,
    user: AuthUser,
    link_id: web::Path<Uuid>,
) -> ControllerResult<web::Json<()>> {
    let token = skip_authorize();
    let mut tx = pool.begin().await?;
    linking::unlink(&mut tx, *link_id, user.id, user.id).await?;
    tx.commit().await?;
    token.authorized_ok(web::Json(()))
}

/**
GET `/api/v0/main-frontend/lti/user-links/users/{user_id}` - A user's links. Global admins only.
*/
#[instrument(skip_all)]
#[utoipa::path(
    get,
    path = "/users/{user_id}",
    operation_id = "getLtiLinksOfUser",
    tag = "lti-user-links",
    params(("user_id" = Uuid, Path, description = "User id")),
    responses((status = 200, description = "Links", body = Vec<LtiUserLinkWithPlatform>))
)]
pub async fn get_lti_links_of_user(
    pool: web::Data<PgPool>,
    user: AuthUser,
    user_id: web::Path<Uuid>,
) -> ControllerResult<web::Json<Vec<LtiUserLinkWithPlatform>>> {
    let mut conn = pool.acquire().await?;
    let token = authorize_admin(&mut conn, &user).await?;
    let links = lti_user_links::get_by_user_with_platform(&mut conn, *user_id).await?;
    token.authorized_ok(web::Json(links))
}

/**
DELETE `/api/v0/main-frontend/lti/user-links/users/{user_id}/{link_id}` - Removes a user's link.
Global admins only. 404 when the link is not that user's.
*/
#[instrument(skip_all)]
#[utoipa::path(
    delete,
    path = "/users/{user_id}/{link_id}",
    operation_id = "removeLtiLinkOfUser",
    tag = "lti-user-links",
    params(
        ("user_id" = Uuid, Path, description = "User id"),
        ("link_id" = Uuid, Path, description = "Link id")
    ),
    responses(
        (status = 200, description = "Removed", body = ()),
        (status = 404, description = "The user has no such link"),
        (status = 422, description = "Own link, and an exam was opened or taken")
    )
)]
pub async fn remove_lti_link_of_user(
    pool: web::Data<PgPool>,
    user: AuthUser,
    path: web::Path<(Uuid, Uuid)>,
) -> ControllerResult<web::Json<()>> {
    let (user_id, link_id) = path.into_inner();
    let mut tx = pool.begin().await?;
    let token = authorize_admin(&mut tx, &user).await?;
    linking::unlink(&mut tx, link_id, user_id, user.id).await?;
    tx.commit().await?;
    token.authorized_ok(web::Json(()))
}

/// A platform's user.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct FindLtiLinksQuery {
    pub registration_id: Uuid,
    /// The platform's id for its user.
    #[param(value_type = String)]
    pub sub: SecretString,
}

/**
GET `/api/v0/main-frontend/lti/user-links/search` - The link of a platform's user, if there is one, also to
an account that has been deleted. Global admins only.
*/
#[utoipa::path(
    get,
    path = "/search",
    operation_id = "findLtiLinks",
    tag = "lti-user-links",
    params(FindLtiLinksQuery),
    responses((status = 200, description = "At most one link", body = Vec<LtiUserLinkWithPlatform>))
)]
#[instrument(skip_all)]
pub async fn find_lti_links(
    pool: web::Data<PgPool>,
    user: AuthUser,
    query: web::Query<FindLtiLinksQuery>,
) -> ControllerResult<web::Json<Vec<LtiUserLinkWithPlatform>>> {
    let mut conn = pool.acquire().await?;
    let token = authorize_admin(&mut conn, &user).await?;
    let link = lti_user_links::get_by_registration_and_sub_with_platform(
        &mut conn,
        query.registration_id,
        &query.sub,
    )
    .await?;
    token.authorized_ok(web::Json(link.into_iter().collect()))
}
