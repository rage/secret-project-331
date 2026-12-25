/*!
Handlers for HTTP requests to `/api/v0/main-frontend/lti/picker`.

The picker, where a teacher whom a platform sent here chooses what to add there. What can be picked
follows the account's own roles; what the platform claims about the user grants nothing.

[`exams`] and [`courses`] say what can be picked. The content of a course is loaded when the teacher
opens the course, because all of it at once can be large.
*/

pub mod courses;
pub mod exams;

use headless_lms_lti::audit::LaunchLog;
use headless_lms_lti::protocol::error_code::LtiRefusal;
use headless_lms_lti::protocol::message_type::LtiMessageType;
use headless_lms_lti::state::LtiStateStore;
use headless_lms_lti::tool::deep_linking::{self, PickedItem, Picking, Submission};
use headless_lms_lti::{LtiError, LtiErrorCode, LtiResult, LtiTarget};
use itertools::Itertools;
use models::lti::LtiRole;
use models::lti::lti_platform_registrations::LtiPlatformRegistration;
use models::roles::Role;
use models::secret::OutboundSecret;
use secrecy::SecretString;
use sqlx::pool::PoolConnection;
use utoipa::{OpenApi, ToSchema};

use crate::controllers::lti::tool::deep_link::SUBMIT_PATH;
use crate::domain::authorization::fetch_user_roles;
use crate::domain::rate_limit_middleware_builder::{RateLimit, RateLimitConfig, RateLimitKey};
use crate::prelude::*;

#[derive(OpenApi)]
#[openapi(paths(open_lti_picker, open_lti_picker_course, submit_lti_picker))]
pub(crate) struct MainFrontendLtiPickerApiDoc;

/// In one submit. Every item is checked in the same transaction, which must stay short.
const MAX_ITEMS: usize = 200;

/// Whose picker it is, for the providers.
pub struct PickerContext {
    pub user_id: Uuid,
    pub roles: Vec<Role>,
    pub registration: LtiPlatformRegistration,
}

/// What the items of a group are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum PickerGroupKind {
    Exam,
}

/// Items outside courses, under one heading.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct PickerGroup {
    pub kind: PickerGroupKind,
    pub items: Vec<PickerItem>,
}

/// Something outside courses that can be picked.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct PickerItem {
    /// Names the item when it is picked.
    pub target: String,
    pub title: String,
    pub starts_at: Option<DateTime<Utc>>,
    /// If not, picking it also publishes it to the platform.
    pub is_published: bool,
}

/// A course that is published to the platform.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct PickerCourse {
    /// Names the course when it is picked. The same for every language version.
    pub target: String,
    /// The title of the first version.
    pub title: String,
    pub versions: Vec<PickerCourseVersion>,
}

/// A language version whose content the account can pick.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct PickerCourseVersion {
    pub course_id: Uuid,
    pub title: String,
    pub language_code: String,
}

/// What can be picked in one language version of a course.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct PickerCourseContent {
    pub chapters: Vec<PickerChapter>,
    /// The pages outside chapters.
    pub pages: Vec<PickerPage>,
}

/// A chapter in the picker, with what is in it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct PickerChapter {
    /// `None` without a front page, because a launch then has nothing to open.
    pub target: Option<String>,
    pub chapter_number: i32,
    pub title: String,
    /// Those on the front page.
    pub exercises: Vec<PickerExercise>,
    /// Without the front page, which the chapter itself opens.
    pub pages: Vec<PickerPage>,
}

/// A page in the picker, with its exercises.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct PickerPage {
    pub target: String,
    pub title: String,
    pub exercises: Vec<PickerExercise>,
}

/// An exercise in the picker.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct PickerExercise {
    /// The same for every language version.
    pub target: String,
    pub title: String,
}

/// Opens the picker, and keeps its code from expiring.
#[derive(Debug, Deserialize, ToSchema)]
pub struct OpenLtiPickerPayload {
    /// The one-time code from the page's URL.
    #[schema(value_type = String)]
    pub code: SecretString,
}

