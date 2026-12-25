//! Assignment and Grade Services for tools.
//!
//! Registers `/ags/...`, as `headless_lms_lti::platform::urls` builds them.

use std::sync::LazyLock;

use actix_web::http::{StatusCode, header};
use headless_lms_base::config::ApplicationConfiguration;
use headless_lms_lti::platform::ags::{self, LineItemQuery};
use headless_lms_lti::platform::exercise::{ToolScoreOutcome, ToolScoreRefusal};
use headless_lms_lti::protocol::ags::{
    LINE_ITEM_CONTAINER_MEDIA_TYPE, LINE_ITEM_MEDIA_TYPE, ReceivedScore, SCOPE_LINE_ITEM_READONLY,
    SCOPE_SCORE,
};
use secrecy::ExposeSecret;

use super::page_response;
use super::token::PER_TOOL_LIMIT;
use super::tool_token::{LtiToolToken, check_tool_limit};
use crate::domain::oauth::helpers::oauth_invalid_request;
use crate::domain::rate_limit_middleware_builder::{EndpointLimiters, RateLimit, RateLimitConfig};
use crate::prelude::*;

/// Leaves room for a long comment.
const MAX_SCORE_BYTES: usize = 64 * 1024;

/// Per tool and per client IP. A tool may send 2,500 scores at once when an exam closes.
const SCORE_LIMIT: RateLimitConfig = RateLimitConfig {
    per_second: None,
    per_minute: Some(2500),
    per_hour: Some(10_000),
    per_day: None,
    per_month: None,
};

/// For one learner in one line item: enough for a tool that reports every step, and stops a loop in
/// which each score causes the next.
const PER_LEARNER_LIMIT: RateLimitConfig = RateLimitConfig {
    per_second: None,
    per_minute: Some(60),
    per_hour: Some(600),
    per_day: None,
    per_month: None,
};

struct AgsLimits {
    /// Per tool. Apart from the reads, so that these cannot hold up scores.
    scores: EndpointLimiters,
    /// Per tool.
    reads: EndpointLimiters,
    /// Per tool, line item and learner.
    learner_scores: EndpointLimiters,
}

static LIMITS: LazyLock<web::Data<AgsLimits>> = LazyLock::new(|| {
    web::Data::new(AgsLimits {
        scores: EndpointLimiters::from_config(&SCORE_LIMIT),
        reads: EndpointLimiters::from_config(&PER_TOOL_LIMIT),
        learner_scores: EndpointLimiters::from_config(&PER_LEARNER_LIMIT),
    })
});

/**
GET `/api/v0/lti/platform/ags/courses/:course_id/lineitems` - One page of the tool's line items in
the course.
*/
#[instrument(skip_all)]
async fn get_line_items(
    course_id: web::Path<String>,
    query: Result<web::Query<LineItemQuery>, actix_web::Error>,
    token: LtiToolToken,
    pool: web::Data<PgPool>,
    app_conf: web::Data<ApplicationConfiguration>,
    limits: web::Data<AgsLimits>,
) -> ControllerResult<HttpResponse> {
    token.require_scope(SCOPE_LINE_ITEM_READONLY)?;
    let server_token = skip_authorize();
    check_tool_limit(&limits.reads, token.tool_registration_id())?;
    let query = query.map_err(|_| invalid_query())?.into_inner();
    let course_id = parse_id(&course_id)?;

    let mut conn = pool.acquire().await?;
    let tool_id = token.tool_registration_id();
    let page = ags::line_items_page(&mut conn, &app_conf, tool_id, course_id, &query)
        .await?
        .ok_or_else(not_found)?;
    server_token.authorized_ok(page_response(
        &page.items,
        page.next.as_ref(),
        LINE_ITEM_CONTAINER_MEDIA_TYPE,
    ))
}

/**
GET `/api/v0/lti/platform/ags/lineitems/:line_item_id` - One line item of the tool.
*/
#[instrument(skip_all)]
async fn get_line_item(
    line_item_id: web::Path<String>,
    token: LtiToolToken,
    pool: web::Data<PgPool>,
    app_conf: web::Data<ApplicationConfiguration>,
    limits: web::Data<AgsLimits>,
) -> ControllerResult<HttpResponse> {
    token.require_scope(SCOPE_LINE_ITEM_READONLY)?;
    let server_token = skip_authorize();
    check_tool_limit(&limits.reads, token.tool_registration_id())?;
    let line_item_id = parse_id(&line_item_id)?;

    let mut conn = pool.acquire().await?;
    let tool_id = token.tool_registration_id();
    let item = ags::line_item(&mut conn, &app_conf, tool_id, line_item_id)
        .await?
        .ok_or_else(not_found)?;
    server_token.authorized_ok(
        HttpResponse::Ok()
            .content_type(LINE_ITEM_MEDIA_TYPE)
            .insert_header((header::CACHE_CONTROL, "no-store"))
            .json(item),
    )
}

/**
Any other method on the line item URLs. A line item comes and goes with its exercise, so no token
helps: a 405, because a 403 would make tools ask for the `lineitem` scope, which is never granted.
*/
#[instrument(skip_all)]
async fn refuse_line_item_change(_token: LtiToolToken) -> ControllerResult<HttpResponse> {
    skip_authorize().authorized_ok(
        HttpResponse::MethodNotAllowed()
            .insert_header((header::ALLOW, "GET"))
            .json(serde_json::json!({
                "message": "Line items are made and removed with their exercises",
            })),
    )
}

