use models::{
    pages::SearchRequest,
    user_details::{FuzzyUserSearchResults, UserDetail},
    verified_student_numbers::{self, StudentNumberVerificationMethod},
};
use secrecy::ExposeSecret;
use utoipa::{OpenApi, ToSchema};

use crate::{
    domain::{
        authorization::{authorize_with_fetched_list_of_roles, fetch_user_roles, is_permitted},
        user_info::UserInfoPayload,
    },
    prelude::*,
};
use headless_lms_utils::{ip_to_country::IpToCountryMapper, services::tmc::TmcClient};
use std::net::IpAddr;

#[derive(OpenApi)]
#[openapi(paths(
    get_user_details,
    get_user_details_by_courses,
    search_users_exact,
    search_users_fuzzy,
    get_student_numbers,
    get_users_by_course_id,
    get_bulk_user_details,
    get_user_details_for_user,
    get_user_country_by_ip,
    update_user_info
))]
pub(crate) struct MainFrontendUserDetailsApiDoc;

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]

pub struct BulkUserDetailsRequest {
    pub user_ids: Vec<Uuid>,
    pub course_id: Uuid,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]

pub struct UserDetailsRequest {
    pub user_id: Uuid,
    pub course_ids: Vec<Uuid>,
}

/**
GET `/api/v0/main-frontend/user-details/{course_id}/user/{user_id}` - Find user details by user id with course permission check
Only returns user details if the user is enrolled in the specified course
*/
#[instrument(skip_all, fields(path = ?path))]
#[utoipa::path(
    get,
    path = "/{course_id}/user/{user_id}",
    operation_id = "getUserDetailsByCourseAndUserId",
    tag = "user-details",
    params(
        ("course_id" = Uuid, Path, description = "Course id"),
        ("user_id" = Uuid, Path, description = "User id")
    ),
    responses(
        (status = 200, description = "User details", body = UserDetail)
    )
)]
pub async fn get_user_details(
    user: AuthUser,
    pool: web::Data<PgPool>,
    path: web::Path<(Uuid, Uuid)>,
) -> ControllerResult<web::Json<UserDetail>> {
    let (course_id, user_id) = path.into_inner();
    let mut conn = pool.acquire().await?;

    let token = authorize(
        &mut conn,
        Act::ViewUserProgressOrDetails,
        Some(user.id),
        Res::Course(course_id),
    )
    .await?;
    let res =
        models::user_details::get_user_details_by_user_id_for_course(&mut conn, user_id, course_id)
            .await?;
    token.authorized_ok(web::Json(res))
}

/**
POST `/api/v0/main-frontend/user-details/user-by-courses` - Find user details by user id with multi-course permission check
Returns user details if the user has permission to view user details through any of the specified courses
*/
#[instrument(skip_all)]
#[utoipa::path(
    post,
    path = "/user-by-courses",
    operation_id = "getUserDetailsByCourses",
    tag = "user-details",
    request_body = UserDetailsRequest,
    responses(
        (status = 200, description = "User details", body = UserDetail),
        (status = 403, description = "Forbidden", body = serde_json::Value),
        (status = 404, description = "User details not found", body = serde_json::Value),
        (status = 500, description = "Internal server error", body = serde_json::Value)
    )
)]
pub async fn get_user_details_by_courses(
    user: AuthUser,
    pool: web::Data<PgPool>,
    payload: web::Json<UserDetailsRequest>,
) -> ControllerResult<web::Json<UserDetail>> {
    let mut conn = pool.acquire().await?;

    // Check if the user has permission to view user details through any of the provided courses
    let mut token = None;
    let mut authorized_course_ids = Vec::new();

    if payload.course_ids.is_empty() {
        // One can view the details though global permissions even though they have not started any course yet
        token = Some(
            authorize(
                &mut conn,
                Act::ViewUserProgressOrDetails,
                Some(user.id),
                Res::GlobalPermissions,
            )
            .await?,
        );
    } else {
        for course_id in &payload.course_ids {
            if let Ok(auth_token) = authorize(
                &mut conn,
                Act::ViewUserProgressOrDetails,
                Some(user.id),
                Res::Course(*course_id),
            )
            .await
            {
                if token.is_none() {
                    token = Some(auth_token);
                }
                authorized_course_ids.push(*course_id);
            }
        }
    }

    let token = token.ok_or_else(|| {
        ControllerError::new(
            ControllerErrorType::Forbidden,
            "No permission to view user details through any of the provided courses".to_string(),
            None,
        )
    })?;

    if !payload.course_ids.is_empty() {
        let enrollments = models::course_instance_enrollments::get_by_user_id_and_course_ids(
            &mut conn,
            payload.user_id,
            &authorized_course_ids,
        )
        .await?;
        let roles = models::roles::get_by_user_id_and_course_ids(
            &mut conn,
            payload.user_id,
            &authorized_course_ids,
        )
        .await?;
        if enrollments.is_empty() && roles.is_empty() {
            return Err(controller_err!(
                Forbidden,
                "Target user is not linked to an authorized course".to_string()
            ));
        }
    }

    // If we have permission, get the user details without course restriction
    let res = models::user_details::get_user_details_by_user_id(&mut conn, payload.user_id).await?;
    token.authorized_ok(web::Json(res))
}