/// The picker's first view, or why it does not open.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum LtiPickerOpening {
    Opened {
        platform_name: String,
        accepts_multiple: bool,
        /// More items than this are refused, also when the platform accepts several.
        max_items: usize,
        /// Only the page in the platform's frame can hand the choice over. If it does not answer, nothing
        /// may be submitted. Otherwise the picker's own window posts the choice.
        from_frame: bool,
        groups: Vec<PickerGroup>,
        courses: Vec<PickerCourse>,
    },
    Refused(LtiRefusal),
}

/// Asks for what can be picked in a course.
#[derive(Debug, Deserialize, ToSchema)]
pub struct OpenLtiPickerCoursePayload {
    /// The one-time code from the page's URL.
    #[schema(value_type = String)]
    pub code: SecretString,
    /// The language version.
    pub course_id: Uuid,
}

/// A course's content for the picker, or why it is not given.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum LtiPickerCourseOpening {
    Opened { content: PickerCourseContent },
    Refused(LtiRefusal),
}

/// The teacher's choice.
#[derive(Debug, Deserialize, ToSchema)]
pub struct SubmitLtiPickerPayload {
    #[schema(value_type = String)]
    pub code: SecretString,
    /// Empty to tell the platform that nothing was picked.
    pub items: Vec<PickedLtiItem>,
}

/// One picked item.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct PickedLtiItem {
    pub target: String,
    /// The teacher was told that the item gets published. Without it, an unpublished item is refused.
    /// Only for exams: nothing else is published here.
    pub may_publish: bool,
    /// The language version it was picked in, whose title the platform gets. `None` for exams.
    pub course_id: Option<Uuid>,
}

/// Where the choice goes next, or why it was refused.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum LtiPickerSubmission {
    Submitted {
        /// To be posted as the form field `code`, from the window that the platform opened.
        #[schema(value_type = String)]
        code: OutboundSecret,
        submit_path: String,
    },
    Refused(LtiRefusal),
}

/**
POST `/api/v0/main-frontend/lti/picker/open` - What the signed-in teacher can pick for the platform.

401 when nobody is signed in.
*/
#[instrument(skip_all)]
#[utoipa::path(
    post,
    path = "/open",
    operation_id = "openLtiPicker",
    tag = "lti-picker",
    request_body = OpenLtiPickerPayload,
    responses(
        (status = 200, description = "What can be picked", body = LtiPickerOpening),
        (status = 401, description = "Nobody is signed in")
    )
)]
pub async fn open_lti_picker(
    pool: web::Data<PgPool>,
    store: web::Data<LtiStateStore>,
    user: AuthUser,
    payload: web::Json<OpenLtiPickerPayload>,
) -> ControllerResult<web::Json<LtiPickerOpening>> {
    let token = skip_authorize();
    let OpenPicker {
        mut conn,
        picking,
        context,
    } = match enter(&pool, &store, user.id, &payload.code).await? {
        Ok(opened) => opened,
        Err(refusal) => return token.authorized_ok(web::Json(LtiPickerOpening::Refused(refusal))),
    };
    let groups = list_groups(&mut conn, &context).await?;
    let courses = courses::list(&mut conn, &context).await?;
    token.authorized_ok(web::Json(LtiPickerOpening::Opened {
        accepts_multiple: picking.accepts_multiple(),
        max_items: MAX_ITEMS,
        from_frame: picking.from_frame,
        platform_name: context.registration.name,
        groups,
        courses,
    }))
}

/**
POST `/api/v0/main-frontend/lti/picker/course` - What the teacher can pick in one language version of a
course.

401 when nobody is signed in.
*/
#[instrument(skip_all)]
#[utoipa::path(
    post,
    path = "/course",
    operation_id = "openLtiPickerCourse",
    tag = "lti-picker",
    request_body = OpenLtiPickerCoursePayload,
    responses(
        (status = 200, description = "What can be picked", body = LtiPickerCourseOpening),
        (status = 401, description = "Nobody is signed in"),
        (status = 403, description = "The version was not offered to the account")
    )
)]
pub async fn open_lti_picker_course(
    pool: web::Data<PgPool>,
    store: web::Data<LtiStateStore>,
    user: AuthUser,
    payload: web::Json<OpenLtiPickerCoursePayload>,
) -> ControllerResult<web::Json<LtiPickerCourseOpening>> {
    let token = skip_authorize();
    let OpenPicker {
        mut conn, context, ..
    } = match enter(&pool, &store, user.id, &payload.code).await? {
        Ok(opened) => opened,
        Err(refusal) => {
            return token.authorized_ok(web::Json(LtiPickerCourseOpening::Refused(refusal)));
        }
    };
    let content = courses::content(&mut conn, &context, payload.course_id).await?;
    token.authorized_ok(web::Json(LtiPickerCourseOpening::Opened { content }))
}

