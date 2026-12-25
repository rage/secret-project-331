/*!
Handlers for HTTP requests to `/api/v0/main-frontend/lti/line-items`.

The line items of a course, and the tools' scores that gave no points or took them away.
*/

use headless_lms_models::lti::lti_tool_score_log_entries::{
    self, LtiCourseLineItem, LtiToolScoreLogRow,
};
use utoipa::{OpenApi, ToSchema};

use crate::controllers::helpers::pagination::{Page, parse_pagination};
use crate::domain::error::missing_controller_error;
use crate::prelude::*;

const DEFAULT_LIMIT: u32 = 50;

/// The page of a list.
#[derive(Debug, Deserialize)]
pub struct PageQuery {
    page: Option<u32>,
    limit: Option<u32>,
}

#[derive(OpenApi)]
#[openapi(paths(list_lti_course_line_items, list_lti_line_item_score_log))]
pub(crate) struct MainFrontendLtiLineItemsApiDoc;

/// The learner a tool sent a score for, as staff may see them.
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct LtiScoreLogLearner {
    pub user_id: Uuid,
    pub first_name: Option<String>,
    pub last_name: Option<String>,
    pub email: Option<String>,
}

/// Scores of one learner that ended the same way.
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct LtiScoreLogEntry {
    pub id: Uuid,
    /// `None` for a user who is unknown, or neither takes the course nor has opened the tool from it.
    pub learner: Option<LtiScoreLogLearner>,
    /// What became of the scores, such as `deadline_passed`. New ones can appear.
    pub outcome: String,
    /// The latest of the scores, as the tool sent it.
    pub score_given: Option<f64>,
    pub score_maximum: Option<f64>,
    pub times_received: i32,
    pub first_received_at: DateTime<Utc>,
    pub last_received_at: DateTime<Utc>,
}

impl From<LtiToolScoreLogRow> for LtiScoreLogEntry {
    fn from(row: LtiToolScoreLogRow) -> Self {
        Self {
            id: row.id,
            learner: row.user_id.map(|user_id| LtiScoreLogLearner {
                user_id,
                first_name: row.first_name,
                last_name: row.last_name,
                email: row.email,
            }),
            outcome: row.outcome,
            score_given: row.score_given,
            score_maximum: row.score_maximum,
            times_received: row.times_received,
            first_received_at: row.first_received_at,
            last_received_at: row.last_received_at,
        }
    }
}

/**
GET `/api/v0/main-frontend/lti/line-items/courses/{course_id}` - The course's line items.
*/
#[instrument(skip_all, fields(course_id = %*course_id))]
#[utoipa::path(
    get,
    path = "/courses/{course_id}",
    operation_id = "listLtiCourseLineItems",
    tag = "lti",
    params(("course_id" = Uuid, Path, description = "Course id")),
    responses((status = 200, description = "The course's line items", body = Vec<LtiCourseLineItem>))
)]
pub async fn list_lti_course_line_items(
    user: AuthUser,
    pool: web::Data<PgPool>,
    course_id: web::Path<Uuid>,
) -> ControllerResult<web::Json<Vec<LtiCourseLineItem>>> {
    let mut conn = pool.acquire().await?;
    let course = Res::Course(*course_id);
    let token = authorize(
        &mut conn,
        Act::ViewUserProgressOrDetails,
        Some(user.id),
        course,
    )
    .await?;
    let line_items =
        lti_tool_score_log_entries::get_course_line_items(&mut conn, *course_id).await?;
    token.authorized_ok(web::Json(line_items))
}