/// Most accounts one [`get_student_numbers`] request may ask about.
const STUDENT_NUMBER_LOOKUP_LIMIT: usize = 200;

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct StudentNumbersRequest {
    pub user_ids: Vec<Uuid>,
}

/// An account's live verified student number.
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct UserStudentNumber {
    /// The link itself, as the admin unlink endpoint takes it.
    pub id: Uuid,
    pub user_id: Uuid,
    pub student_number: String,
    pub verified_via: StudentNumberVerificationMethod,
}

/**
POST `/api/v0/main-frontend/user-details/search-exact` - Finds the users whose id, email, TMC id or, for a viewer allowed to see student numbers, student number equals the query
*/
#[instrument(skip_all)]
#[utoipa::path(
    post,
    path = "/search-exact",
    operation_id = "searchUserDetailsExact",
    tag = "user-details",
    request_body = SearchRequest,
    responses(
        (status = 200, description = "Users whose id, email, TMC id or student number equals the query", body = [UserDetail])
    )
)]
pub async fn search_users_exact(
    user: AuthUser,
    pool: web::Data<PgPool>,
    payload: web::Json<SearchRequest>,
) -> ControllerResult<web::Json<Vec<UserDetail>>> {
    let mut conn = pool.acquire().await?;

    let roles = fetch_user_roles(&mut conn, Some(user.id)).await?;
    let token = authorize_with_fetched_list_of_roles(
        &mut conn,
        Act::ViewUserProgressOrDetails,
        Res::GlobalPermissions,
        &roles,
    )
    .await?;
    let can_see_student_numbers = is_permitted(
        &mut conn,
        Act::ViewAndManageCreditRegistrations,
        Res::GlobalPermissions,
        &roles,
    )
    .await?;
    let res = models::user_details::search_for_user_details_exact(
        &mut conn,
        &payload.query,
        can_see_student_numbers,
    )
    .await?;
    token.authorized_ok(web::Json(res))
}

/**
POST `/api/v0/main-frontend/user-details/student-numbers` - The live verified student numbers of the given accounts; accounts without one are left out
*/
#[instrument(skip_all)]
#[utoipa::path(
    post,
    path = "/student-numbers",
    operation_id = "getUserStudentNumbers",
    tag = "user-details",
    request_body = StudentNumbersRequest,
    responses(
        (status = 200, description = "The accounts' live verified student numbers", body = [UserStudentNumber]),
        (status = 400, description = "Too many user ids")
    )
)]
pub async fn get_student_numbers(
    user: AuthUser,
    pool: web::Data<PgPool>,
    payload: web::Json<StudentNumbersRequest>,
) -> ControllerResult<web::Json<Vec<UserStudentNumber>>> {
    let mut conn = pool.acquire().await?;

    let token = authorize(
        &mut conn,
        Act::ViewAndManageCreditRegistrations,
        Some(user.id),
        Res::GlobalPermissions,
    )
    .await?;
    if payload.user_ids.len() > STUDENT_NUMBER_LOOKUP_LIMIT {
        return Err(ControllerError::new(
            ControllerErrorType::BadRequest,
            format!("At most {STUDENT_NUMBER_LOOKUP_LIMIT} user ids per request."),
            None,
        ));
    }
    let res = verified_student_numbers::get_by_user_ids(&mut conn, &payload.user_ids)
        .await?
        .into_iter()
        .map(|link| UserStudentNumber {
            id: link.id,
            user_id: link.user_id,
            student_number: link.student_number.expose_secret().to_owned(),
            verified_via: link.verified_via,
        })
        .collect();
    token.authorized_ok(web::Json(res))
}

