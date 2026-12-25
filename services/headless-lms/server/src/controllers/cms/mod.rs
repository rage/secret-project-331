/*!
Handlers for HTTP requests to `/api/v0/cms`.

This documents all endpoints. Select a module below for a category.

*/

pub mod ai_suggestions;
pub mod chapters;
pub mod code_giveaways;
pub mod course_instances;
pub mod courses;
pub mod email_templates;
pub mod exams;
pub mod exercise_services;
pub mod gutenberg;
pub mod lti_tool_links;
pub mod migration;
pub mod organizations;
pub mod pages;
pub mod repository_exercises;

use actix_web::web::{self, ServiceConfig};
use utoipa::OpenApi;

use crate::controllers::main_frontend::lti::status::{LtiStatusApiDoc, get_lti_status};

#[derive(OpenApi)]
#[openapi(
    nest(
        (path = "/ai-suggestions", api = ai_suggestions::CmsAiSuggestionsApiDoc),
        (path = "/chapters", api = chapters::CmsChaptersApiDoc),
        (path = "/course-instances", api = course_instances::CmsCourseInstancesApiDoc),
        (path = "/courses", api = courses::CmsCoursesApiDoc),
        (path = "/code-giveaways", api = code_giveaways::CmsCodeGiveawaysApiDoc),
        (path = "/email-templates", api = email_templates::CmsEmailTemplatesApiDoc),
        (path = "/exams", api = exams::CmsExamsApiDoc),
        (path = "/exercise-services", api = exercise_services::CmsExerciseServicesApiDoc),
        (path = "/lti/status", api = LtiStatusApiDoc),
        (path = "/lti-tool-links", api = lti_tool_links::CmsLtiToolLinksApiDoc),
        (path = "/pages", api = pages::CmsPagesApiDoc),
        (path = "/repository-exercises", api = repository_exercises::CmsRepositoryExercisesApiDoc)
    )
)]
pub struct CmsRoutesApiDoc;

/// Add controllers from all the submodules.
pub fn _add_routes(cfg: &mut ServiceConfig) {
    cfg.service(web::scope("/pages").configure(pages::_add_routes))
        .service(web::scope("/chapters").configure(chapters::_add_routes))
        .service(web::scope("/course-instances").configure(course_instances::_add_routes))
        .service(web::scope("/email-templates").configure(email_templates::_add_routes))
        .service(web::scope("/gutenberg").configure(gutenberg::_add_routes))
        .route("/lti/status", web::get().to(get_lti_status))
        .service(web::scope("/lti-tool-links").configure(lti_tool_links::_add_routes))
        .service(web::scope("/organizations").configure(organizations::_add_routes))
        .service(web::scope("/courses").configure(courses::_add_routes))
        .service(web::scope("/exams").configure(exams::_add_routes))
        .service(web::scope("/exercise-services").configure(exercise_services::_add_routes))
        .service(web::scope("/code-giveaways").configure(code_giveaways::_add_routes))
        .service(web::scope("/repository-exercises").configure(repository_exercises::_add_routes))
        .service(web::scope("/migration").configure(migration::_add_routes))
        .service(web::scope("/ai-suggestions").configure(ai_suggestions::_add_routes));
}