/**
GET `/api/v0/main-frontend/lti/line-items/courses/{course_id}/{line_item_id}/score-log` - A page of
the line item's scores that gave no points or took them away, the latest first.
*/
#[instrument(skip_all, fields(path = ?path))]
#[utoipa::path(
    get,
    path = "/courses/{course_id}/{line_item_id}/score-log",
    operation_id = "listLtiLineItemScoreLog",
    tag = "lti",
    params(
        ("course_id" = Uuid, Path, description = "Course id"),
        ("line_item_id" = Uuid, Path, description = "Line item id"),
        ("page" = Option<u32>, Query, description = "Page number, from 1"),
        ("limit" = Option<u32>, Query, description = "Rows per page")
    ),
    responses(
        (status = 200, description = "A page of the log", body = Page<LtiScoreLogEntry>),
        (status = 404, description = "The course has no such line item")
    )
)]
pub async fn list_lti_line_item_score_log(
    user: AuthUser,
    pool: web::Data<PgPool>,
    path: web::Path<(Uuid, Uuid)>,
    query: web::Query<PageQuery>,
) -> ControllerResult<web::Json<Page<LtiScoreLogEntry>>> {
    let (course_id, line_item_id) = path.into_inner();
    let mut conn = pool.acquire().await?;
    let course = Res::Course(course_id);
    let token = authorize(
        &mut conn,
        Act::ViewUserProgressOrDetails,
        Some(user.id),
        course,
    )
    .await?;
    let pagination = parse_pagination(query.page, query.limit, DEFAULT_LIMIT)?;
    let rows = lti_tool_score_log_entries::get_page(
        &mut conn,
        course_id,
        line_item_id,
        pagination.limit(),
        pagination.offset(),
    )
    .await?
    .ok_or_else(missing_controller_error(
        ControllerErrorType::NotFound,
        "Line item not found",
    ))?;
    let total_count = rows.first().map_or(0, |row| row.total_count);
    let entries = rows.into_iter().map(Into::into).collect();
    token.authorized_ok(web::Json(Page::new(pagination, entries, total_count)))
}

/**
Add a route for each controller in this module.

The name starts with an underline in order to appear before other functions in the module documentation.

We add the routes by calling the route method instead of using the route annotations because this method preserves the function signatures for documentation.
*/
pub fn _add_routes(cfg: &mut ServiceConfig) {
    cfg.route(
        "/courses/{course_id}",
        web::get().to(list_lti_course_line_items),
    )
    .route(
        "/courses/{course_id}/{line_item_id}/score-log",
        web::get().to(list_lti_line_item_score_log),
    );
}

#[cfg(test)]
mod tests {
    use actix_session::{Session, SessionMiddleware, storage::CookieSessionStore};
    use actix_web::cookie::Key;
    use actix_web::http::StatusCode;
    use actix_web::{App, test};
    use chrono::Duration;
    use models::lti::lti_tool_score_log_entries::NewLtiToolScoreLogEntry;
    use models::roles::{self, RoleDomain, UserRole};
    use models::test_helper::{insert_lti_tool_exercise_link, insert_lti_tool_registration};
    use serde_json::Value;

    use super::*;
    use crate::programs::seed::seed_helpers::enroll;
    use crate::test_helper::*;

    async fn test_login(user_id: web::Path<Uuid>, session: Session) -> HttpResponse {
        let now = Utc::now();
        let user = models::users::User {
            id: *user_id,
            created_at: now,
            updated_at: now,
            deleted_at: None,
            upstream_id: None,
            email_domain: None,
        };
        crate::domain::authentication::remember(&session, user).unwrap();
        HttpResponse::Ok().finish()
    }

    /// Answers `uri` for the user.
    async fn get(user_id: Uuid, uri: &str) -> (StatusCode, Value) {
        let pool = PgPool::connect(&isolated_database_url().await)
            .await
            .unwrap();
        let key = Key::from(&[7; 64]);
        let session = SessionMiddleware::builder(CookieSessionStore::default(), key)
            .cookie_secure(false)
            .build();
        let app = test::init_service(
            App::new()
                .app_data(web::Data::new(pool))
                .route("/test-login/{user_id}", web::post().to(test_login))
                .service(web::scope("/line-items").configure(_add_routes))
                .wrap(session),
        )
        .await;
        let login = test::TestRequest::post().uri(&format!("/test-login/{user_id}"));
        let response = test::call_service(&app, login.to_request()).await;
        let cookie = response.response().cookies().next().unwrap().into_owned();
        let request = test::TestRequest::get().uri(uri).cookie(cookie);
        let response = test::call_service(&app, request.to_request()).await;
        let status = response.status();
        let body = test::read_body(response).await;
        (status, serde_json::from_slice(&body).unwrap_or_default())
    }