/**
POST `/api/v0/main-frontend/user-details/search-fuzzy` - Typo-tolerant search by name or email
*/
#[instrument(skip_all)]
#[utoipa::path(
    post,
    path = "/search-fuzzy",
    operation_id = "searchUserDetailsFuzzy",
    tag = "user-details",
    request_body = SearchRequest,
    responses(
        (status = 200, description = "Users whose name or email resembles the query", body = FuzzyUserSearchResults)
    )
)]
pub async fn search_users_fuzzy(
    user: AuthUser,
    pool: web::Data<PgPool>,
    payload: web::Json<SearchRequest>,
) -> ControllerResult<web::Json<FuzzyUserSearchResults>> {
    let mut conn = pool.acquire().await?;

    let token = authorize(
        &mut conn,
        Act::ViewUserProgressOrDetails,
        Some(user.id),
        Res::GlobalPermissions,
    )
    .await?;
    let res =
        models::user_details::search_for_user_details_fuzzy(&mut conn, &payload.query).await?;
    token.authorized_ok(web::Json(res))
}

/**
GET `/api/v0/main-frontend/user-details/get-users-by-course-id` - Get user details of users that are in the course
*/
#[utoipa::path(
    get,
    path = "/{course_id}/get-users-by-course-id",
    operation_id = "getUsersByCourseIdForUserDetails",
    tag = "user-details",
    params(
        ("course_id" = Uuid, Path, description = "Course id")
    ),
    responses(
        (status = 200, description = "Users by course id", body = [UserDetail])
    )
)]
pub async fn get_users_by_course_id(
    course_id: web::Path<Uuid>,
    user: AuthUser,
    pool: web::Data<PgPool>,
) -> ControllerResult<web::Json<Vec<UserDetail>>> {
    let mut conn = pool.acquire().await?;

    let token = authorize(
        &mut conn,
        Act::ViewUserProgressOrDetails,
        Some(user.id),
        Res::Course(*course_id),
    )
    .await?;
    let res = models::user_details::get_users_by_course_id(&mut conn, *course_id).await?;
    token.authorized_ok(web::Json(res))
}

/**
POST `/api/v0/main-frontend/user-details/bulk-user-details` - Get user details for a list of user IDs with course permission check
Only returns user details for users who are actually enrolled in the specified course
*/
#[instrument(skip_all)]
#[utoipa::path(
    post,
    path = "/bulk-user-details",
    operation_id = "getBulkUserDetails",
    tag = "user-details",
    request_body = BulkUserDetailsRequest,
    responses(
        (status = 200, description = "Bulk user details", body = [UserDetail])
    )
)]
pub async fn get_bulk_user_details(
    user: AuthUser,
    pool: web::Data<PgPool>,
    payload: web::Json<BulkUserDetailsRequest>,
) -> ControllerResult<web::Json<Vec<UserDetail>>> {
    let mut conn = pool.acquire().await?;

    let token = authorize(
        &mut conn,
        Act::ViewUserProgressOrDetails,
        Some(user.id),
        Res::Course(payload.course_id),
    )
    .await?;
    let res = models::user_details::get_user_details_by_user_ids_for_course(
        &mut conn,
        &payload.user_ids,
        payload.course_id,
    )
    .await?;
    token.authorized_ok(web::Json(res))
}

