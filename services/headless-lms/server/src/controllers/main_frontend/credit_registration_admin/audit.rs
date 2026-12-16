//! The Audit tab: every hand action on the pipeline, whoever took it.
//!
//! Two actor kinds share this log. Teachers may retry and resend on their own course, so filtering
//! by `actor_role` is what makes "which teachers are retrying, and on what" answerable at all — an
//! admin acting while looking at a course is otherwise indistinguishable from the course's teacher.

use headless_lms_models::credit_registration_admin_actions::{
    self, CreditRegistrationAdminAction, CreditRegistrationAdminActionFilters,
    CreditRegistrationAdminActionListRow, CreditRegistrationAdminActionTarget,
};
use headless_lms_models::credit_registration_verdicts;
use headless_lms_models::credit_registrations::CreditRegistrationState;
use utoipa::ToSchema;

use crate::prelude::*;

use super::authorize_credit_registration_admin;

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct CreditRegistrationAdminActionRow {
    pub id: Uuid,
    pub created_at: DateTime<Utc>,
    pub action: CreditRegistrationAdminAction,
    pub target_kind: CreditRegistrationAdminActionTarget,
    /// `None` for a phase target, which is named by `target_phase`, and for a bulk action over a
    /// selection, whose ids are in `details`.
    pub target_id: Option<Uuid>,
    pub target_phase: Option<String>,
    pub actor_user_id: Uuid,
    pub actor_first_name: Option<String>,
    pub actor_last_name: Option<String>,
    pub actor_email: Option<String>,
    /// `global_admin` or `course_teacher`.
    pub actor_role: String,
    /// The course whose edit permission authorised a teacher action.
    pub actor_course_id: Option<Uuid>,
    /// The course the action was about: a teacher's own, a course target, or the course of a
    /// targeted registration.
    pub course_name: Option<String>,
    /// The student a registration- or link-targeted action was about, so a row names who it
    /// concerned rather than only an id prefix. `None` for a phase, course or module target.
    pub target_user_id: Option<Uuid>,
    pub target_first_name: Option<String>,
    pub target_last_name: Option<String>,
    /// In full, like the actor's.
    pub target_email: Option<String>,
    pub reason: Option<String>,
    pub before_state: Option<CreditRegistrationState>,
    pub after_state: Option<CreditRegistrationState>,
    pub details: Option<serde_json::Value>,
    pub affected_row_count: Option<i32>,
}

#[derive(Debug, Deserialize)]
pub struct ListAdminActionsQuery {
    page: Option<u32>,
    limit: Option<u32>,
    action: Option<Vec<CreditRegistrationAdminAction>>,
    actor_user_id: Option<Uuid>,
    actor_role: Option<String>,
    target_kind: Option<CreditRegistrationAdminActionTarget>,
    target_id: Option<Uuid>,
    target_phase: Option<String>,
    user_id: Option<Uuid>,
    course_id: Option<Uuid>,
    from: Option<DateTime<Utc>>,
    to: Option<DateTime<Utc>>,
}

/**
GET `/api/v0/main-frontend/credit-registration-admin/audit` - A page of the global action log,
newest first.

Covers admin and course-teacher actors alike, and every target kind: a registration, a course
module, a course, a phase, a student-number link or its token.
*/
#[instrument(skip_all)]
#[utoipa::path(
    get,
    path = "/audit",
    operation_id = "listCreditRegistrationAdminActions",
    tag = "credit-registration-admin",
    params(
        ("page" = Option<u32>, Query, description = "Page number, from 1"),
        ("limit" = Option<u32>, Query, description = "Rows per page"),
        ("action" = Option<Vec<CreditRegistrationAdminAction>>, Query, description = "Action kinds; repeat the parameter for several"),
        ("actor_user_id" = Option<Uuid>, Query, description = "Who acted"),
        ("actor_role" = Option<String>, Query, description = "global_admin or course_teacher"),
        ("target_kind" = Option<CreditRegistrationAdminActionTarget>, Query, description = "What was acted on"),
        ("target_id" = Option<Uuid>, Query, description = "One target row"),
        ("target_phase" = Option<String>, Query, description = "One pipeline phase"),
        ("user_id" = Option<Uuid>, Query, description = "Every action about this student: their registrations, student number links, tokens, and actions naming them or their student number"),
        ("course_id" = Option<Uuid>, Query, description = "Actions on this course, and actions its teachers took"),
        ("from" = Option<DateTime<Utc>>, Query, description = "Taken at or after"),
        ("to" = Option<DateTime<Utc>>, Query, description = "Taken at or before")
    ),
    responses(
        (status = 200, description = "A page of the action log", body = Page<CreditRegistrationAdminActionRow>)
    )
)]
pub async fn list_credit_registration_admin_actions(
    user: AuthUser,
    pool: web::Data<PgPool>,
    query: MultiQuery<ListAdminActionsQuery>,
) -> ControllerResult<web::Json<Page<CreditRegistrationAdminActionRow>>> {
    let mut conn = pool.acquire().await?;
    let token = authorize_credit_registration_admin(&mut conn, user.id).await?;

    let pagination = parse_pagination(query.page, query.limit, 50)?;
    let actor_role = non_empty(query.actor_role.as_deref());
    let target_phase = non_empty(query.target_phase.as_deref());
    let filters = CreditRegistrationAdminActionFilters {
        actions: query.action.as_deref(),
        actor_user_id: query.actor_user_id,
        actor_role,
        target_kind: query.target_kind,
        target_id: query.target_id,
        target_phase,
        user_id: query.user_id,
        course_id: query.course_id,
        from: query.from,
        to: query.to,
    };
    let rows = credit_registration_admin_actions::get_page(
        &mut conn,
        &filters,
        pagination.limit(),
        pagination.offset(),
    )
    .await?;
    let total_count = rows.first().map_or(0, |row| row.total_count);

    token.authorized_ok(web::Json(Page::new(
        pagination,
        rows.into_iter().map(to_action_row).collect(),
        total_count,
    )))
}

