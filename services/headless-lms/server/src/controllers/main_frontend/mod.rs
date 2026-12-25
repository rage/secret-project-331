/*!
Handlers for HTTP requests to `/api/v0/main_frontend`.

This documents all endpoints. Select a module below for a category.

*/

pub mod agent_changesets;
pub mod agent_preview;
pub mod certificates;
pub mod chapters;
pub mod chatbot_embed;
pub mod chatbot_models;
pub mod chatbots;
pub mod code_giveaways;
pub mod course_auditing;
pub mod course_credit_registrations;
pub mod course_designer;
pub mod course_designer_assistant;
pub mod course_instances;
pub mod course_modules;
pub mod courses;
pub mod credit_registration_admin;
pub mod credit_registrations;
pub mod email_templates;
pub mod email_verification;
pub mod exams;
pub mod exercise_repositories;
pub mod exercise_services;
pub mod exercise_slide_submissions;
pub mod exercises;
pub mod external_courses;
pub mod feedback;
pub mod global_stats;
pub mod glossary;
pub mod lti;
pub mod moocfi_credit_registrations;
pub mod moocfi_handoffs;
pub mod oauth;
pub mod org;
pub mod organizations;
pub mod page_audio_files;
pub mod pages;
pub mod playground_examples;
pub mod playground_views;
pub mod proposed_edits;
pub mod regradings;
pub mod roles;
pub mod shared_submissions;
pub mod status;
pub mod teacher_grading_decisions;
pub mod time;
pub mod user_details;
pub mod users;

use actix_web::web::{self, ServiceConfig};
use headless_lms_base::config::ApplicationConfiguration;
use utoipa::OpenApi;

#[derive(OpenApi)]
#[openapi(
    nest(
        (path = "/agent-changesets", api = agent_changesets::MainFrontendAgentChangesetsApiDoc),
        (path = "/agent-preview", api = agent_preview::MainFrontendAgentPreviewApiDoc),
        (path = "/certificates", api = certificates::MainFrontendCertificatesApiDoc),
        (path = "/chapters", api = chapters::MainFrontendChaptersApiDoc),
        (path = "/chatbot-models", api = chatbot_models::MainFrontendChatbotModelsApiDoc),
        (path = "/chatbots", api = chatbots::MainFrontendChatbotsApiDoc),
        (path = "/code-giveaways", api = code_giveaways::MainFrontendCodeGiveawaysApiDoc),
        (path = "/course-auditing", api = course_auditing::MainFrontendCourseAuditingApiDoc),
        (path = "/course-credit-registrations", api = course_credit_registrations::MainFrontendCourseCreditRegistrationsApiDoc),
        (path = "/course-plans", api = course_designer::MainFrontendCourseDesignerApiDoc),
        (path = "/course-plans/{plan_id}/assistant", api = course_designer_assistant::MainFrontendCourseDesignerAssistantApiDoc),
        (path = "/course-plan-courses", api = course_designer::MainFrontendCoursePlanCoursesApiDoc),
        (path = "/course-instances", api = course_instances::MainFrontendCourseInstancesApiDoc),
        (path = "/course-modules", api = course_modules::MainFrontendCourseModulesApiDoc),
        (path = "/courses", api = courses::MainFrontendCoursesApiDoc),
        (path = "/credit-registration-admin", api = credit_registration_admin::MainFrontendCreditRegistrationAdminApiDoc),
        (path = "/credit-registrations", api = credit_registrations::MainFrontendCreditRegistrationsApiDoc),
        (path = "/email-templates", api = email_templates::MainFrontendEmailTemplatesApiDoc),
        (path = "/email-verification", api = email_verification::MainFrontendEmailVerificationApiDoc),
        (path = "/exams", api = exams::MainFrontendExamsApiDoc),
        (path = "/exercise-repositories", api = exercise_repositories::MainFrontendExerciseRepositoriesApiDoc),
        (path = "/exercise-services", api = exercise_services::MainFrontendExerciseServicesApiDoc),
        (path = "/exercise-slide-submissions", api = exercise_slide_submissions::MainFrontendExerciseSlideSubmissionsApiDoc),
        (path = "/exercises", api = exercises::MainFrontendExercisesApiDoc),
        (path = "/feedback", api = feedback::MainFrontendFeedbackApiDoc),
        (path = "/global-stats", api = global_stats::MainFrontendGlobalStatsApiDoc),
        (path = "/glossary", api = glossary::MainFrontendGlossaryApiDoc),
        (path = "/language-version-ai-suggestions", api = courses::language_versions::MainFrontendLanguageVersionAiSuggestionsApiDoc),
        (path = "/lti", api = lti::MainFrontendLtiApiDoc),
        (path = "/moocfi-credit-registrations", api = moocfi_credit_registrations::MainFrontendMoocfiCreditRegistrationsApiDoc),
        (path = "/moocfi-handoffs", api = moocfi_handoffs::MainFrontendMoocfiHandoffsApiDoc),
        (path = "/oauth", api = oauth::MainFrontendOauthApiDoc),
        (path = "/org", api = org::MainFrontendOrgApiDoc),
        (path = "/organizations", api = organizations::MainFrontendOrganizationsApiDoc),
        (path = "/page_audio", api = page_audio_files::MainFrontendPageAudioApiDoc),
        (path = "/pages", api = pages::MainFrontendPagesApiDoc),
        (path = "/playground_examples", api = playground_examples::MainFrontendPlaygroundExamplesApiDoc),
        (path = "/playground-views", api = playground_views::MainFrontendPlaygroundViewsApiDoc),
        (path = "/proposed-edits", api = proposed_edits::MainFrontendProposedEditsApiDoc),
        (path = "/regradings", api = regradings::MainFrontendRegradingsApiDoc),
        (path = "/roles", api = roles::MainFrontendRolesApiDoc),
        (path = "/shared-submissions", api = shared_submissions::MainFrontendSharedSubmissionsApiDoc),
        (path = "/status", api = status::MainFrontendStatusApiDoc),
        (path = "/teacher-grading-decisions", api = teacher_grading_decisions::MainFrontendTeacherGradingDecisionsApiDoc),
        (path = "/time", api = time::MainFrontendTimeApiDoc),
        (path = "/user-details", api = user_details::MainFrontendUserDetailsApiDoc),
        (path = "/users", api = users::MainFrontendUsersApiDoc),
        (path = "/chatbot-embed", api = chatbot_embed::MainFrontendChatbotEmbedApiDoc),
        (path = "/external-courses", api = external_courses::MainFrontendExternalCoursesApiDoc)
    )
)]
pub struct MainFrontendRoutesApiDoc;

