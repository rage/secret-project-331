/*!
Decides whether a user may perform an [Action] on a [Resource].

A passing check hands out an [AuthorizationToken]. Its only field is private, so the token
cannot be forged outside this crate and therefore proves that a check was made; callers that
answer requests are expected to require one before responding.
*/

pub mod error;

use std::borrow::Cow;

use error::{AuthorizationError, AuthorizationErrorType, AuthorizationResult, authorization_err};
use headless_lms_base::error::backend_error::BackendError;
use headless_lms_models::chatbot_configurations::ChatbotConfiguration;
use headless_lms_models::integrity_review::{RedactReviewFlags, ReviewFlagViewer};
use headless_lms_models::{self as models, CourseOrExamId, roles::Role, roles::UserRole};
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use tracing::info;
use utoipa::ToSchema;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub struct ActionOnResource {
    pub action: Action,
    pub resource: Resource,
}

/// Describes an action that a user can take on some resource.
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone, Copy, ToSchema)]
#[serde(rename_all = "snake_case", tag = "type", content = "variant")]
pub enum Action {
    ViewMaterial,
    View,
    Edit,
    Grade,
    Teach,
    Download,
    Duplicate,
    DeleteAnswer,
    EditRole(UserRole),
    CreateCoursesOrExams,
    /// Deletion that we usually don't want to allow.
    UsuallyUnacceptableDeletion,
    UploadFile,
    ViewUserProgressOrDetails,
    ViewInternalCourseStructure,
    ViewStats,
    /// Seeing a course's credit registrations and acting on them. Separate from
    /// `ViewUserProgressOrDetails` and `Edit` because these surfaces carry every student's unmasked
    /// student number, which is their key in the national study registry, and an assistant on a
    /// course is often another student on it.
    ViewAndManageCreditRegistrations,
    /// Seeing which of a course's completions await integrity review, and deciding its suspected
    /// cheaters' cases and duration thresholds. Separate from `ViewUserProgressOrDetails` for the
    /// same reason as `ViewAndManageCreditRegistrations`: an assistant is often another student.
    ReviewIntegrity,
    /// Editing someone else's account identity or credentials: their email, its verification
    /// state, a password reset link minted on their behalf. Separate from `Edit` because `Edit` is
    /// held by teachers and assistants on their own courses, and account administration is not a
    /// course-scoped power.
    AdministrateUserAccount,
    /// Operating the credit registration pipeline across all courses from the admin dashboard.
    /// Separate from `Administrate` so it can be handed out without the rest of global admin.
    AdministrateCreditRegistrations,
    Administrate,
}

/// The target of an action.
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
#[serde(rename_all = "snake_case", tag = "type", content = "id")]
pub enum Resource {
    GlobalPermissions,
    Chapter(Uuid),
    Course(Uuid),
    CourseInstance(Uuid),
    Exam(Uuid),
    Exercise(Uuid),
    ExerciseSlideSubmission(Uuid),
    ExerciseTask(Uuid),
    ExerciseTaskGrading(Uuid),
    ExerciseTaskSubmission(Uuid),
    Organization(Uuid),
    Page(Uuid),
    StudyRegistry(String),
    AnyCourse,
    Role,
    /// A specific user account. Only a global role can hold anything on it: [is_permitted] has no
    /// per-user rule, so the id names the target for the audit trail and for a future scoping rule
    /// rather than widening who passes.
    User(Uuid),
    PlaygroundExample,
    ExerciseService,
}

impl Resource {
    pub fn from_course_or_exam_id(course_or_exam_id: CourseOrExamId) -> Self {
        match course_or_exam_id {
            CourseOrExamId::Course(id) => Self::Course(id),
            CourseOrExamId::Exam(id) => Self::Exam(id),
        }
    }
}

/// Proof that an authorization check passed.
#[derive(Copy, Clone, Debug)]
pub struct AuthorizationToken(());

/** Skips authorize(), for anonymous and test-user code paths where there is no user to check.

# Example

```ignore
async fn example_function(
) -> ControllerResult<....> {
    let token = skip_authorize();

    token.authorized_ok(web::Json(organizations))

}
```
*/
pub fn skip_authorize() -> AuthorizationToken {
    AuthorizationToken(())
}

