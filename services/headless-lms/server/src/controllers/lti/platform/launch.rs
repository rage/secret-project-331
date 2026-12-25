//! Login initiation: starts a launch of a tool.
//!
//! Registers `/launch/...` and `/tools/...`.

use headless_lms_lti::LtiErrorCode;
use headless_lms_lti::audit::RefusedLaunch;
use headless_lms_lti::platform::deep_link::ContentRequest;
use headless_lms_lti::platform::launch::{self, LaunchPurpose, LaunchStep};
use headless_lms_lti::platform::{notice, urls};
use headless_lms_lti::state::LtiStateStore;
use models::lti::lti_tool_resource_links::LtiToolPlacement;
use once_cell::sync::Lazy;
use secrecy::SecretString;

use crate::controllers::lti::html;
use crate::controllers::lti::page_texts::PageTexts;
use crate::controllers::lti::refusal_quota::too_many_requests;
use crate::controllers::main_frontend::lti::registrations::authorize_admin;
use crate::domain::rate_limit_middleware_builder::{EndpointLimiters, RateLimitConfig};
use crate::domain::request_origin::is_same_origin;
use crate::prelude::*;

/// Per user, because every refused launch adds a row to the launch log.
static LAUNCH_LIMITS: Lazy<EndpointLimiters> = Lazy::new(|| {
    EndpointLimiters::from_config(&RateLimitConfig {
        per_minute: Some(30),
        per_hour: Some(300),
        ..Default::default()
    })
});

/**
GET `/api/v0/lti/platform/launch/test/{tool_registration_id}` - Opens an active tool the way a
learner would, outside any course. For global admins, opened in a new window.
*/
#[instrument(skip(request, pool, store, app_conf))]
async fn test_launch(
    request: HttpRequest,
    tool_registration_id: web::Path<Uuid>,
    user: AuthUser,
    pool: web::Data<PgPool>,
    store: web::Data<LtiStateStore>,
    app_conf: web::Data<ApplicationConfiguration>,
) -> ControllerResult<HttpResponse> {
    let mut conn = pool.acquire().await?;
    let token = authorize_admin(&mut conn, &user).await?;
    let purpose = LaunchPurpose::Test {
        tool_registration_id: *tool_registration_id,
    };
    token.authorized_ok(
        login_form(
            PageTexts::of(&request),
            &mut conn,
            &store,
            &app_conf,
            user.id,
            purpose,
        )
        .await,
    )
}

#[derive(Debug, Deserialize)]
pub(super) struct LinkLaunchQuery {
    /// The page the user opens the tool from.
    pub(super) page_id: Uuid,
}

/**
GET `/api/v0/lti/platform/launch/link/{link_id}?page_id=...` - Opens a tool placed on a course page,
in a frame on that page or in a window of its own. For signed-in users who can see the page.
*/
#[instrument(skip(request, user, pool, store, app_conf))]
async fn link_launch(
    request: HttpRequest,
    link_id: web::Path<Uuid>,
    query: web::Query<LinkLaunchQuery>,
    user: Option<AuthUser>,
    pool: web::Data<PgPool>,
    store: web::Data<LtiStateStore>,
    app_conf: web::Data<ApplicationConfiguration>,
) -> ControllerResult<HttpResponse> {
    // `launch::begin` checks that the user can see the link.
    let token = skip_authorize();
    let purpose = LaunchPurpose::ResourceLink {
        tool_resource_link_id: *link_id,
        page_id: query.page_id,
    };
    token.authorized_ok(
        limited_launch(
            PageTexts::of(&request),
            &pool,
            &store,
            &app_conf,
            user,
            purpose,
        )
        .await?,
    )
}

/**
GET `/api/v0/lti/platform/launch/exercise/{exercise_id}` - Opens the tool of an exercise. For
signed-in users who take the course and can see the exercise.
*/
#[instrument(skip(request, user, pool, store, app_conf))]
async fn exercise_launch(
    request: HttpRequest,
    exercise_id: web::Path<Uuid>,
    user: Option<AuthUser>,
    pool: web::Data<PgPool>,
    store: web::Data<LtiStateStore>,
    app_conf: web::Data<ApplicationConfiguration>,
) -> ControllerResult<HttpResponse> {
    // `launch::begin` checks that the user can see the exercise.
    let token = skip_authorize();
    let purpose = LaunchPurpose::Exercise {
        exercise_id: *exercise_id,
    };
    token.authorized_ok(
        limited_launch(
            PageTexts::of(&request),
            &pool,
            &store,
            &app_conf,
            user,
            purpose,
        )
        .await?,
    )
}

