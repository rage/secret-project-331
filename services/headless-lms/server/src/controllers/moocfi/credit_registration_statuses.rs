/*!
Handlers for HTTP requests to `/api/v0/moocfi/credit-registration-statuses`.

mooc.fi's admin views ask here how far courses has got with registering the credits of the
completions they show. Only the timeline step goes out: no names, student numbers or error texts.
*/

use actix_web::http::StatusCode;
use models::library::credit_registration::timeline::TimelineStep;
use once_cell::sync::Lazy;

use crate::domain::rate_limit_middleware_builder::{EndpointLimiters, RateLimitConfig};
use crate::prelude::*;

/// The most completions one request may ask about, a page of mooc.fi's admin lists.
const MAX_COMPLETIONS_PER_REQUEST: usize = 100;

/// Checked before the shared cap, so that a caller polling statuses cannot use up the quota of
/// students pressing the handoff button.
static STATUS_LIMITS: Lazy<EndpointLimiters> = Lazy::new(|| {
    EndpointLimiters::from_config(&RateLimitConfig {
        per_minute: Some(600),
        ..Default::default()
    })
});

/// The mooc.fi completions to report on.
#[derive(Debug, Deserialize)]
pub struct CreditRegistrationStatusesRequest {
    moocfi_completion_ids: Vec<Uuid>,
}

/// The answer to [`get_credit_registration_statuses`].
#[derive(Debug, Serialize)]
pub struct CreditRegistrationStatuses {
    /// Only the completions courses has taken up; mooc.fi reads a missing one as not started.
    completions: Vec<CompletionCreditRegistrationStatus>,
}

/// One mooc.fi completion whose registration the student has started here.
#[derive(Debug, Serialize)]
pub struct CompletionCreditRegistrationStatus {
    moocfi_completion_id: Uuid,
    /// When the student first opened the completion's registration on courses.
    opened_at: DateTime<Utc>,
    /// One per code the completion earns, lowest minimum tier first.
    codes: Vec<CodeCreditRegistrationStatus>,
}

/// Where the registration of one course code of a completion stands.
#[derive(Debug, Serialize)]
pub struct CodeCreditRegistrationStatus {
    course_code: String,
    /// `None` until the ledger row is created.
    credit_registration_id: Option<Uuid>,
    step: TimelineStep,
    /// The prerequisite code this one waits to be registered first, though `step` says sending.
    waits_for_course_code: Option<String>,
}

/**
POST `/api/v0/moocfi/credit-registration-statuses` - Where courses' credit registration of each
given mooc.fi completion stands, per course code.

Authorized by `Authorization: Bearer <MOOCFI_HANDOFF_SECRET>`. Body `{ moocfi_completion_ids }`,
1 to 100 ids. Answers 200 `{ completions }`, leaving out ids courses has no live completion row
for; 400 `invalid_request` for too few or too many ids; 401 for a wrong secret; 429 when rate
limited; 503 when handoffs are not configured.
*/
#[instrument(skip_all)]
pub async fn get_credit_registration_statuses(
    request: HttpRequest,
    pool: web::Data<PgPool>,
    app_conf: web::Data<ApplicationConfiguration>,
    payload: web::Json<CreditRegistrationStatusesRequest>,
) -> ControllerResult<HttpResponse> {
    let token = skip_authorize();
    let Some(handoff_secret) = &app_conf.moocfi_configuration.handoff_secret else {
        return token.authorized_ok(refusal(StatusCode::SERVICE_UNAVAILABLE, "not_configured"));
    };
    if !super::is_authorized(&request, handoff_secret) {
        return token.authorized_ok(refusal(StatusCode::UNAUTHORIZED, "unauthorized"));
    }
    if let Err(retry_after) = STATUS_LIMITS.check_key(String::new()) {
        return token.authorized_ok(rate_limited(Some(retry_after)));
    }
    if super::is_over_global_cap() {
        return token.authorized_ok(rate_limited(None));
    }
    let moocfi_completion_ids = &payload.moocfi_completion_ids;
    if !(1..=MAX_COMPLETIONS_PER_REQUEST).contains(&moocfi_completion_ids.len()) {
        return token.authorized_ok(refusal(StatusCode::BAD_REQUEST, "invalid_request"));
    }

    let mut conn = pool.acquire().await?;
    let rows = models::external_completions::get_timeline_statuses_by_moocfi_completion_ids(
        &mut conn,
        moocfi_completion_ids,
    )
    .await?;

    let mut completions: Vec<CompletionCreditRegistrationStatus> = Vec::new();
    for row in rows {
        let code = CodeCreditRegistrationStatus {
            step: row.step(),
            waits_for_course_code: row.waits_for_uh_course_code().map(str::to_string),
            course_code: row.uh_course_code,
            credit_registration_id: row.credit_registration_id,
        };
        // Rows arrive grouped by completion.
        match completions.last_mut() {
            Some(completion) if completion.moocfi_completion_id == row.moocfi_completion_id => {
                completion.opened_at = completion.opened_at.min(row.created_at);
                completion.codes.push(code);
            }
            _ => completions.push(CompletionCreditRegistrationStatus {
                moocfi_completion_id: row.moocfi_completion_id,
                opened_at: row.created_at,
                codes: vec![code],
            }),
        }
    }

    token.authorized_ok(HttpResponse::Ok().json(CreditRegistrationStatuses { completions }))
}

/// A refused request, logged under `kind`, which the body's `type` repeats.
fn refusal(status: StatusCode, kind: &'static str) -> HttpResponse {
    warn!(
        outcome = kind,
        "Refused a mooc.fi credit registration status request"
    );
    HttpResponse::build(status).json(serde_json::json!({ "type": kind }))
}

fn rate_limited(retry_after: Option<std::time::Duration>) -> HttpResponse {
    super::with_retry_after(
        refusal(StatusCode::TOO_MANY_REQUESTS, "rate_limited"),
        retry_after,
    )
}

pub fn _add_routes(cfg: &mut ServiceConfig) {
    cfg.route("", web::post().to(get_credit_registration_statuses));
}
