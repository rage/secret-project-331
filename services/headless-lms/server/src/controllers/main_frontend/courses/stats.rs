//! Controllers for requests starting with `/api/v0/main-frontend/{course_id}/stats`.

use crate::{domain::authorization::authorize, prelude::*};
use headless_lms_models::ModelError;
use headless_lms_models::library::TimeGranularity;
use headless_lms_models::library::course_stats::StudentsByCountryTotalsResult;
use headless_lms_utils::prelude::{UtilError, UtilErrorType};
use models::library::course_stats::{AverageMetric, CohortActivity, CountResult};
use std::collections::HashMap;
use std::time::Duration;
use utoipa::OpenApi;
use uuid::Uuid;

#[derive(OpenApi)]
#[openapi(
    paths(
        get_total_users_started_course,
        get_total_users_completed_course,
        get_total_users_returned_at_least_one_exercise,
        get_avg_time_to_first_submission_history,
        get_cohort_activity_history,
        get_total_users_started_all_language_versions,
        get_unique_users_starting_history_all_language_versions,
        get_course_completions_history_all_language_versions,
        get_course_completions_history,
        get_users_returning_exercises_history,
        get_first_exercise_submissions_history,
        get_unique_users_starting_history,
        get_total_users_started_course_by_instance,
        get_total_users_completed_course_by_instance,
        get_total_users_returned_at_least_one_exercise_by_instance,
        get_course_completions_history_by_instance,
        get_unique_users_starting_history_by_instance,
        get_first_exercise_submissions_history_by_instance,
        get_users_returning_exercises_history_by_instance,
        get_student_enrollments_by_country,
        get_student_completions_by_country,
        get_students_by_country_totals,
        get_first_exercise_submissions_by_module,
        get_course_completions_history_by_custom_time_period,
        get_unique_users_starting_history_custom_time_period,
        get_total_users_started_course_custom_time_period,
        get_total_users_completed_course_custom_time_period,
        get_total_users_returned_exercises_custom_time_period
    ),
    components(schemas(
        TimeGranularity,
        CountResult,
        AverageMetric,
        CohortActivity,
        StudentsByCountryTotalsResult
    ))
)]
pub(crate) struct MainFrontendCourseStatsApiDoc;

const CACHE_DURATION: Duration = Duration::from_secs(3600);

/// Endpoint name prefix of the stats cached per course language group rather than per course.
const ALL_LANGUAGE_VERSIONS_ENDPOINT_PREFIX: &str = "all-language-versions-";

fn stats_cache_key(endpoint: &str, id: Uuid, extra_params: Option<&str>) -> String {
    match extra_params {
        Some(params) => format!("stats:{}:{}:{}", endpoint, id, params),
        None => format!("stats:{}:{}", endpoint, id),
    }
}

/// Helper function to handle caching for stats endpoints
async fn cached_stats_query<F, Fut, T>(
    cache: &Cache,
    endpoint: &str,
    course_id: Uuid,
    extra_params: Option<&str>,
    duration: Duration,
    f: F,
) -> Result<T, ControllerError>
where
    F: FnOnce() -> Fut,
    Fut: std::future::Future<Output = Result<T, ModelError>>,
    T: serde::Serialize + serde::de::DeserializeOwned,
{
    let cache_key = stats_cache_key(endpoint, course_id, extra_params);

    let wrapped_f = || async {
        f().await.map_err(|err| {
            UtilError::new(UtilErrorType::Other, "Failed to get data", Some(err.into()))
        })
    };

    cache
        .get_or_set(cache_key, duration, wrapped_f)
        .await
        .map_err(|_| {
            ControllerError::new(
                ControllerErrorType::InternalServerError,
                "Failed to get data",
                None,
            )
        })
}

/// Drops the cached all-language-versions stats of the group, e.g. after a course joins or leaves
/// it.
pub(crate) async fn invalidate_all_language_versions_stats(
    cache: &Cache,
    course_language_group_id: Uuid,
) {
    let pattern = stats_cache_key(
        &format!("{ALL_LANGUAGE_VERSIONS_ENDPOINT_PREFIX}*"),
        course_language_group_id,
        None,
    );
    cache.invalidate_matching(&pattern).await;
}

/// GET `/api/v0/main-frontend/{course_id}/stats/total-users-started-course`
#[utoipa::path(
    get,
    path = "/total-users-started-course",
    operation_id = "getTotalUsersStartedCourse",
    tag = "course-stats",
    params(("course_id" = Uuid, Path, description = "Course id")),
    responses((status = 200, description = "Total users started course", body = CountResult))
)]
#[instrument(skip_all, fields(course_id = ?course_id))]
async fn get_total_users_started_course(
    pool: web::Data<PgPool>,
    user: AuthUser,
    course_id: web::Path<Uuid>,
    cache: web::Data<Cache>,
) -> ControllerResult<web::Json<CountResult>> {
    let mut conn = pool.acquire().await?;
    let token = authorize(
        &mut conn,
        Act::ViewStats,
        Some(user.id),
        Res::Course(*course_id),
    )
    .await?;

    let res = cached_stats_query(
        &cache,
        "total-users-started-course",
        *course_id,
        None,
        CACHE_DURATION,
        || async {
            models::library::course_stats::get_total_users_started_course(&mut conn, *course_id)
                .await
        },
    )
    .await?;

    token.authorized_ok(web::Json(res))
}

/// GET `/api/v0/main-frontend/{course_id}/stats/total-users-completed`
#[utoipa::path(
    get,
    path = "/total-users-completed",
    operation_id = "getTotalUsersCompletedCourse",
    tag = "course-stats",
    params(("course_id" = Uuid, Path, description = "Course id")),
    responses((status = 200, description = "Total users completed course", body = CountResult))
)]
#[instrument(skip_all, fields(course_id = ?course_id))]
async fn get_total_users_completed_course(
    pool: web::Data<PgPool>,
    user: AuthUser,
    course_id: web::Path<Uuid>,
    cache: web::Data<Cache>,
) -> ControllerResult<web::Json<CountResult>> {
    let mut conn = pool.acquire().await?;
    let token = authorize(
        &mut conn,
        Act::ViewStats,
        Some(user.id),
        Res::Course(*course_id),
    )
    .await?;

    let res = cached_stats_query(
        &cache,
        "total-users-completed",
        *course_id,
        None,
        CACHE_DURATION,
        || async {
            models::library::course_stats::get_total_users_completed_course(&mut conn, *course_id)
                .await
        },
    )
    .await?;

    token.authorized_ok(web::Json(res))
}