/// Starts a launch for a signed-in user who has not started too many.
pub(super) async fn limited_launch(
    texts: &PageTexts,
    pool: &PgPool,
    store: &LtiStateStore,
    app_conf: &ApplicationConfiguration,
    user: Option<AuthUser>,
    purpose: LaunchPurpose,
) -> Result<HttpResponse, ControllerError> {
    let Some(user) = user else {
        return Ok(html::error_page(texts, LtiErrorCode::NotSignedIn, None));
    };
    if let Err(retry_after) = LAUNCH_LIMITS.check_key(user.id.to_string()) {
        return Ok(too_many_requests(
            texts,
            LtiErrorCode::TooManyRequests,
            retry_after,
        ));
    }
    let mut conn = pool.acquire().await?;
    Ok(login_form(texts, &mut conn, store, app_conf, user.id, purpose).await)
}

#[derive(Debug, Deserialize)]
struct ContentRequestQuery {
    course_id: Uuid,
    /// What the returned links are for.
    placement: LtiToolPlacement,
    /// Whether the tool may return more than one link.
    accept_multiple: bool,
    /// An existing link to point at what the teacher picks.
    link_id: Option<Uuid>,
}

/**
GET `/api/v0/lti/platform/launch/deep-link/{tool_registration_id}?course_id=...` - Opens the tool's
content picker in a frame in the editor. For those who can edit the course. What the teacher picks
arrives at `/deep-link/return`.
*/
#[instrument(skip(request, user, pool, store, app_conf))]
async fn deep_link_launch(
    request: HttpRequest,
    tool_registration_id: web::Path<Uuid>,
    query: web::Query<ContentRequestQuery>,
    user: Option<AuthUser>,
    pool: web::Data<PgPool>,
    store: web::Data<LtiStateStore>,
    app_conf: web::Data<ApplicationConfiguration>,
) -> ControllerResult<HttpResponse> {
    // `launch::begin` checks that the user can edit the course.
    let token = skip_authorize();
    let purpose = LaunchPurpose::DeepLinking(ContentRequest {
        tool_registration_id: *tool_registration_id,
        course_id: query.course_id,
        placement: query.placement,
        accept_multiple: query.accept_multiple && query.link_id.is_none(),
        link_id: query.link_id,
    });
    token.authorized_ok(
        limited_launch(
            PageTexts::of(&request),
            &pool,
            &store,
            &app_conf,
            user,
            purpose,
        )
        .await?,
    )
}

#[derive(Debug, Deserialize)]
struct ContinueForm {
    code: SecretString,
}

/**
POST `/api/v0/lti/platform/launch/continue` - Goes on from the notice about what a tool receives.

Only for the button on our own page: a tool or another site must not press it for the user.
*/
#[instrument(skip_all)]
async fn continue_after_notice(
    request: HttpRequest,
    form: Result<web::Form<ContinueForm>, actix_web::Error>,
    user: Option<AuthUser>,
    pool: web::Data<PgPool>,
    store: web::Data<LtiStateStore>,
    app_conf: web::Data<ApplicationConfiguration>,
) -> ControllerResult<HttpResponse> {
    // The code belongs to one user, and the launch is checked again.
    let token = skip_authorize();
    let texts = PageTexts::of(&request);
    let Some(user) = user else {
        return token.authorized_ok(html::error_page(texts, LtiErrorCode::NotSignedIn, None));
    };
    if let Err(retry_after) = LAUNCH_LIMITS.check_key(user.id.to_string()) {
        let page = too_many_requests(texts, LtiErrorCode::TooManyRequests, retry_after);
        return token.authorized_ok(page);
    }
    let mut conn = pool.acquire().await?;
    if !is_same_origin(&request, &app_conf) {
        let refused = launch::refuse_foreign_continue(&mut conn, user.id).await;
        return token.authorized_ok(html::error_page(texts, refused.code, refused.reference_id));
    }
    let code = form.map(|form| form.into_inner().code).unwrap_or_default();
    let step = launch::continue_after_notice(&mut conn, &store, &app_conf, user.id, &code).await;
    token.authorized_ok(step_page(texts, &app_conf, step))
}