/// Where a check gets the user's roles: a snapshot the caller already holds, or a query this
/// crate runs only if the check gets far enough to need one.
enum RoleSource<'roles> {
    Fetched(&'roles [Role]),
    OfUser(Option<Uuid>),
}

impl<'roles> RoleSource<'roles> {
    async fn resolve(&self, conn: &mut PgConnection) -> AuthorizationResult<Cow<'roles, [Role]>> {
        match *self {
            Self::Fetched(roles) => Ok(Cow::Borrowed(roles)),
            Self::OfUser(user_id) => Ok(Cow::Owned(fetch_user_roles(conn, user_id).await?)),
        }
    }
}

/** Handles authorization for global chatbots and course chatbots */
pub async fn authorize_access_to_chatbot(
    conn: &mut PgConnection,
    user_id: Option<Uuid>,
    chatbot_configuration: &ChatbotConfiguration,
) -> AuthorizationResult<AuthorizationToken> {
    access_to_chatbot(
        conn,
        user_id,
        chatbot_configuration,
        RoleSource::OfUser(user_id),
    )
    .await
}

/// Same as [authorize_access_to_chatbot], but takes already-fetched roles instead of querying
/// for them.
pub async fn authorize_access_to_chatbot_with_fetched_list_of_roles(
    conn: &mut PgConnection,
    user_id: Option<Uuid>,
    chatbot_configuration: &ChatbotConfiguration,
    user_roles: &[Role],
) -> AuthorizationResult<AuthorizationToken> {
    access_to_chatbot(
        conn,
        user_id,
        chatbot_configuration,
        RoleSource::Fetched(user_roles),
    )
    .await
}

async fn access_to_chatbot(
    conn: &mut PgConnection,
    user_id: Option<Uuid>,
    chatbot_configuration: &ChatbotConfiguration,
    roles: RoleSource<'_>,
) -> AuthorizationResult<AuthorizationToken> {
    // Until it is enabled to students, a course chatbot is for its staff only, public or not.
    if chatbot_configuration.publicly_accessible
        && (chatbot_configuration.enabled_to_students || chatbot_configuration.course_id.is_none())
    {
        return Ok(skip_authorize());
    }

    match (user_id, chatbot_configuration.course_id) {
        (Some(_), Some(course_id)) if !chatbot_configuration.enabled_to_students => {
            let user_roles = roles.resolve(conn).await?;
            authorize_with_fetched_list_of_roles(
                conn,
                Action::Teach,
                Resource::Course(course_id),
                &user_roles,
            )
            .await
        }
        (Some(_), Some(course_id)) => {
            access_to_course_material(conn, user_id, course_id, roles).await
        }
        (Some(_), None) => {
            authorize(conn, Action::Edit, user_id, Resource::GlobalPermissions).await
        }
        _ => Err(authorization_err!(
            Unauthorized,
            "You are not authorized to access the chatbot.".to_string()
        )),
    }
}

/// Checks whether the user may view course material.
pub async fn authorize_access_to_course_material(
    conn: &mut PgConnection,
    user_id: Option<Uuid>,
    course_id: Uuid,
) -> AuthorizationResult<AuthorizationToken> {
    access_to_course_material(conn, user_id, course_id, RoleSource::OfUser(user_id)).await
}

/// Same as [authorize_access_to_course_material], but takes already-fetched roles instead of
/// querying for them.
pub async fn authorize_access_to_course_material_with_fetched_list_of_roles(
    conn: &mut PgConnection,
    user_id: Option<Uuid>,
    course_id: Uuid,
    user_roles: &[Role],
) -> AuthorizationResult<AuthorizationToken> {
    access_to_course_material(conn, user_id, course_id, RoleSource::Fetched(user_roles)).await
}

