//! What tests set and read.
//!
//! Registers `/control/...`.

use super::state::{Service, ServiceFault, state};
use crate::prelude::*;

/// GET `/api/v0/mock-lti-platform/control/sessions/{session}/scores` - Every score POST.
#[instrument(skip_all)]
async fn get_scores(session: web::Path<String>) -> ControllerResult<HttpResponse> {
    let scores = state().session(&session).score_requests.clone();
    skip_authorize().authorized_ok(HttpResponse::Ok().json(scores))
}

/// GET `/api/v0/mock-lti-platform/control/sessions/{session}/last-launch` - The last form sent.
#[instrument(skip_all)]
async fn get_last_launch(session: web::Path<String>) -> ControllerResult<HttpResponse> {
    let launch = state().session(&session).last_launch.clone();
    skip_authorize().authorized_ok(match launch {
        Some(launch) => HttpResponse::Ok().json(launch),
        None => HttpResponse::NotFound().finish(),
    })
}

/// GET `/api/v0/mock-lti-platform/control/sessions/{session}/deep-linking-responses` - Verified claims.
#[instrument(skip_all)]
async fn get_deep_linking_responses(session: web::Path<String>) -> ControllerResult<HttpResponse> {
    let responses = state().session(&session).deep_linking_responses.clone();
    skip_authorize().authorized_ok(HttpResponse::Ok().json(responses))
}

/// PUT `/api/v0/mock-lti-platform/control/sessions/{session}/faults/{service}` - Replaces a fault.
#[instrument(skip_all)]
async fn set_fault(
    path: web::Path<(String, Service)>,
    fault: web::Json<ServiceFault>,
) -> ControllerResult<HttpResponse> {
    let (session, service) = path.into_inner();
    state()
        .session(&session)
        .faults
        .insert(service, fault.into_inner());
    skip_authorize().authorized_ok(HttpResponse::NoContent().finish())
}

/**
Add a route for each controller in this module.

The name starts with an underline in order to appear before other functions in the module documentation.

We add the routes by calling the route method instead of using the route annotations because this method preserves the function signatures for documentation.
*/
pub fn _add_routes(cfg: &mut ServiceConfig) {
    cfg.route(
        "/control/sessions/{session}/scores",
        web::get().to(get_scores),
    )
    .route(
        "/control/sessions/{session}/last-launch",
        web::get().to(get_last_launch),
    )
    .route(
        "/control/sessions/{session}/deep-linking-responses",
        web::get().to(get_deep_linking_responses),
    )
    .route(
        "/control/sessions/{session}/faults/{service}",
        web::put().to(set_fault),
    );
}