/**
GET `/api/v0/main-frontend/user-details/user-details-for-user` - Get authenticated user's own details
*/
#[instrument(skip_all)]
#[utoipa::path(
    get,
    path = "/user-details-for-user",
    operation_id = "getUserDetailsForAuthenticatedUser",
    tag = "user-details",
    responses(
        (status = 200, description = "Authenticated user details", body = UserDetail)
    )
)]
pub async fn get_user_details_for_user(
    user: AuthUser,
    pool: web::Data<PgPool>,
) -> ControllerResult<web::Json<UserDetail>> {
    let mut conn = pool.acquire().await?;

    let token = skip_authorize();
    let user_id = user.id;
    let res = models::user_details::get_user_details_by_user_id(&mut conn, user_id).await?;
    token.authorized_ok(web::Json(res))
}

#[utoipa::path(
    get,
    path = "/users-ip-country",
    operation_id = "getUsersIpCountry",
    tag = "user-details",
    responses(
        (status = 200, description = "Country inferred from request IP", body = String)
    )
)]
pub async fn get_user_country_by_ip(
    req: HttpRequest,
    ip_to_country_mapper: web::Data<IpToCountryMapper>,
) -> ControllerResult<String> {
    let connection_info = req.connection_info();

    let ip: Option<IpAddr> = connection_info
        .realip_remote_addr()
        .and_then(|ip| ip.parse::<IpAddr>().ok());

    let country = ip
        .and_then(|ip| ip_to_country_mapper.map_ip_to_country(&ip))
        .map(|c| c.to_string())
        .unwrap_or_default();

    let token = skip_authorize();
    token.authorized_ok(country)
}

/**
POST `/api/v0/main-frontend/user-details/update-user-info` - Updates the users information such as email, name, country and email communication consent

A new email reaches TMC only once it is verified, through
[`crate::controllers::main_frontend::email_verification::verify_email_ownership`], unless email
ownership verification is off.
*/
#[instrument(skip_all)]
#[utoipa::path(
    post,
    path = "/update-user-info",
    operation_id = "updateUserInfo",
    tag = "user-details",
    request_body = UserInfoPayload,
    responses(
        (status = 200, description = "Updated user details", body = UserDetail)
    )
)]
pub async fn update_user_info(
    user: AuthUser,
    pool: web::Data<PgPool>,
    payload: web::Json<UserInfoPayload>,
    tmc_client: web::Data<TmcClient>,
    app_conf: web::Data<ApplicationConfiguration>,
) -> ControllerResult<web::Json<UserDetail>> {
    let mut conn = pool.acquire().await?;
    let updated =
        domain::user_info::update_user_info(&mut conn, user.id, &payload, &tmc_client, &app_conf)
            .await?;

    if updated.email_changed {
        // After the commit: a rolled-back edit must not mail a code for an address the account lacks.
        domain::email_ownership_verification::queue_verification_email_best_effort(
            &mut conn,
            app_conf.enable_email_ownership_verification,
            user.id,
        )
        .await;
    }

    let token = skip_authorize();
    token.authorized_ok(web::Json(updated.user_details))
}

pub fn _add_routes(cfg: &mut ServiceConfig) {
    cfg.route("/search-exact", web::post().to(search_users_exact))
        .route("/search-fuzzy", web::post().to(search_users_fuzzy))
        .route("/student-numbers", web::post().to(get_student_numbers))
        .route(
            "/{course_id}/user/{user_id}",
            web::get().to(get_user_details),
        )
        .route(
            "/user-by-courses",
            web::post().to(get_user_details_by_courses),
        )
        .route("/users-ip-country", web::get().to(get_user_country_by_ip))
        .route(
            "/user-details-for-user",
            web::get().to(get_user_details_for_user),
        )
        .route("/update-user-info", web::post().to(update_user_info))
        .route(
            "/{course_id}/get-users-by-course-id",
            web::get().to(get_users_by_course_id),
        )
        .route("/bulk-user-details", web::post().to(get_bulk_user_details));
}