/// GET `/api/v0/main-frontend/{course_id}/stats/total-users-returned-exercises`
#[utoipa::path(
    get,
    path = "/total-users-returned-exercises",
    operation_id = "getTotalUsersReturnedExercises",
    tag = "course-stats",
    params(("course_id" = Uuid, Path, description = "Course id")),
    responses((status = 200, description = "Total users returned exercises", body = CountResult))
)]
#[instrument(skip_all, fields(course_id = ?course_id))]
async fn get_total_users_returned_at_least_one_exercise(
    pool: web::Data<PgPool>,
    user: AuthUser,
    course_id: web::Path<Uuid>,
    cache: web::Data<Cache>,
) -> ControllerResult<web::Json<CountResult>> {
    let mut conn = pool.acquire().await?;
    let token = authorize(
        &mut conn,
        Act::ViewStats,
        Some(user.id),
        Res::Course(*course_id),
    )
    .await?;

    let res = cached_stats_query(
        &cache,
        "total-users-returned-exercises",
        *course_id,
        None,
        CACHE_DURATION,
        || async {
            models::library::course_stats::get_total_users_returned_at_least_one_exercise(
                &mut conn, *course_id,
            )
            .await
        },
    )
    .await?;

    token.authorized_ok(web::Json(res))
}

/// GET `/api/v0/main-frontend/{course_id}/stats/avg-time-to-first-submission/{granularity}/{time_window}`
///
/// Returns average time to first submission statistics with specified time granularity and window.
/// - granularity: "year", "month", or "day"
/// - time_window: number of time units to look back
#[utoipa::path(
    get,
    path = "/avg-time-to-first-submission/{granularity}/{time_window}",
    operation_id = "getAvgTimeToFirstSubmissionHistory",
    tag = "course-stats",
    params(
        ("course_id" = Uuid, Path, description = "Course id"),
        ("granularity" = TimeGranularity, Path, description = "Time granularity"),
        ("time_window" = u16, Path, description = "Time window")
    ),
    responses((status = 200, description = "Average time to first submission history", body = [AverageMetric]))
)]
#[instrument(skip_all, fields(path = ?path))]
async fn get_avg_time_to_first_submission_history(
    pool: web::Data<PgPool>,
    user: AuthUser,
    path: web::Path<(Uuid, TimeGranularity, u16)>,
    cache: web::Data<Cache>,
) -> ControllerResult<web::Json<Vec<AverageMetric>>> {
    let (course_id, granularity, time_window) = path.into_inner();
    let mut conn = pool.acquire().await?;
    let token = authorize(
        &mut conn,
        Act::ViewStats,
        Some(user.id),
        Res::Course(course_id),
    )
    .await?;

    let cache_key = format!(
        "avg-time-to-first-submission-{}-{}",
        granularity, time_window
    );
    let res = cached_stats_query(
        &cache,
        &cache_key,
        course_id,
        None,
        CACHE_DURATION,
        || async {
            models::library::course_stats::avg_time_to_first_submission_history(
                &mut conn,
                course_id,
                granularity,
                time_window,
            )
            .await
        },
    )
    .await?;

    token.authorized_ok(web::Json(res))
}

/// GET `/api/v0/main-frontend/{course_id}/stats/cohort-activity/{granularity}/{history_window}/{tracking_window}`
#[utoipa::path(
    get,
    path = "/cohort-activity/{granularity}/{history_window}/{tracking_window}",
    operation_id = "getCohortActivityHistory",
    tag = "course-stats",
    params(
        ("course_id" = Uuid, Path, description = "Course id"),
        ("granularity" = TimeGranularity, Path, description = "Time granularity"),
        ("history_window" = u16, Path, description = "History window"),
        ("tracking_window" = u16, Path, description = "Tracking window")
    ),
    responses((status = 200, description = "Cohort activity history", body = [CohortActivity]))
)]
#[instrument(skip_all, fields(path = ?path))]
async fn get_cohort_activity_history(
    pool: web::Data<PgPool>,
    user: AuthUser,
    path: web::Path<(Uuid, TimeGranularity, u16, u16)>,
    cache: web::Data<Cache>,
) -> ControllerResult<web::Json<Vec<CohortActivity>>> {
    let (course_id, granularity, history_window, tracking_window) = path.into_inner();
    let mut conn = pool.acquire().await?;
    let token = authorize(
        &mut conn,
        Act::ViewStats,
        Some(user.id),
        Res::Course(course_id),
    )
    .await?;

    let res = cached_stats_query(
        &cache,
        &format!(
            "cohort-activity-{}-{}-{}",
            granularity, history_window, tracking_window
        ),
        course_id,
        None,
        CACHE_DURATION,
        || async {
            models::library::course_stats::get_cohort_activity_history(
                &mut conn,
                course_id,
                granularity,
                history_window,
                tracking_window,
            )
            .await
        },
    )
    .await?;

    token.authorized_ok(web::Json(res))
}

/// GET `/api/v0/main-frontend/{course_id}/stats/all-language-versions/total-users-started`
#[utoipa::path(
    get,
    path = "/all-language-versions/total-users-started",
    operation_id = "getTotalUsersStartedAllLanguageVersions",
    tag = "course-stats",
    params(("course_id" = Uuid, Path, description = "Course id")),
    responses((status = 200, description = "Total users started across all language versions", body = CountResult))
)]
#[instrument(skip_all, fields(course_id = ?course_id))]
async fn get_total_users_started_all_language_versions(
    pool: web::Data<PgPool>,
    user: AuthUser,
    course_id: web::Path<Uuid>,
    cache: web::Data<Cache>,
) -> ControllerResult<web::Json<CountResult>> {
    let mut conn = pool.acquire().await?;
    let token = authorize(
        &mut conn,
        Act::ViewStats,
        Some(user.id),
        Res::Course(*course_id),
    )
    .await?;

    // Get the course to find its language group ID
    let course = models::courses::get_course(&mut conn, *course_id).await?;
    let language_group_id = course.course_language_group_id;

    let res = cached_stats_query(
        &cache,
        &format!("{ALL_LANGUAGE_VERSIONS_ENDPOINT_PREFIX}total-users-started"),
        language_group_id,
        None,
        CACHE_DURATION,
        || async {
            models::library::course_stats::get_total_users_started_all_language_versions_of_a_course(
                &mut conn,
                language_group_id,
            )
            .await
        },
    )
    .await?;

    token.authorized_ok(web::Json(res))
}

/// GET `/api/v0/main-frontend/{course_id}/stats/all-language-versions/users-starting-history/{granularity}/{time_window}`
///
/// Returns unique users starting statistics for all language versions with specified time granularity and window.
/// - granularity: "year", "month", or "day"
/// - time_window: number of time units to look back
#[utoipa::path(
    get,
    path = "/all-language-versions/users-starting-history/{granularity}/{time_window}",
    operation_id = "getUniqueUsersStartingHistoryAllLanguageVersions",
    tag = "course-stats",
    params(
        ("course_id" = Uuid, Path, description = "Course id"),
        ("granularity" = TimeGranularity, Path, description = "Time granularity"),
        ("time_window" = u16, Path, description = "Time window")
    ),
    responses((status = 200, description = "Unique users starting history across all language versions", body = [CountResult]))
)]
#[instrument(skip_all, fields(path = ?path))]
async fn get_unique_users_starting_history_all_language_versions(
    pool: web::Data<PgPool>,
    user: AuthUser,
    path: web::Path<(Uuid, TimeGranularity, u16)>,
    cache: web::Data<Cache>,
) -> ControllerResult<web::Json<Vec<CountResult>>> {
    let (course_id, granularity, time_window) = path.into_inner();
    let mut conn = pool.acquire().await?;
    let token = authorize(
        &mut conn,
        Act::ViewStats,
        Some(user.id),
        Res::Course(course_id),
    )
    .await?;

    // Get the course to find its language group ID
    let course = models::courses::get_course(&mut conn, course_id).await?;
    let language_group_id = course.course_language_group_id;

    let cache_key = format!(
        "{ALL_LANGUAGE_VERSIONS_ENDPOINT_PREFIX}users-starting-{}-{}",
        granularity, time_window
    );
    let res = cached_stats_query(
        &cache,
        &cache_key,
        language_group_id,
        None,
        CACHE_DURATION,
        || async {
            models::library::course_stats::unique_users_starting_history_all_language_versions(
                &mut conn,
                language_group_id,
                granularity,
                time_window,
            )
            .await
        },
    )
    .await?;

    token.authorized_ok(web::Json(res))
}