async fn access_to_course_material(
    conn: &mut PgConnection,
    user_id: Option<Uuid>,
    course_id: Uuid,
    roles: RoleSource<'_>,
) -> AuthorizationResult<AuthorizationToken> {
    if models::courses::is_draft(conn, course_id).await? {
        info!("Course is in draft mode");
        if user_id.is_none() {
            return Err(authorization_err!(
                Unauthorized,
                "This course is currently in draft mode and not publicly available. Please log in if you have access permissions.".to_string()
            ));
        }
        let user_roles = roles.resolve(conn).await?;
        return authorize_with_fetched_list_of_roles(
            conn,
            Action::ViewMaterial,
            Resource::Course(course_id),
            &user_roles,
        )
        .await;
    }

    if models::courses::is_joinable_by_code_only(conn, course_id).await? {
        info!("Course is joinable by code only");
        let Some(user_id) = user_id else {
            return Err(authorization_err!(
                Unauthorized,
                "This course requires authentication to access".to_string()
            ));
        };
        if models::join_code_uses::check_if_user_has_access_to_course(conn, user_id, course_id)
            .await
            .is_err()
        {
            let user_roles = roles.resolve(conn).await?;
            authorize_with_fetched_list_of_roles(
                conn,
                Action::ViewMaterial,
                Resource::Course(course_id),
                &user_roles,
            )
            .await?;
        }
        return Ok(skip_authorize());
    }

    // The course is publicly available, no need to authorize
    Ok(skip_authorize())
}

/// Checks whether the user may view and answer a course exercise: the course material must be open
/// to them, and so must the exercise's chapter. Exam exercises have their own check.
pub async fn authorize_access_to_course_exercise(
    conn: &mut PgConnection,
    user_id: Option<Uuid>,
    course_id: Uuid,
    chapter_id: Option<Uuid>,
) -> AuthorizationResult<AuthorizationToken> {
    let token = authorize_access_to_course_material(conn, user_id, course_id).await?;
    if !can_user_view_chapter(conn, user_id, Some(course_id), chapter_id).await? {
        return Err(authorization_err!(
            Forbidden,
            "This exercise's chapter is not open yet.".to_string()
        ));
    }
    Ok(token)
}

/// Checks whether the user may view a chapter, which may be closed to everyone but certain roles.
pub async fn can_user_view_chapter(
    conn: &mut PgConnection,
    user_id: Option<Uuid>,
    course_id: Option<Uuid>,
    chapter_id: Option<Uuid>,
) -> AuthorizationResult<bool> {
    user_can_view_chapter(
        conn,
        user_id,
        course_id,
        chapter_id,
        RoleSource::OfUser(user_id),
    )
    .await
}

/// Same as [can_user_view_chapter], but takes already-fetched roles instead of querying for them.
pub async fn can_user_view_chapter_with_fetched_list_of_roles(
    conn: &mut PgConnection,
    user_id: Option<Uuid>,
    course_id: Option<Uuid>,
    chapter_id: Option<Uuid>,
    user_roles: &[Role],
) -> AuthorizationResult<bool> {
    user_can_view_chapter(
        conn,
        user_id,
        course_id,
        chapter_id,
        RoleSource::Fetched(user_roles),
    )
    .await
}

async fn user_can_view_chapter(
    conn: &mut PgConnection,
    user_id: Option<Uuid>,
    course_id: Option<Uuid>,
    chapter_id: Option<Uuid>,
    roles: RoleSource<'_>,
) -> AuthorizationResult<bool> {
    if let Some(course_id) = course_id
        && let Some(chapter_id) = chapter_id
        && !models::chapters::is_open(&mut *conn, chapter_id).await?
    {
        if user_id.is_none() {
            return Ok(false);
        }
        // Access to view the material also unlocks unopened chapters, so teachers can test them with real students.
        let user_roles = roles.resolve(conn).await?;
        // A check that cannot be completed is no reason to reveal an unopened chapter.
        return Ok(is_permitted(
            conn,
            Action::ViewMaterial,
            Resource::Course(course_id),
            &user_roles,
        )
        .await
        .unwrap_or(false));
    }
    Ok(true)
}

/// Checks whether the user may perform `action` on `resource`, fetching their roles.
///
/// The returned token is the only way to build a controller response, so only call this from a
/// controller function:
///
/// ```ignore
/// let token = authorize(&mut conn, Action::Edit, Some(user.id), Resource::Page(*page_id)).await?;
/// token.authorized_ok(web::Json(cms_page_info))
/// ```
pub async fn authorize(
    conn: &mut PgConnection,
    action: Action,
    user_id: Option<Uuid>,
    resource: Resource,
) -> AuthorizationResult<AuthorizationToken> {
    let user_roles = fetch_user_roles(conn, user_id).await?;

    authorize_with_fetched_list_of_roles(conn, action, resource, &user_roles).await
}