#[derive(Debug, Deserialize)]
struct NoticeQuery {
    course_id: Uuid,
}

/**
GET `/api/v0/lti/platform/tools/{tool_registration_id}/notice?course_id=...` - What a tool of the
course receives, for everyone who can see the course, guests included.
*/
#[instrument(skip(request, user, pool))]
async fn read_notice(
    request: HttpRequest,
    tool_registration_id: web::Path<Uuid>,
    query: web::Query<NoticeQuery>,
    user: Option<AuthUser>,
    pool: web::Data<PgPool>,
) -> ControllerResult<HttpResponse> {
    // `notice::for_reading` checks that the user can see the course.
    let token = skip_authorize();
    let mut conn = pool.acquire().await?;
    let user_id = user.map(|user| user.id);
    let notice =
        notice::for_reading(&mut conn, user_id, query.course_id, *tool_registration_id).await?;
    token.authorized_ok(match notice {
        Some(notice) => html::notice_page(&notice, None),
        None => html::error_page(PageTexts::of(&request), LtiErrorCode::TargetNotFound, None),
    })
}

/// The page that takes the browser to the next step, normally the tool's login URL. See
/// [`launch::begin`] for what to check first.
async fn login_form(
    texts: &PageTexts,
    conn: &mut PgConnection,
    store: &LtiStateStore,
    app_conf: &ApplicationConfiguration,
    user_id: Uuid,
    purpose: LaunchPurpose,
) -> HttpResponse {
    let step = launch::begin(conn, store, app_conf, user_id, purpose).await;
    step_page(texts, app_conf, step)
}

fn step_page(
    texts: &PageTexts,
    app_conf: &ApplicationConfiguration,
    step: Result<LaunchStep, RefusedLaunch>,
) -> HttpResponse {
    match step {
        Ok(LaunchStep::ShowNotice { notice, code }) => {
            let action = urls::continue_after_notice(app_conf);
            html::notice_page(&notice, Some((&action, &code)))
        }
        Ok(LaunchStep::PostToTool(login)) => {
            html::auto_submit_form(&login.login_url, &login.fields())
        }
        Err(refused) => html::error_page(texts, refused.code, refused.reference_id),
    }
}

/**
Add a route for each controller in this module.

The name starts with an underline in order to appear before other functions in the module documentation.

We add the routes by calling the route method instead of using the route annotations because this method preserves the function signatures for documentation.
*/
pub fn _add_routes(cfg: &mut ServiceConfig) {
    cfg.route(
        "/launch/test/{tool_registration_id}",
        web::get().to(test_launch),
    )
    .route("/launch/link/{link_id}", web::get().to(link_launch))
    .route(
        "/launch/exercise/{exercise_id}",
        web::get().to(exercise_launch),
    )
    .route(
        "/launch/deep-link/{tool_registration_id}",
        web::get().to(deep_link_launch),
    )
    .route("/launch/continue", web::post().to(continue_after_notice))
    .route(
        "/tools/{tool_registration_id}/notice",
        web::get().to(read_notice),
    );
}

#[cfg(test)]
mod tests {
    use headless_lms_lti::platform::claims::{LaunchDetails, LaunchUser, launch_claims, roles_for};
    use headless_lms_lti::platform::urls;
    use headless_lms_lti::protocol::ags::{SCOPE_LINE_ITEM, SCOPE_SCORE};
    use headless_lms_lti::protocol::claims::{
        ClaimedIdentity, LaunchPresentationClaim, ResourceLinkClaim,
    };
    use headless_lms_lti::protocol::message_type::LtiMessageType;
    use headless_lms_lti::protocol::roles::LtiClaimedRole;
    use models::roles::{RoleDomain, UserRole};
    use serde_json::{Value, json};

    use super::*;
    use crate::test_helper::*;