/// GET `/api/v0/main-frontend/{course_id}/stats/all-language-versions/completions-history/{granularity}/{time_window}`
///
/// Returns completion statistics for all language versions with specified time granularity and window.
/// - granularity: "year", "month", or "day"
/// - time_window: number of time units to look back
#[utoipa::path(
    get,
    path = "/all-language-versions/completions-history/{granularity}/{time_window}",
    operation_id = "getCourseCompletionsHistoryAllLanguageVersions",
    tag = "course-stats",
    params(
        ("course_id" = Uuid, Path, description = "Course id"),
        ("granularity" = TimeGranularity, Path, description = "Time granularity"),
        ("time_window" = u16, Path, description = "Time window")
    ),
    responses((status = 200, description = "Course completions history across all language versions", body = [CountResult]))
)]
#[instrument(skip_all, fields(path = ?path))]
async fn get_course_completions_history_all_language_versions(
    pool: web::Data<PgPool>,
    user: AuthUser,
    path: web::Path<(Uuid, TimeGranularity, u16)>,
    cache: web::Data<Cache>,
) -> ControllerResult<web::Json<Vec<CountResult>>> {
    let (course_id, granularity, time_window) = path.into_inner();

    let mut conn = pool.acquire().await?;
    let token = authorize(
        &mut conn,
        Act::ViewStats,
        Some(user.id),
        Res::Course(course_id),
    )
    .await?;

    let course = models::courses::get_course(&mut conn, course_id).await?;
    let language_group_id = course.course_language_group_id;

    let cache_key = format!(
        "{ALL_LANGUAGE_VERSIONS_ENDPOINT_PREFIX}completions-{}-{}",
        granularity, time_window
    );
    let res = cached_stats_query(
        &cache,
        &cache_key,
        language_group_id,
        None,
        CACHE_DURATION,
        || async {
            models::library::course_stats::course_completions_history_all_language_versions(
                &mut conn,
                language_group_id,
                granularity,
                time_window,
            )
            .await
        },
    )
    .await?;

    token.authorized_ok(web::Json(res))
}

/// GET `/api/v0/main-frontend/{course_id}/stats/completions-history/{granularity}/{time_window}`
///
/// Returns completion statistics for the course with specified time granularity and window.
/// - granularity: "year", "month", or "day"
/// - time_window: number of time units to look back
#[utoipa::path(
    get,
    path = "/completions-history/{granularity}/{time_window}",
    operation_id = "getCourseCompletionsHistory",
    tag = "course-stats",
    params(
        ("course_id" = Uuid, Path, description = "Course id"),
        ("granularity" = TimeGranularity, Path, description = "Time granularity"),
        ("time_window" = u16, Path, description = "Time window")
    ),
    responses((status = 200, description = "Course completions history", body = [CountResult]))
)]
#[instrument(skip_all, fields(path = ?path))]
async fn get_course_completions_history(
    pool: web::Data<PgPool>,
    user: AuthUser,
    path: web::Path<(Uuid, TimeGranularity, u16)>,
    cache: web::Data<Cache>,
) -> ControllerResult<web::Json<Vec<CountResult>>> {
    let (course_id, granularity, time_window) = path.into_inner();

    let mut conn = pool.acquire().await?;
    let token = authorize(
        &mut conn,
        Act::ViewStats,
        Some(user.id),
        Res::Course(course_id),
    )
    .await?;

    let cache_key = format!("completions-{}-{}", granularity, time_window);
    let res = cached_stats_query(
        &cache,
        &cache_key,
        course_id,
        None,
        CACHE_DURATION,
        || async {
            models::library::course_stats::course_completions_history(
                &mut conn,
                course_id,
                granularity,
                time_window,
            )
            .await
        },
    )
    .await?;

    token.authorized_ok(web::Json(res))
}

/// GET `/api/v0/main-frontend/{course_id}/stats/users-returning-exercises-history/{granularity}/{time_window}`
///
/// Returns users returning exercises statistics with specified time granularity and window.
/// - granularity: "year", "month", or "day"
/// - time_window: number of time units to look back
#[utoipa::path(
    get,
    path = "/users-returning-exercises-history/{granularity}/{time_window}",
    operation_id = "getUsersReturningExercisesHistory",
    tag = "course-stats",
    params(
        ("course_id" = Uuid, Path, description = "Course id"),
        ("granularity" = TimeGranularity, Path, description = "Time granularity"),
        ("time_window" = u16, Path, description = "Time window")
    ),
    responses((status = 200, description = "Users returning exercises history", body = [CountResult]))
)]
#[instrument(skip_all, fields(path = ?path))]
async fn get_users_returning_exercises_history(
    pool: web::Data<PgPool>,
    user: AuthUser,
    path: web::Path<(Uuid, TimeGranularity, u16)>,
    cache: web::Data<Cache>,
) -> ControllerResult<web::Json<Vec<CountResult>>> {
    let (course_id, granularity, time_window) = path.into_inner();
    let mut conn = pool.acquire().await?;
    let token = authorize(
        &mut conn,
        Act::ViewStats,
        Some(user.id),
        Res::Course(course_id),
    )
    .await?;

    let cache_key = format!("users-returning-{}-{}", granularity, time_window);
    let res = cached_stats_query(
        &cache,
        &cache_key,
        course_id,
        None,
        CACHE_DURATION,
        || async {
            models::library::course_stats::users_returning_exercises_history(
                &mut conn,
                course_id,
                granularity,
                time_window,
            )
            .await
        },
    )
    .await?;

    token.authorized_ok(web::Json(res))
}