/**
POST `/api/v0/main-frontend/lti/picker/submit` - Takes the teacher's choice, publishing what is not
published yet. The platform gets it once the returned code is submitted.

Spends the code once the choice is accepted, so a refused one can be corrected. 401 when nobody is
signed in.
*/
#[instrument(skip_all)]
#[utoipa::path(
    post,
    path = "/submit",
    operation_id = "submitLtiPicker",
    tag = "lti-picker",
    request_body = SubmitLtiPickerPayload,
    responses(
        (status = 200, description = "How to hand the choice over", body = LtiPickerSubmission),
        (status = 401, description = "Nobody is signed in"),
        (status = 403, description = "The account may not edit one of the items"),
        (status = 409, description = "An item is not published and `may_publish` is not set"),
        (status = 422, description = "The platform takes one item only, or an item is listed twice")
    )
)]
pub async fn submit_lti_picker(
    pool: web::Data<PgPool>,
    store: web::Data<LtiStateStore>,
    user: AuthUser,
    payload: web::Json<SubmitLtiPickerPayload>,
) -> ControllerResult<web::Json<LtiPickerSubmission>> {
    let token = skip_authorize();
    if payload.items.len() > MAX_ITEMS {
        return Err(controller_err!(
            BadRequest,
            format!("At most {MAX_ITEMS} items can be added at a time")
        ));
    }
    let targets = parse_targets(&payload.items);
    if targets
        .as_deref()
        .is_ok_and(|targets| !targets.iter().all_unique())
    {
        return Err(controller_err!(
            BadRequest,
            "An item is listed twice".to_string()
        ));
    }
    let refused = |refusal| web::Json(LtiPickerSubmission::Refused(refusal));
    let OpenPicker {
        mut conn,
        picking,
        context,
    } = match enter(&pool, &store, user.id, &payload.code).await? {
        Ok(opened) => opened,
        Err(refusal) => return token.authorized_ok(refused(refusal)),
    };
    let targets = match targets {
        Ok(targets) => targets,
        Err(code) => {
            let refusal = record_refusal(
                &mut conn,
                user.id,
                Some(context.registration.id),
                code.into(),
            )
            .await?;
            return token.authorized_ok(refused(refusal));
        }
    };
    if targets.len() > 1 && !picking.accepts_multiple() {
        return Err(controller_err!(
            BadRequest,
            "The platform accepts one item only".to_string()
        ));
    }
    // Nothing is published unless everything can be picked.
    let mut tx = conn.begin().await?;
    let mut titles = courses::TitlesByVersion::new();
    let mut items = Vec::with_capacity(targets.len());
    for (target, item) in targets.into_iter().zip(&payload.items) {
        items.push(pick(&mut tx, &context, &mut titles, target, item).await?);
    }
    // Taken last: of two submits at once, one publishes and answers the platform.
    if let Err(error) = deep_linking::take_picking(&store, &payload.code, user.id).await {
        tx.rollback().await?;
        let registration_id = Some(context.registration.id);
        let refusal = record_refusal(&mut conn, user.id, registration_id, error).await?;
        return token.authorized_ok(refused(refusal));
    }
    let code = store.put(&Submission { picking, items }).await?;
    tx.commit().await?;
    token.authorized_ok(web::Json(LtiPickerSubmission::Submitted {
        code: code.into(),
        submit_path: SUBMIT_PATH.to_string(),
    }))
}

/// Everything outside courses that the account can pick, in the order it is shown.
async fn list_groups(
    conn: &mut PgConnection,
    context: &PickerContext,
) -> Result<Vec<PickerGroup>, ControllerError> {
    Ok(vec![PickerGroup {
        kind: PickerGroupKind::Exam,
        items: exams::list(conn, context).await?,
    }])
}