/// Whether the user holds a global admin role.
///
/// Answers the same question as `authorize(Administrate, GlobalPermissions)`, as a boolean for
/// the callers that branch on admin status rather than gate on it. Errors only when the user's
/// roles cannot be fetched.
pub async fn is_user_global_admin(
    conn: &mut PgConnection,
    user_id: Uuid,
) -> AuthorizationResult<bool> {
    let user_roles = fetch_user_roles(conn, Some(user_id)).await?;

    is_permitted(
        conn,
        Action::Administrate,
        Resource::GlobalPermissions,
        &user_roles,
    )
    .await
}

/// The roles a user holds, for callers that check several permissions and want to pay for the
/// roles query once by passing the result to [authorize_with_fetched_list_of_roles].
///
/// An anonymous request has no roles rather than an error, and costs no query.
pub async fn fetch_user_roles(
    conn: &mut PgConnection,
    user_id: Option<Uuid>,
) -> AuthorizationResult<Vec<Role>> {
    match user_id {
        Some(user_id) => models::roles::get_roles(conn, user_id)
            .await
            .map_err(|original_err| {
                authorization_err!(
                    InternalServerError,
                    format!("Failed to fetch user roles: {}", original_err),
                    original_err
                )
            }),
        None => Ok(Vec::new()),
    }
}

/// Builds the generic Forbidden error shown to the user, nesting the actual roles and attempted
/// action in the source error so they only surface in logs.
fn create_authorization_error(user_roles: &[Role], action: Action) -> AuthorizationError {
    let mut detail_message = String::new();

    if user_roles.is_empty() {
        detail_message.push_str("You don't have any assigned roles.");
    } else {
        detail_message.push_str("Your current roles are: ");
        let roles_str = user_roles
            .iter()
            .map(|r| format!("{:?} ({})", r.role, r.domain_description()))
            .collect::<Vec<_>>()
            .join(", ");
        detail_message.push_str(&roles_str);
    }

    detail_message.push_str(&format!("\nAction attempted: {:?}", action));

    authorization_err!(
        Forbidden,
        "Unauthorized. Please contact course staff if you believe you should have access."
            .to_string(),
        authorization_err!(Forbidden, detail_message)
    )
}

/// Same as [authorize], but takes already-fetched roles instead of querying for them; use when
/// checking several actions for the same user.
pub async fn authorize_with_fetched_list_of_roles(
    conn: &mut PgConnection,
    action: Action,
    resource: Resource,
    user_roles: &[Role],
) -> AuthorizationResult<AuthorizationToken> {
    if is_permitted(conn, action, resource, user_roles).await? {
        Ok(AuthorizationToken(()))
    } else {
        Err(create_authorization_error(user_roles, action))
    }
}

/// Whether `viewer_id` may see which completions under `resource` await integrity review. For a
/// response that spans courses, ask with [`Resource::GlobalPermissions`].
pub async fn can_review_integrity(
    conn: &mut PgConnection,
    viewer_id: impl Into<Option<Uuid>>,
    resource: Resource,
) -> AuthorizationResult<bool> {
    let roles = fetch_user_roles(conn, viewer_id.into()).await?;
    is_permitted(conn, Action::ReviewIntegrity, resource, &roles).await
}

/// Hides from `viewer_id` the review state in `response` that they may not see on `course_id`.
/// Looks up [`Action::ReviewIntegrity`] only when another user's row is flagged.
pub async fn redact_review_flags_on_course(
    conn: &mut PgConnection,
    viewer_id: Uuid,
    course_id: Uuid,
    response: &mut impl RedactReviewFlags,
) -> AuthorizationResult<()> {
    let can_review_others = response.has_flags_of_others(viewer_id)
        && can_review_integrity(conn, viewer_id, Resource::Course(course_id)).await?;
    response.redact_review_flags(ReviewFlagViewer::new(viewer_id, can_review_others));
    Ok(())
}