/// GET `/api/v0/main-frontend/{course_id}/stats/first-submissions-history/{granularity}/{time_window}`
///
/// Returns first exercise submission statistics with specified time granularity and window.
/// - granularity: "year", "month", or "day"
/// - time_window: number of time units to look back
#[utoipa::path(
    get,
    path = "/first-submissions-history/{granularity}/{time_window}",
    operation_id = "getFirstExerciseSubmissionsHistory",
    tag = "course-stats",
    params(
        ("course_id" = Uuid, Path, description = "Course id"),
        ("granularity" = TimeGranularity, Path, description = "Time granularity"),
        ("time_window" = u16, Path, description = "Time window")
    ),
    responses((status = 200, description = "First exercise submissions history", body = [CountResult]))
)]
#[instrument(skip_all, fields(path = ?path))]
async fn get_first_exercise_submissions_history(
    pool: web::Data<PgPool>,
    user: AuthUser,
    path: web::Path<(Uuid, TimeGranularity, u16)>,
    cache: web::Data<Cache>,
) -> ControllerResult<web::Json<Vec<CountResult>>> {
    let (course_id, granularity, time_window) = path.into_inner();
    let mut conn = pool.acquire().await?;
    let token = authorize(
        &mut conn,
        Act::ViewStats,
        Some(user.id),
        Res::Course(course_id),
    )
    .await?;

    let cache_key = format!("first-submissions-{}-{}", granularity, time_window);
    let res = cached_stats_query(
        &cache,
        &cache_key,
        course_id,
        None,
        CACHE_DURATION,
        || async {
            models::library::course_stats::first_exercise_submissions_history(
                &mut conn,
                course_id,
                granularity,
                time_window,
            )
            .await
        },
    )
    .await?;

    token.authorized_ok(web::Json(res))
}

/// GET `/api/v0/main-frontend/{course_id}/stats/users-starting-history/{granularity}/{time_window}`
///
/// Returns unique users starting statistics with specified time granularity and window.
/// - granularity: "year", "month", or "day"
/// - time_window: number of time units to look back
#[utoipa::path(
    get,
    path = "/users-starting-history/{granularity}/{time_window}",
    operation_id = "getUniqueUsersStartingHistory",
    tag = "course-stats",
    params(
        ("course_id" = Uuid, Path, description = "Course id"),
        ("granularity" = TimeGranularity, Path, description = "Time granularity"),
        ("time_window" = u16, Path, description = "Time window")
    ),
    responses((status = 200, description = "Unique users starting history", body = [CountResult]))
)]
#[instrument(skip_all, fields(path = ?path))]
async fn get_unique_users_starting_history(
    pool: web::Data<PgPool>,
    user: AuthUser,
    path: web::Path<(Uuid, TimeGranularity, u16)>,
    cache: web::Data<Cache>,
) -> ControllerResult<web::Json<Vec<CountResult>>> {
    let (course_id, granularity, time_window) = path.into_inner();
    let mut conn = pool.acquire().await?;
    let token = authorize(
        &mut conn,
        Act::ViewStats,
        Some(user.id),
        Res::Course(course_id),
    )
    .await?;

    let cache_key = format!("users-starting-{}-{}", granularity, time_window);
    let res = cached_stats_query(
        &cache,
        &cache_key,
        course_id,
        None,
        CACHE_DURATION,
        || async {
            models::library::course_stats::unique_users_starting_history(
                &mut conn,
                course_id,
                granularity,
                time_window,
            )
            .await
        },
    )
    .await?;

    token.authorized_ok(web::Json(res))
}

/// GET `/api/v0/main-frontend/{course_id}/stats/by-instance/total-users-started-course`
#[utoipa::path(
    get,
    path = "/by-instance/total-users-started-course",
    operation_id = "getTotalUsersStartedCourseByInstance",
    tag = "course-stats",
    params(("course_id" = Uuid, Path, description = "Course id")),
    responses((status = 200, description = "Total users started course by instance", body = HashMap<Uuid, CountResult>))
)]
#[instrument(skip_all, fields(course_id = ?course_id))]
async fn get_total_users_started_course_by_instance(
    pool: web::Data<PgPool>,
    user: AuthUser,
    course_id: web::Path<Uuid>,
    cache: web::Data<Cache>,
) -> ControllerResult<web::Json<HashMap<Uuid, CountResult>>> {
    let mut conn = pool.acquire().await?;
    let token = authorize(
        &mut conn,
        Act::ViewStats,
        Some(user.id),
        Res::Course(*course_id),
    )
    .await?;

    let res = cached_stats_query(
        &cache,
        "total-users-started-course-by-instance",
        *course_id,
        None,
        CACHE_DURATION,
        || async {
            models::library::course_stats::get_total_users_started_course_by_instance(
                &mut conn, *course_id,
            )
            .await
        },
    )
    .await?;

    token.authorized_ok(web::Json(res))
}

/// GET `/api/v0/main-frontend/{course_id}/stats/by-instance/total-users-completed`
#[utoipa::path(
    get,
    path = "/by-instance/total-users-completed",
    operation_id = "getTotalUsersCompletedCourseByInstance",
    tag = "course-stats",
    params(("course_id" = Uuid, Path, description = "Course id")),
    responses((status = 200, description = "Total users completed course by instance", body = HashMap<Uuid, CountResult>))
)]
#[instrument(skip_all, fields(course_id = ?course_id))]
async fn get_total_users_completed_course_by_instance(
    pool: web::Data<PgPool>,
    user: AuthUser,
    course_id: web::Path<Uuid>,
    cache: web::Data<Cache>,
) -> ControllerResult<web::Json<HashMap<Uuid, CountResult>>> {
    let mut conn = pool.acquire().await?;
    let token = authorize(
        &mut conn,
        Act::ViewStats,
        Some(user.id),
        Res::Course(*course_id),
    )
    .await?;

    let res = cached_stats_query(
        &cache,
        "total-users-completed-by-instance",
        *course_id,
        None,
        CACHE_DURATION,
        || async {
            models::library::course_stats::get_total_users_completed_course_by_instance(
                &mut conn, *course_id,
            )
            .await
        },
    )
    .await?;

    token.authorized_ok(web::Json(res))
}

/// GET `/api/v0/main-frontend/{course_id}/stats/by-instance/total-users-returned-exercises`
#[utoipa::path(
    get,
    path = "/by-instance/total-users-returned-exercises",
    operation_id = "getTotalUsersReturnedExercisesByInstance",
    tag = "course-stats",
    params(("course_id" = Uuid, Path, description = "Course id")),
    responses((status = 200, description = "Total users returned exercises by instance", body = HashMap<Uuid, CountResult>))
)]
#[instrument(skip_all, fields(course_id = ?course_id))]
async fn get_total_users_returned_at_least_one_exercise_by_instance(
    pool: web::Data<PgPool>,
    user: AuthUser,
    course_id: web::Path<Uuid>,
    cache: web::Data<Cache>,
) -> ControllerResult<web::Json<HashMap<Uuid, CountResult>>> {
    let mut conn = pool.acquire().await?;
    let token = authorize(
        &mut conn,
        Act::ViewStats,
        Some(user.id),
        Res::Course(*course_id),
    )
    .await?;

    let res = cached_stats_query(
        &cache,
        "total-users-returned-exercises-by-instance",
        *course_id,
        None,
        CACHE_DURATION,
        || async {
            models::library::course_stats::get_total_users_returned_at_least_one_exercise_by_instance(
                &mut conn, *course_id,
            )
            .await
        },
    )
    .await?;

    token.authorized_ok(web::Json(res))
}

