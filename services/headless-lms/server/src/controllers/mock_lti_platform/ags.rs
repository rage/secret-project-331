//! Line items, and a sink that records the scores it gets.
//!
//! Registers `/ags/...`.

use headless_lms_lti::protocol::ags::{
    LINE_ITEM_CONTAINER_MEDIA_TYPE, LINE_ITEM_MEDIA_TYPE, LineItem, SCOPE_LINE_ITEM,
    SCOPE_LINE_ITEM_READONLY, SCOPE_SCORE, SCORE_MEDIA_TYPE, Score,
};
use headless_lms_lti::protocol::claims::ResourceLinkClaim;
use secrecy::ExposeSecret;

use super::mock_url;
use super::state::{
    RecordedScoreRequest, Service, Session, has_media_type, refuse_service_request, state,
};
use crate::prelude::*;

/// Some platforms' line item URLs have such a query, and a tool must keep it when it appends to the path.
const QUERY: &str = "type_id=1";

/// The URL of the session's line item container.
pub fn line_items_url(app_conf: &ApplicationConfiguration, session: &str) -> String {
    mock_url(app_conf, &format!("ags/{session}/lineitems?{QUERY}"))
}

pub(super) fn line_item_url(app_conf: &ApplicationConfiguration, session: &str, id: u32) -> String {
    mock_url(app_conf, &format!("ags/{session}/lineitems/{id}?{QUERY}"))
}

/// The URL of the resource link's line item, created on its first launch.
pub fn line_item_of_link(
    app_conf: &ApplicationConfiguration,
    session_id: &str,
    session: &mut Session,
    link: &ResourceLinkClaim,
) -> String {
    let existing = session
        .line_items
        .iter()
        .find(|(_, item)| item.resource_link_id.as_deref() == Some(link.id.as_str()));
    if let Some((id, _)) = existing {
        return line_item_url(app_conf, session_id, *id);
    }
    // Nothing removes one, so no id is given twice.
    let id = u32::try_from(session.line_items.len()).unwrap_or(u32::MAX) + 1;
    let url = line_item_url(app_conf, session_id, id);
    let item = LineItem {
        id: Some(url.clone()),
        label: link.title.clone().unwrap_or_else(|| link.id.to_string()),
        score_maximum: 100.0,
        resource_link_id: Some(link.id.to_string()),
        resource_id: None,
        tag: None,
        start_date_time: None,
        end_date_time: None,
        grades_released: None,
    };
    session.line_items.insert(id, item);
    url
}

/// Checks what every route here needs. Returns the answer to a request that goes no further.
async fn refuse(
    request: &HttpRequest,
    session: &str,
    service: Service,
    scopes: &[&str],
) -> Option<HttpResponse> {
    if !request.query_string().split('&').any(|pair| pair == QUERY) {
        return Some(HttpResponse::BadRequest().body("The query of the line item URL is missing"));
    }
    refuse_service_request(request, session, service, scopes).await
}

/// GET `/api/v0/mock-lti-platform/ags/{session}/lineitems` - Every line item of the session.
#[instrument(skip_all)]
async fn get_line_items(
    request: HttpRequest,
    session: web::Path<String>,
) -> ControllerResult<HttpResponse> {
    let token = skip_authorize();
    let scopes = [SCOPE_LINE_ITEM, SCOPE_LINE_ITEM_READONLY];
    if let Some(refusal) = refuse(&request, &session, Service::LineItems, &scopes).await {
        return token.authorized_ok(refusal);
    }
    let items: Vec<LineItem> = state()
        .session(&session)
        .line_items
        .values()
        .cloned()
        .collect();
    token.authorized_ok(
        HttpResponse::Ok()
            .content_type(LINE_ITEM_CONTAINER_MEDIA_TYPE)
            .body(serde_json::to_string(&items)?),
    )
}

/// GET `/api/v0/mock-lti-platform/ags/{session}/lineitems/{id}` - One line item.
#[instrument(skip_all)]
async fn get_line_item(
    request: HttpRequest,
    path: web::Path<(String, u32)>,
) -> ControllerResult<HttpResponse> {
    let token = skip_authorize();
    let (session, id) = path.into_inner();
    let scopes = [SCOPE_LINE_ITEM, SCOPE_LINE_ITEM_READONLY];
    if let Some(refusal) = refuse(&request, &session, Service::LineItems, &scopes).await {
        return token.authorized_ok(refusal);
    }
    let item = state().session(&session).line_items.get(&id).cloned();
    token.authorized_ok(match item {
        Some(item) => HttpResponse::Ok()
            .content_type(LINE_ITEM_MEDIA_TYPE)
            .body(serde_json::to_string(&item)?),
        None => HttpResponse::NotFound().finish(),
    })
}

/// POST `/api/v0/mock-lti-platform/ags/{session}/lineitems/{id}/scores` - Records a score.
#[instrument(skip_all)]
async fn post_score(
    app_conf: web::Data<ApplicationConfiguration>,
    request: HttpRequest,
    path: web::Path<(String, u32)>,
    body: web::Bytes,
) -> ControllerResult<HttpResponse> {
    let received_at = Utc::now();
    let (session_id, id) = path.into_inner();
    let refusal = refuse(&request, &session_id, Service::Scores, &[SCOPE_SCORE]).await;

    let mut state = state();
    let session = state.session(&session_id);
    let line_item = line_item_url(&app_conf, &session_id, id);
    let response = refusal.unwrap_or_else(|| {
        if !session.line_items.contains_key(&id) {
            HttpResponse::NotFound().finish()
        } else if !has_media_type(&request, SCORE_MEDIA_TYPE) {
            HttpResponse::UnsupportedMediaType().finish()
        } else {
            match serde_json::from_slice::<Score>(&body) {
                Ok(score) if is_newest(session, &line_item, &score) => {
                    HttpResponse::NoContent().finish()
                }
                Ok(_) => HttpResponse::Conflict().body("The timestamp is not newer than the last"),
                Err(_) => HttpResponse::BadRequest().body("Not a score"),
            }
        }
    });
    let item = session.line_items.get(&id);
    let request = RecordedScoreRequest {
        received_at,
        resource_link_id: item.and_then(|item| item.resource_link_id.clone()),
        line_item,
        score: serde_json::from_slice(&body).unwrap_or_default(),
        status: response.status().as_u16(),
    };
    session.score_requests.push(request);
    skip_authorize().authorized_ok(response)
}

/// Whether the score is newer than every accepted one of the same user and line item, in whole seconds
/// as on some platforms.
fn is_newest(session: &Session, line_item: &str, score: &Score) -> bool {
    session
        .score_requests
        .iter()
        .filter(|earlier| earlier.line_item == line_item && earlier.status < 300)
        .filter_map(|earlier| Score::deserialize(&earlier.score).ok())
        .filter(|earlier| earlier.user_id.expose_secret() == score.user_id.expose_secret())
        .all(|earlier| earlier.timestamp.timestamp() < score.timestamp.timestamp())
}

/**
Add a route for each controller in this module.

The name starts with an underline in order to appear before other functions in the module documentation.

We add the routes by calling the route method instead of using the route annotations because this method preserves the function signatures for documentation.
*/
pub fn _add_routes(cfg: &mut ServiceConfig) {
    cfg.route("/ags/{session}/lineitems", web::get().to(get_line_items))
        .route(
            "/ags/{session}/lineitems/{id}",
            web::get().to(get_line_item),
        )
        .route(
            "/ags/{session}/lineitems/{id}/scores",
            web::post().to(post_score),
        );
}