/// Whether `user_roles` allow `action` on `resource`.
///
/// The boolean answer for callers that ask a permission question instead of gating on it: a
/// denial costs no error, and therefore no backtrace, span trace or roles dump. Errors only
/// when the check itself cannot be completed.
pub async fn is_permitted(
    conn: &mut PgConnection,
    action: Action,
    resource: Resource,
    user_roles: &[Role],
) -> AuthorizationResult<bool> {
    if has_global_permission(user_roles, action) {
        return Ok(true);
    }

    // for this resource, the domain of the role does not matter (e.g. organization role, course role, etc.)
    if resource == Resource::AnyCourse {
        return Ok(user_roles
            .iter()
            .any(|role| has_permission(role.role, action)));
    }

    match resource {
        Resource::Chapter(id) => {
            // if trying to View a chapter that is not open, check for permission to view the material
            let action =
                if matches!(action, Action::View) && !models::chapters::is_open(conn, id).await? {
                    Action::ViewMaterial
                } else {
                    action
                };
            // there are no chapter roles so we check the course instead
            let course_id = models::chapters::get_course_id(conn, id).await?;
            check_course_permission(conn, user_roles, action, course_id).await
        }
        Resource::Course(id) => check_course_permission(conn, user_roles, action, id).await,
        Resource::CourseInstance(id) => {
            check_course_instance_permission(conn, user_roles, action, id).await
        }
        Resource::Exercise(id) => {
            let course_or_exam_id = models::exercises::get_course_or_exam_id(conn, id).await?;
            check_course_or_exam_permission(conn, user_roles, action, course_or_exam_id).await
        }
        Resource::ExerciseSlideSubmission(id) => {
            let course_or_exam_id =
                models::exercise_slide_submissions::get_course_and_exam_id(conn, id).await?;
            check_course_or_exam_permission(conn, user_roles, action, course_or_exam_id).await
        }
        Resource::ExerciseTask(id) => {
            let course_or_exam_id = models::exercise_tasks::get_course_or_exam_id(conn, id).await?;
            check_course_or_exam_permission(conn, user_roles, action, course_or_exam_id).await
        }
        Resource::ExerciseTaskSubmission(id) => {
            let course_or_exam_id =
                models::exercise_task_submissions::get_course_and_exam_id(conn, id).await?;
            check_course_or_exam_permission(conn, user_roles, action, course_or_exam_id).await
        }
        Resource::ExerciseTaskGrading(id) => {
            let course_or_exam_id =
                models::exercise_task_gradings::get_course_or_exam_id(conn, id).await?;
            check_course_or_exam_permission(conn, user_roles, action, course_or_exam_id).await
        }
        Resource::Organization(id) => Ok(check_organization_permission(user_roles, action, id)),
        Resource::Page(id) => {
            let course_or_exam_id = models::pages::get_course_and_exam_id(conn, id).await?;
            check_course_or_exam_permission(conn, user_roles, action, course_or_exam_id).await
        }
        Resource::StudyRegistry(secret_key) => {
            check_study_registry_permission(conn, secret_key, action).await
        }
        Resource::Exam(exam_id) => check_exam_permission(conn, user_roles, action, exam_id).await,
        Resource::Role
        | Resource::User(_)
        | Resource::AnyCourse
        | Resource::PlaygroundExample
        | Resource::ExerciseService
        | Resource::GlobalPermissions => {
            // permissions for these resources have already been checked
            Ok(false)
        }
    }
}

/// [`is_permitted`] on a course whose organization the caller already knows, without querying the
/// database.
pub fn is_permitted_on_course(
    user_roles: &[Role],
    action: Action,
    course_id: Uuid,
    organization_id: Uuid,
) -> bool {
    has_global_permission(user_roles, action)
        || has_course_role_permission(user_roles, action, course_id)
        || check_organization_permission(user_roles, action, organization_id)
}

/// [`is_permitted`] on an exam whose organization the caller already knows, without querying the
/// database.
pub fn is_permitted_on_exam(
    user_roles: &[Role],
    action: Action,
    exam_id: Uuid,
    organization_id: Uuid,
) -> bool {
    has_global_permission(user_roles, action)
        || user_roles
            .iter()
            .any(|role| role.is_role_for_exam(exam_id) && has_permission(role.role, action))
        || check_organization_permission(user_roles, action, organization_id)
}

fn has_global_permission(roles: &[Role], action: Action) -> bool {
    roles
        .iter()
        .any(|role| role.is_global() && has_permission(role.role, action))
}

fn has_course_role_permission(roles: &[Role], action: Action, course_id: Uuid) -> bool {
    roles
        .iter()
        .any(|role| role.is_role_for_course(course_id) && has_permission(role.role, action))
}

fn check_organization_permission(roles: &[Role], action: Action, organization_id: Uuid) -> bool {
    if action == Action::View {
        return true;
    };

    roles.iter().any(|role| {
        role.is_role_for_organization(organization_id) && has_permission(role.role, action)
    })
}