/// GET `/api/v0/main-frontend/{course_id}/stats/by-instance/completions-history/{granularity}/{time_window}`
///
/// Returns course completion statistics with specified time granularity and window, grouped by course instance.
/// - granularity: "year", "month", or "day"
/// - time_window: number of time units to look back
#[utoipa::path(
    get,
    path = "/by-instance/completions-history/{granularity}/{time_window}",
    operation_id = "getCourseCompletionsHistoryByInstance",
    tag = "course-stats",
    params(
        ("course_id" = Uuid, Path, description = "Course id"),
        ("granularity" = TimeGranularity, Path, description = "Time granularity"),
        ("time_window" = u16, Path, description = "Time window")
    ),
    responses((status = 200, description = "Course completions history by instance", body = HashMap<Uuid, Vec<CountResult>>))
)]
#[instrument(skip_all, fields(path = ?path))]
async fn get_course_completions_history_by_instance(
    pool: web::Data<PgPool>,
    user: AuthUser,
    path: web::Path<(Uuid, TimeGranularity, u16)>,
    cache: web::Data<Cache>,
) -> ControllerResult<web::Json<HashMap<Uuid, Vec<CountResult>>>> {
    let (course_id, granularity, time_window) = path.into_inner();
    let mut conn = pool.acquire().await?;
    let token = authorize(
        &mut conn,
        Act::ViewStats,
        Some(user.id),
        Res::Course(course_id),
    )
    .await?;

    let cache_key = format!("completions-by-instance-{}-{}", granularity, time_window);
    let res = cached_stats_query(
        &cache,
        &cache_key,
        course_id,
        None,
        CACHE_DURATION,
        || async {
            models::library::course_stats::course_completions_history_by_instance(
                &mut conn,
                course_id,
                granularity,
                time_window,
            )
            .await
        },
    )
    .await?;

    token.authorized_ok(web::Json(res))
}

/// GET `/api/v0/main-frontend/{course_id}/stats/by-instance/users-starting-history/{granularity}/{time_window}`
///
/// Returns unique users starting statistics with specified time granularity and window, grouped by course instance.
/// - granularity: "year", "month", or "day"
/// - time_window: number of time units to look back
#[utoipa::path(
    get,
    path = "/by-instance/users-starting-history/{granularity}/{time_window}",
    operation_id = "getUniqueUsersStartingHistoryByInstance",
    tag = "course-stats",
    params(
        ("course_id" = Uuid, Path, description = "Course id"),
        ("granularity" = TimeGranularity, Path, description = "Time granularity"),
        ("time_window" = u16, Path, description = "Time window")
    ),
    responses((status = 200, description = "Unique users starting history by instance", body = HashMap<Uuid, Vec<CountResult>>))
)]
#[instrument(skip_all, fields(path = ?path))]
async fn get_unique_users_starting_history_by_instance(
    pool: web::Data<PgPool>,
    user: AuthUser,
    path: web::Path<(Uuid, TimeGranularity, u16)>,
    cache: web::Data<Cache>,
) -> ControllerResult<web::Json<HashMap<Uuid, Vec<CountResult>>>> {
    let (course_id, granularity, time_window) = path.into_inner();
    let mut conn = pool.acquire().await?;
    let token = authorize(
        &mut conn,
        Act::ViewStats,
        Some(user.id),
        Res::Course(course_id),
    )
    .await?;

    let cache_key = format!("users-starting-by-instance-{}-{}", granularity, time_window);
    let res = cached_stats_query(
        &cache,
        &cache_key,
        course_id,
        None,
        CACHE_DURATION,
        || async {
            models::library::course_stats::unique_users_starting_history_by_instance(
                &mut conn,
                course_id,
                granularity,
                time_window,
            )
            .await
        },
    )
    .await?;

    token.authorized_ok(web::Json(res))
}

/// GET `/api/v0/main-frontend/{course_id}/stats/by-instance/first-submissions-history/{granularity}/{time_window}`
///
/// Returns first exercise submission statistics with specified time granularity and window, grouped by course instance.
/// - granularity: "year", "month", or "day"
/// - time_window: number of time units to look back
#[utoipa::path(
    get,
    path = "/by-instance/first-submissions-history/{granularity}/{time_window}",
    operation_id = "getFirstExerciseSubmissionsHistoryByInstance",
    tag = "course-stats",
    params(
        ("course_id" = Uuid, Path, description = "Course id"),
        ("granularity" = TimeGranularity, Path, description = "Time granularity"),
        ("time_window" = u16, Path, description = "Time window")
    ),
    responses((status = 200, description = "First exercise submissions history by instance", body = HashMap<Uuid, Vec<CountResult>>))
)]
#[instrument(skip_all, fields(path = ?path))]
async fn get_first_exercise_submissions_history_by_instance(
    pool: web::Data<PgPool>,
    user: AuthUser,
    path: web::Path<(Uuid, TimeGranularity, u16)>,
    cache: web::Data<Cache>,
) -> ControllerResult<web::Json<HashMap<Uuid, Vec<CountResult>>>> {
    let (course_id, granularity, time_window) = path.into_inner();
    let mut conn = pool.acquire().await?;
    let token = authorize(
        &mut conn,
        Act::ViewStats,
        Some(user.id),
        Res::Course(course_id),
    )
    .await?;

    let cache_key = format!(
        "first-submissions-by-instance-{}-{}",
        granularity, time_window
    );
    let res = cached_stats_query(
        &cache,
        &cache_key,
        course_id,
        None,
        CACHE_DURATION,
        || async {
            models::library::course_stats::first_exercise_submissions_history_by_instance(
                &mut conn,
                course_id,
                granularity,
                time_window,
            )
            .await
        },
    )
    .await?;

    token.authorized_ok(web::Json(res))
}

/// GET `/api/v0/main-frontend/{course_id}/stats/by-instance/users-returning-exercises-history/{granularity}/{time_window}`
///
/// Returns users returning exercises statistics with specified time granularity and window, grouped by course instance.
/// - granularity: "year", "month", or "day"
/// - time_window: number of time units to look back
#[utoipa::path(
    get,
    path = "/by-instance/users-returning-exercises-history/{granularity}/{time_window}",
    operation_id = "getUsersReturningExercisesHistoryByInstance",
    tag = "course-stats",
    params(
        ("course_id" = Uuid, Path, description = "Course id"),
        ("granularity" = TimeGranularity, Path, description = "Time granularity"),
        ("time_window" = u16, Path, description = "Time window")
    ),
    responses((status = 200, description = "Users returning exercises history by instance", body = HashMap<Uuid, Vec<CountResult>>))
)]
#[instrument(skip_all, fields(path = ?path))]
async fn get_users_returning_exercises_history_by_instance(
    pool: web::Data<PgPool>,
    user: AuthUser,
    path: web::Path<(Uuid, TimeGranularity, u16)>,
    cache: web::Data<Cache>,
) -> ControllerResult<web::Json<HashMap<Uuid, Vec<CountResult>>>> {
    let (course_id, granularity, time_window) = path.into_inner();
    let mut conn = pool.acquire().await?;
    let token = authorize(
        &mut conn,
        Act::ViewStats,
        Some(user.id),
        Res::Course(course_id),
    )
    .await?;

    let cache_key = format!(
        "users-returning-by-instance-{}-{}",
        granularity, time_window
    );
    let res = cached_stats_query(
        &cache,
        &cache_key,
        course_id,
        None,
        CACHE_DURATION,
        || async {
            models::library::course_stats::users_returning_exercises_history_by_instance(
                &mut conn,
                course_id,
                granularity,
                time_window,
            )
            .await
        },
    )
    .await?;

    token.authorized_ok(web::Json(res))
}

