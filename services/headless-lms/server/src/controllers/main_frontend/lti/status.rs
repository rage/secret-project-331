//! Whether LTI is on, for the pages of main-frontend and the editor.

use utoipa::{OpenApi, ToSchema};

use crate::prelude::*;

#[derive(OpenApi)]
#[openapi(paths(get_lti_status))]
pub(crate) struct LtiStatusApiDoc;

/// Pages show nothing about LTI unless it is on.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct LtiStatus {
    pub enabled: bool,
}

/// GET `/api/v0/main-frontend/lti/status` and `/api/v0/cms/lti/status` - For everyone, guests included.
#[utoipa::path(
    get,
    path = "",
    operation_id = "getLtiStatus",
    tag = "lti",
    responses((status = 200, description = "Whether LTI is on", body = LtiStatus))
)]
#[instrument(skip_all)]
pub async fn get_lti_status(
    app_conf: web::Data<ApplicationConfiguration>,
) -> ControllerResult<web::Json<LtiStatus>> {
    skip_authorize().authorized_ok(web::Json(LtiStatus {
        enabled: app_conf.lti_configuration.enabled,
    }))
}

#[cfg(test)]
mod tests {
    use actix_web::http::StatusCode;
    use actix_web::test::TestRequest;
    use headless_lms_models::roles::{self, RoleDomain, UserRole};
    use serde_json::json;

    use super::*;
    use crate::test_helper::lti::{Browser, TestApp};
    use crate::test_helper::*;

    async fn get(browser: &Browser, path: &str) -> (StatusCode, String) {
        let uri = format!("/api/v0{path}");
        let answer = browser.send(TestRequest::get().uri(&uri)).await;
        (answer.status, answer.body)
    }

    #[actix_web::test]
    async fn off_leaves_only_the_status_to_every_role() {
        let mut conn = IsolatedConn::init().await;
        let mut tx = conn.begin().await;
        insert_data!(tx: tx; user: learner, :org, course: course);
        insert_data!(tx: tx; user: teacher);
        insert_data!(tx: tx; user: admin);
        for (user, role, domain) in [
            (teacher, UserRole::Teacher, RoleDomain::Course(course)),
            (admin, UserRole::Admin, RoleDomain::Global),
        ] {
            roles::insert(tx.as_mut(), user, role, domain)
                .await
                .unwrap();
        }
        tx.commit().await;
        let publications = format!("/main-frontend/lti/course-publications/{course}");
        let tools = format!("/cms/lti-tool-links/courses/{course}/tools");

        for enabled in [true, false] {
            let mut app_conf = init_app_conf().unwrap();
            app_conf.lti_configuration.enabled = enabled;
            app_conf.lti_configuration.tools_enabled = enabled;
            let app = TestApp::with(app_conf, connected_test_cache().await).await;
            let (learner, teacher) = (app.browser(learner).await, app.browser(teacher).await);
            let admin = app.browser(admin).await;

            for browser in [&app.guest(), &learner, &teacher, &admin] {
                for path in ["/main-frontend/lti/status", "/cms/lti/status"] {
                    let (status, body) = get(browser, path).await;
                    assert_eq!(status, StatusCode::OK, "{path}");
                    assert_eq!(body, json!({ "enabled": enabled }).to_string());
                }
            }
            let expected = if enabled {
                StatusCode::OK
            } else {
                StatusCode::NOT_FOUND
            };
            for (browser, path) in [
                (&learner, "/main-frontend/lti/user-links"),
                (&teacher, publications.as_str()),
                (&admin, "/main-frontend/lti/registrations/platforms"),
            ] {
                assert_eq!(get(browser, path).await.0, expected, "{path}");
            }
            // The editor asks for tools on every page.
            assert_eq!(get(&teacher, &tools).await.0, StatusCode::OK);
        }
    }
}