/// Add controllers from all the submodules.
pub fn _add_routes(cfg: &mut ServiceConfig, app_conf: &ApplicationConfiguration) {
    cfg.service(web::scope("/agent-changesets").configure(agent_changesets::_add_routes))
        .service(web::scope("/agent-preview").configure(agent_preview::_add_routes))
        .service(web::scope("/chapters").configure(chapters::_add_routes))
        .service(web::scope("/course-auditing").configure(course_auditing::_add_routes))
        .service(
            web::scope("/course-credit-registrations")
                .configure(course_credit_registrations::_add_routes),
        )
        .service(web::scope("/course-instances").configure(course_instances::_add_routes))
        // Before /course-plans, whose scope would otherwise claim these paths.
        .service(
            web::scope("/course-plans/{plan_id}/assistant")
                .configure(course_designer_assistant::_add_routes),
        )
        .service(web::scope("/course-plans").configure(course_designer::_add_routes))
        .service(
            web::scope("/course-plan-courses")
                .configure(course_designer::_add_course_creation_routes),
        )
        .service(web::scope("/course-modules").configure(course_modules::_add_routes))
        .service(web::scope("/courses").configure(courses::_add_routes))
        .service(
            web::scope("/credit-registration-admin")
                .configure(credit_registration_admin::_add_routes),
        )
        .service(web::scope("/credit-registrations").configure(credit_registrations::_add_routes))
        .service(web::scope("/email-templates").configure(email_templates::_add_routes))
        .service(web::scope("/email-verification").configure(email_verification::_add_routes))
        .service(web::scope("/exercises").configure(exercises::_add_routes))
        .service(web::scope("/feedback").configure(feedback::_add_routes))
        .service(web::scope("/org").configure(org::_add_routes))
        .service(web::scope("/organizations").configure(organizations::_add_routes))
        .service(web::scope("/pages").configure(pages::_add_routes))
        .service(
            web::scope("/exercise-slide-submissions")
                .configure(exercise_slide_submissions::_add_routes),
        )
        .service(web::scope("/proposed-edits").configure(proposed_edits::_add_routes))
        .service(web::scope("/exercise-services").configure(exercise_services::_add_routes))
        .service(web::scope("/playground_examples").configure(playground_examples::_add_routes))
        .service(web::scope("/users").configure(users::_add_routes))
        .service(web::scope("/exams").configure(exams::_add_routes))
        .service(web::scope("/glossary").configure(glossary::_add_routes))
        .service(
            web::scope("/language-version-ai-suggestions")
                .configure(courses::language_versions::_add_ai_suggestion_routes),
        )
        .service(web::scope("/lti").configure(|cfg| {
            lti::_add_routes(cfg, app_conf.lti_configuration.enabled);
        }))
        .service(web::scope("/roles").configure(roles::_add_routes))
        .service(web::scope("/exercise-repositories").configure(exercise_repositories::_add_routes))
        .service(web::scope("/regradings").configure(regradings::_add_routes))
        .service(web::scope("/playground-views").configure(playground_views::_add_routes))
        .service(web::scope("/page_audio").configure(page_audio_files::_add_routes))
        .service(web::scope("/user-details").configure(user_details::_add_routes))
        .service(web::scope("/certificates").configure(certificates::_add_routes))
        .service(web::scope("/global-stats").configure(global_stats::_add_routes))
        .service(
            web::scope("/teacher-grading-decisions")
                .configure(teacher_grading_decisions::_add_routes),
        )
        .service(web::scope("/code-giveaways").configure(code_giveaways::_add_routes))
        .service(web::scope("/oauth").configure(oauth::_add_routes))
        .service(web::scope("/chatbots").configure(chatbots::_add_routes))
        .service(web::scope("/chatbot-models").configure(chatbot_models::_add_routes))
        .service(web::scope("/time").configure(time::_add_routes))
        .service(web::scope("/shared-submissions").configure(shared_submissions::_add_routes))
        .service(web::scope("/status").configure(status::_add_routes))
        .service(web::scope("/chatbot-embed").configure(chatbot_embed::_add_routes))
        .service(
            web::scope("/moocfi-credit-registrations")
                .configure(moocfi_credit_registrations::_add_routes),
        )
        .service(web::scope("/moocfi-handoffs").configure(moocfi_handoffs::_add_routes))
        .service(web::scope("/external-courses").configure(external_courses::_add_routes));
}