/// GET `/api/v0/main-frontend/{course_id}/stats/student-enrollments-by-country/{granularity}/{time_window}/{country}`
///
/// Returns student signup statistics grouped by country with the specified time granularity.
/// - granularity: "year", "month", or "day"
/// - time_window: number of time units to look back
#[utoipa::path(
    get,
    path = "/student-enrollments-by-country/{granularity}/{time_window}/{country}",
    operation_id = "getStudentEnrollmentsByCountry",
    tag = "course-stats",
    params(
        ("course_id" = Uuid, Path, description = "Course id"),
        ("granularity" = TimeGranularity, Path, description = "Time granularity"),
        ("time_window" = u16, Path, description = "Time window"),
        ("country" = String, Path, description = "Country")
    ),
    responses((status = 200, description = "Student enrollments by country", body = [CountResult]))
)]
#[instrument(skip_all, fields(path = ?path))]
async fn get_student_enrollments_by_country(
    pool: web::Data<PgPool>,
    user: AuthUser,
    path: web::Path<(Uuid, TimeGranularity, u16, String)>,
    cache: web::Data<Cache>,
) -> ControllerResult<web::Json<Vec<CountResult>>> {
    let (course_id, granularity, time_window, country) = path.into_inner();

    let mut conn = pool.acquire().await?;
    let token = authorize(
        &mut conn,
        Act::ViewStats,
        Some(user.id),
        Res::Course(course_id),
    )
    .await?;

    let cache_key = format!(
        "student-enrollments-by-country-{}-{}-{}",
        granularity, time_window, country
    );

    let res = cached_stats_query(
        &cache,
        &cache_key,
        course_id,
        None,
        CACHE_DURATION,
        || async {
            models::library::course_stats::student_enrollments_by_country(
                &mut conn,
                course_id,
                granularity,
                time_window,
                country,
            )
            .await
        },
    )
    .await?;

    token.authorized_ok(web::Json(res))
}

/// GET `/api/v0/main-frontend/{course_id}/stats/student-completions-by-country/{granularity}/{time_window}/{country}`
///
/// Returns student completion statistics grouped by country with the specified time granularity.
/// - granularity: "year", "month", or "day"
/// - time_window: number of time units to look back
#[utoipa::path(
    get,
    path = "/student-completions-by-country/{granularity}/{time_window}/{country}",
    operation_id = "getStudentCompletionsByCountry",
    tag = "course-stats",
    params(
        ("course_id" = Uuid, Path, description = "Course id"),
        ("granularity" = TimeGranularity, Path, description = "Time granularity"),
        ("time_window" = u16, Path, description = "Time window"),
        ("country" = String, Path, description = "Country")
    ),
    responses((status = 200, description = "Student completions by country", body = [CountResult]))
)]
#[instrument(skip_all, fields(path = ?path))]
async fn get_student_completions_by_country(
    pool: web::Data<PgPool>,
    user: AuthUser,
    path: web::Path<(Uuid, TimeGranularity, u16, String)>,
    cache: web::Data<Cache>,
) -> ControllerResult<web::Json<Vec<CountResult>>> {
    let (course_id, granularity, time_window, country) = path.into_inner();

    let mut conn = pool.acquire().await?;
    let token = authorize(
        &mut conn,
        Act::ViewStats,
        Some(user.id),
        Res::Course(course_id),
    )
    .await?;

    let cache_key = format!(
        "student-completions-by-country-{}-{}-{}",
        granularity, time_window, country
    );

    let res = cached_stats_query(
        &cache,
        &cache_key,
        course_id,
        None,
        CACHE_DURATION,
        || async {
            models::library::course_stats::student_completions_by_country(
                &mut conn,
                course_id,
                granularity,
                time_window,
                country,
            )
            .await
        },
    )
    .await?;

    token.authorized_ok(web::Json(res))
}

/// GET `/api/v0/main-frontend/{course_id}/stats/students-by-country-totals`
///
/// Returns all enrolled students grouped by country.
#[utoipa::path(
    get,
    path = "/students-by-country-totals",
    operation_id = "getStudentsByCountryTotals",
    tag = "course-stats",
    params(("course_id" = Uuid, Path, description = "Course id")),
    responses((status = 200, description = "Students by country totals", body = [StudentsByCountryTotalsResult]))
)]
#[instrument(skip_all, fields(path = ?path))]
async fn get_students_by_country_totals(
    pool: web::Data<PgPool>,
    user: AuthUser,
    path: web::Path<Uuid>,
    cache: web::Data<Cache>,
) -> ControllerResult<web::Json<Vec<StudentsByCountryTotalsResult>>> {
    let mut conn = pool.acquire().await?;
    let course_id = path.into_inner();

    let token = authorize(
        &mut conn,
        Act::ViewStats,
        Some(user.id),
        Res::Course(course_id),
    )
    .await?;

    let cache_key = format!("students-by-country-totals-{}", course_id);

    let res = cached_stats_query(
        &cache,
        &cache_key,
        course_id,
        None,
        CACHE_DURATION,
        || async {
            models::library::course_stats::students_by_country_totals(&mut conn, course_id).await
        },
    )
    .await?;

    token.authorized_ok(web::Json(res))
}

/// GET `/api/v0/main-frontend/{course_id}/stats/by-module/first-submissions/{granularity}/{time_window}`
///
/// Returns first exercise submission statistics with specified time granularity and window,
/// grouped by module.
/// - granularity: "year", "month", or "day"
/// - time_window: number of time units to look back
#[utoipa::path(
    get,
    path = "/by-module/first-submissions/{granularity}/{time_window}",
    operation_id = "getFirstExerciseSubmissionsByModule",
    tag = "course-stats",
    params(
        ("course_id" = Uuid, Path, description = "Course id"),
        ("granularity" = TimeGranularity, Path, description = "Time granularity"),
        ("time_window" = u16, Path, description = "Time window")
    ),
    responses((status = 200, description = "First exercise submissions by module", body = HashMap<Uuid, Vec<CountResult>>))
)]
#[instrument(skip_all, fields(path = ?path))]
async fn get_first_exercise_submissions_by_module(
    pool: web::Data<PgPool>,
    user: AuthUser,
    path: web::Path<(Uuid, TimeGranularity, u16)>,
    cache: web::Data<Cache>,
) -> ControllerResult<web::Json<HashMap<Uuid, Vec<CountResult>>>> {
    let (course_id, granularity, time_window) = path.into_inner();

    let mut conn = pool.acquire().await?;
    let token = authorize(
        &mut conn,
        Act::ViewStats,
        Some(user.id),
        Res::Course(course_id),
    )
    .await?;

    let cache_key = format!(
        "first-submissions-by-module-{}-{}",
        granularity, time_window
    );

    let res = cached_stats_query(
        &cache,
        &cache_key,
        course_id,
        None,
        CACHE_DURATION,
        || async {
            models::library::course_stats::first_exercise_submissions_by_module(
                &mut conn,
                course_id,
                granularity,
                time_window,
            )
            .await
        },
    )
    .await?;

    token.authorized_ok(web::Json(res))
}