/// Also checks organization role which is valid for courses.
async fn check_course_permission(
    conn: &mut PgConnection,
    roles: &[Role],
    action: Action,
    course_id: Uuid,
) -> AuthorizationResult<bool> {
    if has_course_role_permission(roles, action, course_id) {
        return Ok(true);
    }
    let organization_id = models::courses::get_organization_id(conn, course_id).await?;
    Ok(check_organization_permission(
        roles,
        action,
        organization_id,
    ))
}

/// Also checks organization and course roles which are valid for course instances.
async fn check_course_instance_permission(
    conn: &mut PgConnection,
    roles: &[Role],
    mut action: Action,
    course_instance_id: Uuid,
) -> AuthorizationResult<bool> {
    // if trying to View a course instance that is not open, we check for permission to Teach
    if action == Action::View
        && !models::course_instances::is_open(conn, course_instance_id).await?
    {
        action = Action::Teach;
    }

    if roles.iter().any(|role| {
        role.is_role_for_course_instance(course_instance_id) && has_permission(role.role, action)
    }) {
        return Ok(true);
    }
    let course_id = models::course_instances::get_course_id(conn, course_instance_id).await?;
    check_course_permission(conn, roles, action, course_id).await
}

/// Also checks organization role which is valid for exams.
async fn check_exam_permission(
    conn: &mut PgConnection,
    roles: &[Role],
    action: Action,
    exam_id: Uuid,
) -> AuthorizationResult<bool> {
    if roles
        .iter()
        .any(|role| role.is_role_for_exam(exam_id) && has_permission(role.role, action))
    {
        return Ok(true);
    }
    let organization_id = models::exams::get_organization_id(conn, exam_id).await?;
    Ok(check_organization_permission(
        roles,
        action,
        organization_id,
    ))
}

async fn check_course_or_exam_permission(
    conn: &mut PgConnection,
    roles: &[Role],
    action: Action,
    course_or_exam_id: CourseOrExamId,
) -> AuthorizationResult<bool> {
    match course_or_exam_id {
        CourseOrExamId::Course(course_id) => {
            check_course_permission(conn, roles, action, course_id).await
        }
        CourseOrExamId::Exam(exam_id) => check_exam_permission(conn, roles, action, exam_id).await,
    }
}

async fn check_study_registry_permission(
    conn: &mut PgConnection,
    secret_key: String,
    action: Action,
) -> AuthorizationResult<bool> {
    let _registrar = models::study_registry_registrars::get_by_secret_key(conn, &secret_key)
        .await
        .map_err(|original_error| {
            authorization_err!(
                Forbidden,
                format!("Study registry access denied: Invalid or missing secret key. The operation {:?} cannot be performed.", action),
                original_error
            )
        })?;
    Ok(true)
}

fn has_permission(user_role: UserRole, action: Action) -> bool {
    use Action::*;
    use UserRole::*;

    match user_role {
        Admin => true,
        Teacher => matches!(
            action,
            View | Teach
                | Edit
                | Grade
                | Duplicate
                | DeleteAnswer
                | EditRole(Teacher | Assistant | Reviewer | MaterialViewer | StatsViewer)
                | CreateCoursesOrExams
                | ViewMaterial
                | UploadFile
                | ViewUserProgressOrDetails
                | ViewInternalCourseStructure
                | ViewStats
                | ViewAndManageCreditRegistrations
                | ReviewIntegrity
        ),
        Assistant => matches!(
            action,
            View | Edit
                | Grade
                | DeleteAnswer
                | EditRole(Assistant | Reviewer | MaterialViewer)
                | Teach
                | ViewMaterial
                | ViewUserProgressOrDetails
                | ViewInternalCourseStructure
        ),
        Reviewer => matches!(
            action,
            View | Grade | ViewMaterial | ViewInternalCourseStructure
        ),
        CourseOrExamCreator => matches!(action, CreateCoursesOrExams),
        MaterialViewer => matches!(action, ViewMaterial),
        TeachingAndLearningServices => {
            matches!(
                action,
                View | ViewMaterial
                    | ViewUserProgressOrDetails
                    | ViewInternalCourseStructure
                    | ViewStats
            )
        }
        StatsViewer => matches!(action, ViewStats),
        CreditRegistrationAdmin => matches!(action, AdministrateCreditRegistrations),
    }
}