/// Checks that the account may pick the target, and publishes an exam if needed.
async fn pick(
    conn: &mut PgConnection,
    context: &PickerContext,
    titles: &mut courses::TitlesByVersion,
    target: LtiTarget,
    item: &PickedLtiItem,
) -> Result<PickedItem, ControllerError> {
    match target {
        LtiTarget::Exam(exam_id) => exams::pick(conn, context, exam_id, item.may_publish).await,
        LtiTarget::Content(content) => {
            courses::pick(conn, context, titles, content, item.course_id).await
        }
    }
}

fn parse_targets(items: &[PickedLtiItem]) -> Result<Vec<LtiTarget>, LtiErrorCode> {
    items.iter().map(|item| Ok(item.target.parse()?)).collect()
}

/// The picker that a valid code opens.
struct OpenPicker {
    conn: PoolConnection<Postgres>,
    picking: Picking,
    context: PickerContext,
}

/// Leaves the code usable. The inner error is a refusal that is already logged.
async fn enter(
    pool: &PgPool,
    store: &LtiStateStore,
    user_id: Uuid,
    code: &SecretString,
) -> Result<Result<OpenPicker, LtiRefusal>, ControllerError> {
    // Before the pool, so that a slow Redis does not hold database connections.
    let picking = deep_linking::read_picking(store, code, user_id).await;
    let registration_id = picking.as_ref().ok().map(|picking| picking.registration_id);
    let mut conn = pool.acquire().await?;
    match with_platform(&mut conn, picking).await {
        Ok((picking, registration)) => {
            let context = PickerContext {
                user_id,
                roles: fetch_user_roles(&mut conn, Some(user_id)).await?,
                registration,
            };
            Ok(Ok(OpenPicker {
                conn,
                picking,
                context,
            }))
        }
        Err(error) => Ok(Err(record_refusal(
            &mut conn,
            user_id,
            registration_id,
            error,
        )
        .await?)),
    }
}

async fn with_platform(
    conn: &mut PgConnection,
    picking: LtiResult<Picking>,
) -> LtiResult<(Picking, LtiPlatformRegistration)> {
    let picking = picking?;
    let registration = deep_linking::platform_of(conn, &picking).await?;
    Ok((picking, registration))
}

/// Logs a refusal. Any other error is returned.
async fn record_refusal(
    conn: &mut PgConnection,
    user_id: Uuid,
    registration_id: Option<Uuid>,
    error: LtiError,
) -> Result<LtiRefusal, ControllerError> {
    let Some(code) = error.rejection() else {
        return Err(error.into());
    };
    let log = LaunchLog {
        registration_id,
        message_type: Some(LtiMessageType::DeepLinkingRequest),
        user_id: Some(user_id),
        detail: Some("picker page".to_string()),
        ..LaunchLog::new(LtiRole::Tool)
    };
    let reference_id = log.record_refused(conn, &error).await?;
    Ok(LtiRefusal::new(code, reference_id))
}

/// Every call with a wrong code adds a row to the launch log.
fn rate_limit() -> RateLimit {
    RateLimit::new(RateLimitConfig {
        per_minute: Some(30),
        per_hour: Some(300),
        ..Default::default()
    })
    .keyed_by(RateLimitKey::User)
}

/**
Add a route for each controller in this module.

The name starts with an underline in order to appear before other functions in the module documentation.

We add the routes by calling the route method instead of using the route annotations because this method preserves the function signatures for documentation.
*/
pub fn _add_routes(cfg: &mut ServiceConfig) {
    cfg.service(
        web::resource("/open")
            .wrap(rate_limit())
            .route(web::post().to(open_lti_picker)),
    )
    .service(
        web::resource("/course")
            .wrap(rate_limit())
            .route(web::post().to(open_lti_picker_course)),
    )
    .service(
        web::resource("/submit")
            .wrap(rate_limit())
            .route(web::post().to(submit_lti_picker)),
    );
}

#[cfg(test)]
#[path = "picker/tests.rs"]
mod tests;