    const CONTEXT: &str = "https://purl.imsglobal.org/spec/lti/claim/context";
    const CUSTOM: &str = "https://purl.imsglobal.org/spec/lti/claim/custom";
    const AGS: &str = "https://purl.imsglobal.org/spec/lti-ags/claim/endpoint";

    #[actix_web::test]
    async fn a_course_becomes_the_context_with_the_allowed_services() {
        insert_data!(:tx, :user, :org, :course);
        let course = models::courses::get_course(tx.as_mut(), course)
            .await
            .unwrap();
        let mut tool = models::test_helper::insert_lti_tool_registration(tx.as_mut()).await;
        tool.custom_parameters =
            json!({ "context": "$Context.id", "title": "$CourseSection.title" });
        let app_conf = init_app_conf().unwrap();
        let link_id = Uuid::new_v4();
        let mut launch = LaunchDetails {
            tool,
            message_type: LtiMessageType::ResourceLinkRequest,
            target_link_uri: "https://tool.example.com/item".to_string(),
            tool_resource_link_id: Some(link_id),
            resource_link: Some(ResourceLinkClaim {
                id: "link".try_into().unwrap(),
                title: None,
                description: None,
            }),
            course: Some(course.clone()),
            course_history: vec![],
            resource_link_history: vec![],
            custom_parameters: Default::default(),
            has_line_item: true,
            presentation: LaunchPresentationClaim::default(),
            deep_linking_settings: None,
        };
        let token = |launch: &LaunchDetails| -> Value {
            let user = LaunchUser {
                sub: "sub".try_into().unwrap(),
                roles: vec![],
                identity: ClaimedIdentity::default(),
            };
            let claims = launch_claims(&app_conf, launch, user, "n".to_string(), Utc::now());
            serde_json::to_value(claims.unwrap()).unwrap()
        };

        let without_scopes = token(&launch);
        assert_eq!(
            without_scopes[CONTEXT],
            json!({
                "id": course.id,
                "label": course.slug,
                "title": course.name,
                "type": ["http://purl.imsglobal.org/vocab/lis/v2/course#CourseOffering"],
            })
        );
        assert_eq!(
            without_scopes[CUSTOM],
            json!({ "context": course.id, "title": course.name })
        );
        assert!(without_scopes.get(AGS).is_none());

        // The scope to manage line items is allowed but not served.
        launch.tool.allowed_scopes = [SCOPE_LINE_ITEM, SCOPE_SCORE].map(str::to_string).to_vec();
        let with_scopes = token(&launch);
        assert_eq!(
            with_scopes[AGS],
            json!({
                "scope": [SCOPE_SCORE],
                "lineitems": urls::ags_lineitems(&app_conf, course.id),
                "lineitem": urls::ags_lineitem(&app_conf, link_id),
            })
        );
        // Tools must not see the repository's name anywhere.
        assert!(!with_scopes.to_string().contains("secret-project-331"));
    }

    #[actix_web::test]
    async fn roles_come_from_the_launched_course_and_global_roles() {
        insert_data!(:tx, :user, :org, :course);
        insert_data!(tx: tx, user: user, org: org; course: other_course);
        insert_data!(tx: tx; user: assistant);
        models::roles::insert(
            tx.as_mut(),
            assistant,
            UserRole::Assistant,
            RoleDomain::Course(course),
        )
        .await
        .unwrap();
        let assistant_roles = vec![
            LtiClaimedRole::Instructor,
            LtiClaimedRole::TeachingAssistant,
        ];
        for (course_id, expected) in [
            (Some(course), assistant_roles),
            (Some(other_course), vec![LtiClaimedRole::Learner]),
            (None, vec![LtiClaimedRole::Learner]),
        ] {
            let roles = roles_for(tx.as_mut(), assistant, course_id).await.unwrap();
            assert_eq!(roles, expected);
        }
        models::roles::insert(tx.as_mut(), assistant, UserRole::Admin, RoleDomain::Global)
            .await
            .unwrap();
        for course_id in [Some(other_course), None] {
            let roles = roles_for(tx.as_mut(), assistant, course_id).await.unwrap();
            assert_eq!(roles, vec![LtiClaimedRole::Instructor]);
        }
    }
}
