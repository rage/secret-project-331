/*!
Handlers for HTTP requests to `/api/v0/main-frontend/lti/launches`.

The launch log, for global admins.
*/

use headless_lms_models::lti::lti_launches::{
    self, LtiLaunchFilters, LtiLaunchOutcome, LtiLaunchPageRow,
};
use utoipa::OpenApi;

use super::registrations::authorize_admin;
use crate::controllers::helpers::pagination::{Page, parse_pagination};
use crate::prelude::*;

const DEFAULT_LIMIT: u32 = 50;

#[derive(OpenApi)]
#[openapi(paths(list_lti_launches))]
pub(crate) struct MainFrontendLtiLaunchesApiDoc;

/// The filters and the page of the launch log. An absent filter leaves out nothing.
#[derive(Debug, Deserialize)]
pub struct ListLtiLaunchesQuery {
    page: Option<u32>,
    limit: Option<u32>,
    reference_id: Option<Uuid>,
    registration_id: Option<Uuid>,
    outcome: Option<LtiLaunchOutcome>,
    user_id: Option<Uuid>,
    created_before: Option<DateTime<Utc>>,
}

/**
GET `/api/v0/main-frontend/lti/launches` - A page of the launch log, newest first.
*/
#[instrument(skip_all)]
#[utoipa::path(
    get,
    path = "",
    operation_id = "listLtiLaunches",
    tag = "lti-diagnostics",
    params(
        ("page" = Option<u32>, Query, description = "Page number, from 1"),
        ("limit" = Option<u32>, Query, description = "Rows per page"),
        ("reference_id" = Option<Uuid>, Query, description = "The id on the learner's error page"),
        ("registration_id" = Option<Uuid>, Query, description = "A platform or tool registration"),
        ("outcome" = Option<LtiLaunchOutcome>, Query, description = "Succeeded or rejected"),
        ("user_id" = Option<Uuid>, Query, description = "The account here"),
        ("created_before" = Option<DateTime<Utc>>, Query, description = "Attempted at or before")
    ),
    responses((status = 200, description = "A page of the launch log", body = Page<LtiLaunchPageRow>))
)]
pub async fn list_lti_launches(
    user: AuthUser,
    pool: web::Data<PgPool>,
    query: web::Query<ListLtiLaunchesQuery>,
) -> ControllerResult<web::Json<Page<LtiLaunchPageRow>>> {
    let mut conn = pool.acquire().await?;
    let token = authorize_admin(&mut conn, &user).await?;
    let pagination = parse_pagination(query.page, query.limit, DEFAULT_LIMIT)?;
    let filters = LtiLaunchFilters {
        id: query.reference_id,
        registration_id: query.registration_id,
        outcome: query.outcome,
        user_id: query.user_id,
        created_before: query.created_before,
    };
    let rows = lti_launches::get_page(&mut conn, &filters, pagination.limit(), pagination.offset())
        .await?;
    let total_count = rows.first().map_or(0, |row| row.total_count);
    token.authorized_ok(web::Json(Page::new(pagination, rows, total_count)))
}

/**
Add a route for each controller in this module.

The name starts with an underline in order to appear before other functions in the module documentation.

We add the routes by calling the route method instead of using the route annotations because this method preserves the function signatures for documentation.
*/
pub fn _add_routes(cfg: &mut ServiceConfig) {
    cfg.route("", web::get().to(list_lti_launches));
}

#[cfg(test)]
mod tests {
    use actix_web::http::{Method, StatusCode};
    use actix_web::test::TestRequest;
    use headless_lms_lti::LtiErrorCode;
    use headless_lms_lti::audit::LaunchLog;
    use headless_lms_models::lti::LtiRole;
    use headless_lms_models::roles::{self, RoleDomain, UserRole};
    use headless_lms_models::test_helper::{
        insert_lti_platform_registration, insert_lti_test_exam,
    };

    use super::*;
    use crate::test_helper::lti::{Answer, Browser, TestApp};
    use crate::test_helper::*;

    async fn send(browser: &Browser, method: Method, path: &str) -> Answer {
        let uri = format!("/api/v0/main-frontend/lti{path}");
        let request = TestRequest::with_uri(&uri).method(method);
        browser.send(request).await
    }

    #[actix_web::test]
    async fn only_global_admins_see_the_logs() {
        let mut conn = IsolatedConn::init().await;
        let mut tx = conn.begin().await;
        insert_data!(tx: tx; user: teacher, :org, course: course);
        insert_data!(tx: tx; user: admin);
        let exam = insert_lti_test_exam(tx.as_mut(), org).await;
        for (user, role, domain) in [
            (teacher, UserRole::Teacher, RoleDomain::Course(course)),
            (teacher, UserRole::Teacher, RoleDomain::Exam(exam)),
            (admin, UserRole::Admin, RoleDomain::Global),
        ] {
            roles::insert(tx.as_mut(), user, role, domain)
                .await
                .unwrap();
        }
        let platform = insert_lti_platform_registration(tx.as_mut()).await.id;
        let log = LaunchLog {
            registration_id: Some(platform),
            ..LaunchLog::new(LtiRole::Tool)
        };
        let refusal = LtiErrorCode::TargetNotPublished.because("for admins");
        let launch = log.record_refused(tx.as_mut(), &refusal).await.unwrap();
        tx.commit().await;

        let app = TestApp::new().await;
        let (admin, teacher) = (app.browser(admin).await, app.browser(teacher).await);
        let launches = format!("/launches?reference_id={launch}");
        let calls = format!("/service-calls?registration_id={platform}&only_failed=true");
        let unknown = Uuid::new_v4();
        let check = format!("/service-calls/registrations/{unknown}/check-connection");
        for (method, path) in [
            (Method::GET, launches.as_str()),
            (Method::GET, &calls),
            (Method::POST, &check),
        ] {
            let answer = send(&teacher, method, path).await;
            assert_eq!(answer.status, StatusCode::FORBIDDEN, "{path}");
        }
        let page: serde_json::Value = send(&admin, Method::GET, &launches).await.json();
        assert_eq!(page["total_count"], 1);
        assert_eq!(page["data"][0]["error_code"], "target_not_published");
        assert_eq!(page["data"][0]["error_detail"], "for admins");
        let page: serde_json::Value = send(&admin, Method::GET, &calls).await.json();
        assert_eq!(page["total_count"], 0);
        let answer = send(&admin, Method::POST, &check).await;
        assert_eq!(answer.status, StatusCode::NOT_FOUND);
    }
}