/// GET `/api/v0/main-frontend/{course_id}/stats/completions-history/custom-time-period/{start_date}/{end_date}`
///
/// Returns completion statistics by custom time period.
/// Query parameters:
/// - start_date: YYYY-MM-DD
/// - end_date: YYYY-MM-DD
#[utoipa::path(
    get,
    path = "/completions-history/custom-time-period/{start_date}/{end_date}",
    operation_id = "getCourseCompletionsHistoryCustomTimePeriod",
    tag = "course-stats",
    params(
        ("course_id" = Uuid, Path, description = "Course id"),
        ("start_date" = String, Path, description = "Start date"),
        ("end_date" = String, Path, description = "End date")
    ),
    responses((status = 200, description = "Course completions history for custom time period", body = [CountResult]))
)]
#[instrument(skip_all, fields(path = ?path))]
async fn get_course_completions_history_by_custom_time_period(
    pool: web::Data<PgPool>,
    user: AuthUser,
    path: web::Path<(Uuid, String, String)>,
    cache: web::Data<Cache>,
) -> ControllerResult<web::Json<Vec<CountResult>>> {
    let (course_id, start_date, end_date) = path.into_inner();

    let mut conn = pool.acquire().await?;
    let token = authorize(
        &mut conn,
        Act::ViewStats,
        Some(user.id),
        Res::Course(course_id),
    )
    .await?;

    let cache_key = format!("completions-custom-{}-{}", start_date, end_date);

    let res = cached_stats_query(
        &cache,
        &cache_key,
        course_id,
        None,
        CACHE_DURATION,
        || async {
            models::library::course_stats::course_completions_history_by_custom_time_period(
                &mut conn,
                course_id,
                &start_date,
                &end_date,
            )
            .await
        },
    )
    .await?;

    token.authorized_ok(web::Json(res))
}

/// GET `/api/v0/main-frontend/{course_id}/stats/users-starting-history/custom-time-period/{start_date}/{end_date}`
///
/// Returns unique users starting statistics with specified time period.
#[utoipa::path(
    get,
    path = "/users-starting-history/custom-time-period/{start_date}/{end_date}",
    operation_id = "getUniqueUsersStartingHistoryCustomTimePeriod",
    tag = "course-stats",
    params(
        ("course_id" = Uuid, Path, description = "Course id"),
        ("start_date" = String, Path, description = "Start date"),
        ("end_date" = String, Path, description = "End date")
    ),
    responses((status = 200, description = "Unique users starting history for custom time period", body = [CountResult]))
)]
#[instrument(skip_all, fields(path = ?path))]
async fn get_unique_users_starting_history_custom_time_period(
    pool: web::Data<PgPool>,
    user: AuthUser,
    path: web::Path<(Uuid, String, String)>,
    cache: web::Data<Cache>,
) -> ControllerResult<web::Json<Vec<CountResult>>> {
    let (course_id, start_date, end_date) = path.into_inner();
    let mut conn = pool.acquire().await?;
    let token = authorize(
        &mut conn,
        Act::ViewStats,
        Some(user.id),
        Res::Course(course_id),
    )
    .await?;

    let cache_key = format!("users-starting-custom-{}-{}", start_date, end_date);
    let res = cached_stats_query(
        &cache,
        &cache_key,
        course_id,
        None,
        CACHE_DURATION,
        || async {
            models::library::course_stats::unique_users_starting_history_by_custom_time_period(
                &mut conn,
                course_id,
                &start_date,
                &end_date,
            )
            .await
        },
    )
    .await?;

    token.authorized_ok(web::Json(res))
}

/// GET `/api/v0/main-frontend/{course_id}/stats/total-users-started-course/custom-time-period/{start_date}/{end_date}`
#[utoipa::path(
    get,
    path = "/total-users-started-course/custom-time-period/{start_date}/{end_date}",
    operation_id = "getTotalUsersStartedCourseCustomTimePeriod",
    tag = "course-stats",
    params(
        ("course_id" = Uuid, Path, description = "Course id"),
        ("start_date" = String, Path, description = "Start date"),
        ("end_date" = String, Path, description = "End date")
    ),
    responses((status = 200, description = "Total users started course for custom time period", body = CountResult))
)]
#[instrument(skip_all, fields(path = ?path))]
async fn get_total_users_started_course_custom_time_period(
    pool: web::Data<PgPool>,
    user: AuthUser,
    path: web::Path<(Uuid, String, String)>,
    cache: web::Data<Cache>,
) -> ControllerResult<web::Json<CountResult>> {
    let (course_id, start_date, end_date) = path.into_inner();
    let mut conn = pool.acquire().await?;
    let token = authorize(
        &mut conn,
        Act::ViewStats,
        Some(user.id),
        Res::Course(course_id),
    )
    .await?;

    let start_dt = DateTime::parse_from_rfc3339(&(start_date.to_owned() + "T00:00:00Z"))
        .map_err(|e| {
            UtilError::new(
                UtilErrorType::Other,
                format!("Invalid start_date: {}", e),
                None,
            )
        })?
        .with_timezone(&Utc);

    let end_dt = DateTime::parse_from_rfc3339(&(end_date.to_owned() + "T23:59:59Z"))
        .map_err(|e| {
            UtilError::new(
                UtilErrorType::Other,
                format!("Invalid end_date: {}", e),
                None,
            )
        })?
        .with_timezone(&Utc);

    let cache_key = format!("total-users-started-custom-{}-{}", start_date, end_date);
    let res = cached_stats_query(
        &cache,
        &cache_key,
        course_id,
        None,
        CACHE_DURATION,
        || async {
            models::library::course_stats::get_total_users_started_course_custom_time_period(
                &mut conn, course_id, start_dt, end_dt,
            )
            .await
        },
    )
    .await?;

    token.authorized_ok(web::Json(res))
}

/// GET `/api/v0/main-frontend/{course_id}/stats/total-users-completed/custom-time-period/{start_date}/{end_date}`
#[utoipa::path(
    get,
    path = "/total-users-completed/custom-time-period/{start_date}/{end_date}",
    operation_id = "getTotalUsersCompletedCourseCustomTimePeriod",
    tag = "course-stats",
    params(
        ("course_id" = Uuid, Path, description = "Course id"),
        ("start_date" = String, Path, description = "Start date"),
        ("end_date" = String, Path, description = "End date")
    ),
    responses((status = 200, description = "Total users completed course for custom time period", body = CountResult))
)]
#[instrument(skip_all, fields(path = ?path))]
async fn get_total_users_completed_course_custom_time_period(
    pool: web::Data<PgPool>,
    user: AuthUser,
    path: web::Path<(Uuid, String, String)>,
    cache: web::Data<Cache>,
) -> ControllerResult<web::Json<CountResult>> {
    let (course_id, start_date, end_date) = path.into_inner();
    let mut conn = pool.acquire().await?;
    let token = authorize(
        &mut conn,
        Act::ViewStats,
        Some(user.id),
        Res::Course(course_id),
    )
    .await?;

    let start_dt = DateTime::parse_from_rfc3339(&(start_date.to_owned() + "T00:00:00Z"))
        .map_err(|e| {
            UtilError::new(
                UtilErrorType::Other,
                format!("Invalid start_date: {}", e),
                None,
            )
        })?
        .with_timezone(&Utc);

    let end_dt = DateTime::parse_from_rfc3339(&(end_date.to_owned() + "T23:59:59Z"))
        .map_err(|e| {
            UtilError::new(
                UtilErrorType::Other,
                format!("Invalid end_date: {}", e),
                None,
            )
        })?
        .with_timezone(&Utc);

    let cache_key = format!("total-users-completed-custom-{}-{}", start_date, end_date);
    let res = cached_stats_query(
        &cache,
        &cache_key,
        course_id,
        None,
        CACHE_DURATION,
        || async {
            models::library::course_stats::get_total_users_completed_course_custom_time_period(
                &mut conn, course_id, start_dt, end_dt,
            )
            .await
        },
    )
    .await?;

    token.authorized_ok(web::Json(res))
}