/**
POST `/api/v0/lti/platform/ags/lineitems/:line_item_id/scores` - A learner's score from the tool.

The tool is not told when a teacher's points win, a newer score has come or a reset dropped the
score. A refusal is final and never a status that makes tools send again.
*/
#[instrument(skip_all)]
async fn post_score(
    line_item_id: web::Path<String>,
    body: Result<web::Bytes, actix_web::Error>,
    token: LtiToolToken,
    pool: web::Data<PgPool>,
    limits: web::Data<AgsLimits>,
) -> ControllerResult<HttpResponse> {
    // The deadline is judged by this if the tool tells no better time.
    let received_at = Utc::now();
    token.require_scope(SCOPE_SCORE)?;
    let server_token = skip_authorize();
    check_tool_limit(&limits.scores, token.tool_registration_id())?;
    let line_item_id = parse_id(&line_item_id)?;
    let tool_id = token.tool_registration_id();
    // The specification allows ids of up to 255 characters.
    let score = body.as_ref().ok().and_then(|body| {
        serde_json::from_slice::<ReceivedScore>(body)
            .ok()
            .filter(|score| score.user_id.expose_secret().len() <= 255)
    });
    let Some(score) = score else {
        let mut conn = pool.acquire().await?;
        ags::log_unreadable_score(&mut conn, tool_id, line_item_id, received_at).await?;
        let status = body.err().map(|e| e.as_response_error().status_code());
        if status == Some(StatusCode::PAYLOAD_TOO_LARGE) {
            return server_token.authorized_ok(
                HttpResponse::PayloadTooLarge()
                    .json(serde_json::json!({ "message": "The score message is too large" })),
            );
        }
        return Err(invalid("The body is not a score"));
    };
    limits
        .learner_scores
        .check_key(format!(
            "{tool_id}:{line_item_id}:{}",
            score.user_id.expose_secret()
        ))
        .map_err(|retry_after| {
            ControllerError::too_many_requests(retry_after, "Too many scores for this learner")
        })?;

    let mut conn = pool.acquire().await?;
    let outcome = ags::receive_score(&mut conn, tool_id, line_item_id, &score, received_at).await?;
    if let ToolScoreOutcome::Refused(refusal) = outcome {
        return Err(refusal_error(refusal));
    }
    server_token.authorized_ok(HttpResponse::NoContent().finish())
}

fn refusal_error(refusal: ToolScoreRefusal) -> ControllerError {
    let forbidden = |message: &str| controller_err!(Forbidden, message.to_string());
    match refusal {
        // One answer, so that a tool cannot find out who exists.
        ToolScoreRefusal::NotFound
        | ToolScoreRefusal::UnknownLearner
        | ToolScoreRefusal::NotLaunched
        | ToolScoreRefusal::NotInCourse => not_found(),
        ToolScoreRefusal::InvalidTimestamp => {
            invalid("The timestamp is not a time the score can have")
        }
        ToolScoreRefusal::InvalidScore => invalid("The score or its maximum is not valid"),
        // As in a launch.
        ToolScoreRefusal::ToolNotAvailable => {
            forbidden("This tool is not available in this course. An administrator has to add it.")
        }
        ToolScoreRefusal::NotOpen => forbidden("The exercise is not open to the learner"),
        ToolScoreRefusal::DeadlinePassed => forbidden("The deadline of the exercise has passed"),
        ToolScoreRefusal::Locked => forbidden("The exercise is locked for the learner"),
    }
}

/// The answer to everything that is not the tool's or does not exist.
fn not_found() -> ControllerError {
    controller_err!(NotFound, "No such line item or learner".to_string())
}

/// A 400. `BadRequest` would be a 422.
fn invalid(message: &str) -> ControllerError {
    oauth_invalid_request(message, None, None)
}

fn invalid_query() -> ControllerError {
    invalid("Invalid query parameters")
}

fn parse_id(id: &str) -> Result<Uuid, ControllerError> {
    Uuid::parse_str(id).map_err(|_| not_found())
}

/**
Add a route for each controller in this module.

The name starts with an underline in order to appear before other functions in the module documentation.

We add the routes by calling the route method instead of using the route annotations because this method preserves the function signatures for documentation.
*/
pub fn _add_routes(cfg: &mut ServiceConfig) {
    add_routes(cfg, LIMITS.clone());
}

// Every route here needs a limit of its own and a line in the test
// `routes_that_skip_the_global_limit_have_one_per_address`.
fn add_routes(cfg: &mut ServiceConfig, limits: web::Data<AgsLimits>) {
    // A quota for each path, so that reads do not hold up scores.
    let per_ip = || RateLimit::new(PER_TOOL_LIMIT);
    cfg.service(
        web::resource("/ags/courses/{course_id}/lineitems")
            .app_data(limits.clone())
            .wrap(per_ip())
            .route(web::get().to(get_line_items))
            .default_service(web::to(refuse_line_item_change)),
    )
    .service(
        web::resource("/ags/lineitems/{line_item_id}")
            .app_data(limits.clone())
            .wrap(per_ip())
            .route(web::get().to(get_line_item))
            .default_service(web::to(refuse_line_item_change)),
    )
    .service(
        web::resource("/ags/lineitems/{line_item_id}/scores")
            .app_data(limits)
            .app_data(web::PayloadConfig::new(MAX_SCORE_BYTES))
            .wrap(RateLimit::new(SCORE_LIMIT))
            .route(web::post().to(post_score)),
    );
}

#[cfg(test)]
mod tests;