    #[actix_web::test]
    async fn staff_page_through_the_log_of_their_own_course() {
        let mut conn = IsolatedConn::init().await;
        let mut tx = conn.begin().await;
        insert_data!(tx: tx; user: learner, org: org, course: course, instance: instance, course_module: _module, chapter: _chapter, page: _page, exercise: exercise);
        insert_data!(tx: tx, user: learner, org: org; course: other_course);
        insert_data!(tx: tx; user: assistant);
        insert_data!(tx: tx; user: other_teacher);
        for (user, role, course) in [
            (assistant, UserRole::Assistant, course),
            (other_teacher, UserRole::Teacher, other_course),
        ] {
            roles::insert(tx.as_mut(), user, role, RoleDomain::Course(course))
                .await
                .unwrap();
        }
        enroll(tx.as_mut(), learner, course, instance.id)
            .await
            .unwrap();
        let tool = insert_lti_tool_registration(tx.as_mut()).await.id;
        let mut line_items = Vec::new();
        for (course, exercise) in [(course, Some(exercise)), (other_course, None)] {
            let link = insert_lti_tool_exercise_link(tx.as_mut(), tool, course, exercise)
                .await
                .id;
            line_items.push(link);
        }
        let [line_item, other_line_item] = line_items[..] else {
            unreachable!()
        };
        let start = Utc::now();
        for (minutes, outcome) in [(0, "deadline_passed"), (1, "locked"), (2, "locked")] {
            let entry = NewLtiToolScoreLogEntry {
                lti_tool_resource_link_id: line_item,
                user_id: Some(learner),
                outcome,
                tool_timestamp: start,
                score_given: Some(7.5),
                score_maximum: Some(10.0),
                received_at: start + Duration::minutes(minutes),
            };
            lti_tool_score_log_entries::record(tx.as_mut(), entry)
                .await
                .unwrap();
        }
        tx.commit().await;

        let list = format!("/line-items/courses/{course}");
        let (status, body) = get(assistant, &list).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(body.as_array().unwrap().len(), 1);
        assert_eq!(body[0]["id"], line_item.to_string());
        assert_eq!(body[0]["log_entry_count"], 2);

        let log = format!("{list}/{line_item}/score-log");
        for (page, outcome, times) in [(1, "locked", 2), (2, "deadline_passed", 1)] {
            let (status, body) = get(assistant, &format!("{log}?page={page}&limit=1")).await;
            assert_eq!(status, StatusCode::OK, "{body}");
            assert_eq!(body["total_count"], 2);
            assert_eq!(body["total_pages"], 2);
            let entries = body["data"].as_array().unwrap();
            assert_eq!(entries.len(), 1);
            assert_eq!(entries[0]["outcome"], outcome);
            assert_eq!(entries[0]["times_received"], times);
            assert_eq!(entries[0]["score_given"], 7.5);
            assert_eq!(entries[0]["learner"]["user_id"], learner.to_string());
        }
        let (status, _) = get(assistant, &format!("{log}?page=0")).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

        // Another course's line item is not found, also for someone with rights on that course.
        let elsewhere = format!("{list}/{other_line_item}/score-log");
        let (status, _) = get(assistant, &elsewhere).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        let through_own_course =
            format!("/line-items/courses/{other_course}/{line_item}/score-log");
        let (status, _) = get(other_teacher, &through_own_course).await;
        assert_eq!(status, StatusCode::NOT_FOUND);

        for user in [learner, other_teacher] {
            for uri in [&list, &log] {
                let (status, _) = get(user, uri).await;
                assert_eq!(status, StatusCode::FORBIDDEN, "{uri}");
            }
        }
    }
}
