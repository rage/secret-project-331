/*!
Handlers for HTTP requests to `/api/v0/main-frontend/lti`: what this app's own pages call.

The protocol endpoints that other systems call are in [`crate::controllers::lti`].
*/

pub mod course_publications;
pub mod exam_publications;
pub mod launches;
pub mod line_items;
pub mod picker;
pub mod registrations;
pub mod score_deliveries;
pub mod service_calls;
pub mod status;
pub mod tool_links;
pub mod user_links;

use actix_web::web::{self, ServiceConfig};
use utoipa::OpenApi;

#[derive(OpenApi)]
#[openapi(
    nest(
        (path = "/course-publications", api = course_publications::MainFrontendLtiCoursePublicationsApiDoc),
        (path = "/exam-publications", api = exam_publications::MainFrontendLtiExamPublicationsApiDoc),
        (path = "/launches", api = launches::MainFrontendLtiLaunchesApiDoc),
        (path = "/line-items", api = line_items::MainFrontendLtiLineItemsApiDoc),
        (path = "/picker", api = picker::MainFrontendLtiPickerApiDoc),
        (path = "/registrations", api = registrations::MainFrontendLtiRegistrationsApiDoc),
        (path = "/score-deliveries", api = score_deliveries::MainFrontendLtiScoreDeliveriesApiDoc),
        (path = "/service-calls", api = service_calls::MainFrontendLtiServiceCallsApiDoc),
        (path = "/status", api = status::LtiStatusApiDoc),
        (path = "/tool-links", api = tool_links::MainFrontendLtiToolLinksApiDoc),
        (path = "/user-links", api = user_links::MainFrontendLtiUserLinksApiDoc)
    )
)]
pub(crate) struct MainFrontendLtiApiDoc;

/// While LTI is off, only its status is mounted.
pub fn _add_routes(cfg: &mut ServiceConfig, is_enabled: bool) {
    cfg.route("/status", web::get().to(status::get_lti_status));
    if !is_enabled {
        return;
    }
    cfg.service(web::scope("/course-publications").configure(course_publications::_add_routes))
        .service(web::scope("/exam-publications").configure(exam_publications::_add_routes))
        .service(web::scope("/launches").configure(launches::_add_routes))
        .service(web::scope("/line-items").configure(line_items::_add_routes))
        .service(web::scope("/picker").configure(picker::_add_routes))
        .service(web::scope("/registrations").configure(registrations::_add_routes))
        .service(web::scope("/score-deliveries").configure(score_deliveries::_add_routes))
        .service(web::scope("/service-calls").configure(service_calls::_add_routes))
        .service(web::scope("/tool-links").configure(tool_links::_add_routes))
        .service(web::scope("/user-links").configure(user_links::_add_routes));
}
