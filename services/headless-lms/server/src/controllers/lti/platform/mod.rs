/*!
Handlers for HTTP requests to `/api/v0/lti/platform`: this app launches external tools.
*/

pub mod ags;
pub mod auth;
pub mod deep_link;
pub mod launch;
pub mod token;
pub mod tool_token;

use actix_web::HttpResponse;
use actix_web::http::header;
use actix_web::web::ServiceConfig;
use serde::Serialize;
use url::Url;

/// Tools call these from their servers, so one address stands for many learners. They skip the
/// global rate limit, so each route needs a limit of its own.
/// Quotas are kept in memory: every replica adds the same quota again.
pub const TOKEN_PATH: &str = "/api/v0/lti/platform/token";
pub const SERVICE_PREFIXES: &[&str] = &["/api/v0/lti/platform/ags/"];

/// Add controllers from all the submodules. They share one scope, so each registers its own paths.
pub fn _add_routes(cfg: &mut ServiceConfig) {
    cfg.configure(super::jwks::_add_routes)
        .configure(ags::_add_routes)
        .configure(auth::_add_routes)
        .configure(deep_link::_add_routes)
        .configure(launch::_add_routes)
        .configure(token::_add_routes);
}

/// A page of a list for a tool, with a `Link` header to the next one.
fn page_response(body: &impl Serialize, next: Option<&Url>, media_type: &str) -> HttpResponse {
    let mut response = HttpResponse::Ok();
    response
        .content_type(media_type)
        .insert_header((header::CACHE_CONTROL, "no-store"));
    if let Some(next) = next {
        response.insert_header((header::LINK, format!("<{next}>; rel=\"next\"")));
    }
    response.json(body)
}

#[cfg(test)]
mod tests {
    use actix_web::http::{Method, StatusCode};
    use actix_web::{App, test, web};
    use sqlx::PgPool;
    use uuid::Uuid;

    use super::*;
    use crate::test_helper::init_app_conf;

    /// More than any of the routes allows one address in an hour.
    const MANY: usize = 10_100;

    /// Every route that skips the global limit, with the methods it refuses. Add new ones here.
    #[actix_web::test]
    async fn routes_that_skip_the_global_limit_have_one_per_address() {
        // Never used: a request without a token is refused first.
        let pool = PgPool::connect_lazy("postgres://localhost/unused").unwrap();
        let app = test::init_service(
            App::new()
                .app_data(web::Data::new(pool))
                .app_data(web::Data::new(init_app_conf().unwrap()))
                .service(web::scope("/api/v0/lti/platform").configure(_add_routes)),
        )
        .await;
        let id = Uuid::new_v4();
        let [ags] = SERVICE_PREFIXES else {
            panic!("cover the new prefix here");
        };
        let line_items = format!("{ags}courses/{id}/lineitems");
        let line_item = format!("{ags}lineitems/{id}");
        let routes = [
            (Method::POST, TOKEN_PATH.to_string()),
            (Method::GET, line_items.clone()),
            (Method::POST, line_items),
            (Method::GET, line_item.clone()),
            (Method::PUT, line_item.clone()),
            (Method::DELETE, line_item.clone()),
            (Method::POST, format!("{line_item}/scores")),
            (Method::GET, format!("{line_item}/scores")),
        ];
        for (number, (method, path)) in routes.into_iter().enumerate() {
            // An address of its own, so that no route meets the quota another has used.
            let address = format!("192.0.2.{number}");
            let mut limited = None;
            for _ in 0..MANY {
                let request = test::TestRequest::default()
                    .method(method.clone())
                    .uri(&path)
                    .insert_header(("x-forwarded-for", address.as_str()))
                    .to_request();
                let response = test::call_service(&app, request).await;
                assert_ne!(response.status(), StatusCode::NOT_FOUND, "{method} {path}");
                if response.status() == StatusCode::TOO_MANY_REQUESTS {
                    limited = Some(response.headers().contains_key(header::RETRY_AFTER));
                    break;
                }
            }
            assert_eq!(limited, Some(true), "{method} {path}");
        }
    }
}