/// GET `/api/v0/main-frontend/{course_id}/stats/total-users-returned-exercises/custom-time-period/{start_date}/{end_date}`
#[utoipa::path(
    get,
    path = "/total-users-returned-exercises/custom-time-period/{start_date}/{end_date}",
    operation_id = "getTotalUsersReturnedExercisesCustomTimePeriod",
    tag = "course-stats",
    params(
        ("course_id" = Uuid, Path, description = "Course id"),
        ("start_date" = String, Path, description = "Start date"),
        ("end_date" = String, Path, description = "End date")
    ),
    responses((status = 200, description = "Total users returned exercises for custom time period", body = CountResult))
)]
#[instrument(skip_all, fields(path = ?path))]
async fn get_total_users_returned_exercises_custom_time_period(
    pool: web::Data<PgPool>,
    user: AuthUser,
    path: web::Path<(Uuid, String, String)>,
    cache: web::Data<Cache>,
) -> ControllerResult<web::Json<CountResult>> {
    let (course_id, start_date, end_date) = path.into_inner();
    let mut conn = pool.acquire().await?;
    let token = authorize(
        &mut conn,
        Act::ViewStats,
        Some(user.id),
        Res::Course(course_id),
    )
    .await?;

    let start_dt = DateTime::parse_from_rfc3339(&(start_date.to_owned() + "T00:00:00Z"))
        .map_err(|e| {
            UtilError::new(
                UtilErrorType::Other,
                format!("Invalid start_date: {}", e),
                None,
            )
        })?
        .with_timezone(&Utc);

    let end_dt = DateTime::parse_from_rfc3339(&(end_date.to_owned() + "T23:59:59Z"))
        .map_err(|e| {
            UtilError::new(
                UtilErrorType::Other,
                format!("Invalid end_date: {}", e),
                None,
            )
        })?
        .with_timezone(&Utc);

    let cache_key = format!("total-users-returned-custom-{}-{}", start_date, end_date);
    let res = cached_stats_query(
        &cache,
        &cache_key,
        course_id,
        None,
        CACHE_DURATION,
        || async {
            models::library::course_stats::get_total_users_returned_exercises_custom_time_period(
                &mut conn, course_id, start_dt, end_dt,
            )
            .await
        },
    )
    .await?;

    token.authorized_ok(web::Json(res))
}

pub fn _add_routes(cfg: &mut web::ServiceConfig) {
    cfg.route(
        "/total-users-started-course",
        web::get().to(get_total_users_started_course),
    )
    .route(
        "/total-users-completed",
        web::get().to(get_total_users_completed_course),
    )
    .route(
        "/total-users-returned-exercises",
        web::get().to(get_total_users_returned_at_least_one_exercise),
    )
    .route(
        "/by-instance/total-users-started-course",
        web::get().to(get_total_users_started_course_by_instance),
    )
    .route(
        "/by-instance/total-users-completed",
        web::get().to(get_total_users_completed_course_by_instance),
    )
    .route(
        "/by-instance/total-users-returned-exercises",
        web::get().to(get_total_users_returned_at_least_one_exercise_by_instance),
    )
    .route(
        "/first-submissions-history/{granularity}/{time_window}",
        web::get().to(get_first_exercise_submissions_history),
    )
    .route(
        "/by-instance/first-submissions-history/{granularity}/{time_window}",
        web::get().to(get_first_exercise_submissions_history_by_instance),
    )
    .route(
        "/users-returning-exercises-history/{granularity}/{time_window}",
        web::get().to(get_users_returning_exercises_history),
    )
    .route(
        "/by-instance/users-returning-exercises-history/{granularity}/{time_window}",
        web::get().to(get_users_returning_exercises_history_by_instance),
    )
    .route(
        "/completions-history/{granularity}/{time_window}",
        web::get().to(get_course_completions_history),
    )
    .route(
        "/by-instance/completions-history/{granularity}/{time_window}",
        web::get().to(get_course_completions_history_by_instance),
    )
    .route(
        "/users-starting-history/{granularity}/{time_window}",
        web::get().to(get_unique_users_starting_history),
    )
    .route(
        "/by-instance/users-starting-history/{granularity}/{time_window}",
        web::get().to(get_unique_users_starting_history_by_instance),
    )
    .route(
        "/avg-time-to-first-submission/{granularity}/{time_window}",
        web::get().to(get_avg_time_to_first_submission_history),
    )
    .route(
        "/cohort-activity/{granularity}/{history_window}/{tracking_window}",
        web::get().to(get_cohort_activity_history),
    )
    .route(
        "/all-language-versions/total-users-started",
        web::get().to(get_total_users_started_all_language_versions),
    )
    .route(
        "/all-language-versions/users-starting-history/{granularity}/{time_window}",
        web::get().to(get_unique_users_starting_history_all_language_versions),
    )
    .route(
        "/all-language-versions/completions-history/{granularity}/{time_window}",
        web::get().to(get_course_completions_history_all_language_versions),
    )
    .route(
        "/completions-history/custom-time-period/{start_date}/{end_date}",
        web::get().to(get_course_completions_history_by_custom_time_period),
    )
    .route(
        "/student-enrollments-by-country/{granularity}/{time_window}/{country}",
        web::get().to(get_student_enrollments_by_country),
    )
    .route(
        "/student-completions-by-country/{granularity}/{time_window}/{country}",
        web::get().to(get_student_completions_by_country),
    )
    .route(
        "/students-by-country-totals",
        web::get().to(get_students_by_country_totals),
    )
    .route(
        "/by-module/first-submissions/{granularity}/{time_window}",
        web::get().to(get_first_exercise_submissions_by_module),
    )
    .route(
        "/users-starting-history/custom-time-period/{start_date}/{end_date}",
        web::get().to(get_unique_users_starting_history_custom_time_period),
    )
    .route(
        "/total-users-started-course/custom-time-period/{start_date}/{end_date}",
        web::get().to(get_total_users_started_course_custom_time_period),
    )
    .route(
        "/total-users-completed/custom-time-period/{start_date}/{end_date}",
        web::get().to(get_total_users_completed_course_custom_time_period),
    )
    .route(
        "/total-users-returned-exercises/custom-time-period/{start_date}/{end_date}",
        web::get().to(get_total_users_returned_exercises_custom_time_period),
    );
}