fn to_action_row(row: CreditRegistrationAdminActionListRow) -> CreditRegistrationAdminActionRow {
    CreditRegistrationAdminActionRow {
        actor_first_name: row.actor_first_name,
        actor_last_name: row.actor_last_name,
        actor_email: row.actor_email,
        course_name: row.course_name,
        target_user_id: row.target_user_id,
        target_first_name: row.target_first_name,
        target_last_name: row.target_last_name,
        target_email: row.target_email,
        id: row.action.id,
        created_at: row.action.created_at,
        action: row.action.action,
        target_kind: row.action.target_kind,
        target_id: row.action.target_id,
        target_phase: row.action.target_phase,
        actor_user_id: row.action.actor_user_id,
        actor_role: row.action.actor_role,
        actor_course_id: row.action.actor_course_id,
        reason: row.action.reason,
        before_state: row.action.before_state,
        after_state: row.action.after_state,
        details: row.action.details,
        affected_row_count: row.action.affected_row_count,
    }
}

/// Distinct earlier reasons offered for one action.
const EARLIER_REASON_LIMIT: i64 = 20;

/// The query of `GET /audit/earlier-reasons`.
#[derive(Debug, Deserialize)]
pub struct EarlierReasonsQuery {
    action: CreditRegistrationAdminAction,
}

/**
GET `/api/v0/main-frontend/credit-registration-admin/audit/earlier-reasons` - The reasons given
before for an action, to pick from instead of typing the same one again.

Distinct after trimming, most recently used first, at most 20.
*/
#[instrument(skip_all)]
#[utoipa::path(
    get,
    path = "/audit/earlier-reasons",
    operation_id = "getCreditRegistrationEarlierReasons",
    tag = "credit-registration-admin",
    params(("action" = CreditRegistrationAdminAction, Query, description = "The action the reasons were given for")),
    responses(
        (status = 200, description = "Earlier reasons, most recently used first", body = Vec<String>)
    )
)]
pub async fn get_credit_registration_earlier_reasons(
    user: AuthUser,
    pool: web::Data<PgPool>,
    query: web::Query<EarlierReasonsQuery>,
) -> ControllerResult<web::Json<Vec<String>>> {
    let mut conn = pool.acquire().await?;
    let token = authorize_credit_registration_admin(&mut conn, user.id).await?;
    let reasons = credit_registration_admin_actions::get_earlier_reasons(
        &mut conn,
        query.action,
        EARLIER_REASON_LIMIT,
    )
    .await?;
    token.authorized_ok(web::Json(reasons))
}

/// Which free text written before to offer again.
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone, Copy, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum EarlierEntrySource {
    /// Messages to students written with an enrollment verdict.
    VerdictMessages,
    /// Courses named in wrong-course verdicts.
    WrongCourses,
}

#[derive(Debug, Deserialize)]
pub struct EarlierEntriesQuery {
    source: EarlierEntrySource,
}

/**
GET `/api/v0/main-frontend/credit-registration-admin/audit/earlier-entries` - Free text written before
in a verdict, to pick from instead of typing the same one again.

Distinct after trimming, most recently used first, at most 20. Audit reasons and notes come from
`/audit/earlier-reasons` instead.
*/
#[instrument(skip_all)]
#[utoipa::path(
    get,
    path = "/audit/earlier-entries",
    operation_id = "getCreditRegistrationEarlierEntries",
    tag = "credit-registration-admin",
    params(("source" = EarlierEntrySource, Query, description = "Which entries to list")),
    responses(
        (status = 200, description = "Earlier entries, most recently used first", body = Vec<String>)
    )
)]
pub async fn get_credit_registration_earlier_entries(
    user: AuthUser,
    pool: web::Data<PgPool>,
    query: web::Query<EarlierEntriesQuery>,
) -> ControllerResult<web::Json<Vec<String>>> {
    let mut conn = pool.acquire().await?;
    let token = authorize_credit_registration_admin(&mut conn, user.id).await?;
    let entries = match query.source {
        EarlierEntrySource::VerdictMessages => {
            credit_registration_verdicts::get_earlier_messages(&mut conn, EARLIER_REASON_LIMIT)
                .await?
        }
        EarlierEntrySource::WrongCourses => {
            credit_registration_verdicts::get_earlier_wrong_courses(&mut conn, EARLIER_REASON_LIMIT)
                .await?
        }
    };
    token.authorized_ok(web::Json(entries))
}

pub fn _add_routes(cfg: &mut ServiceConfig) {
    cfg.route(
        "/audit",
        web::get().to(list_credit_registration_admin_actions),
    )
    .route(
        "/audit/earlier-reasons",
        web::get().to(get_credit_registration_earlier_reasons),
    )
    .route(
        "/audit/earlier-entries",
        web::get().to(get_credit_registration_earlier_entries),
    );
}
