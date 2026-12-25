/*!
Handlers for HTTP requests to `/api/v0/lti/tool`: a platform launches this app.
*/

pub mod deep_link;
pub mod launch;
pub mod login;
pub mod register;

use actix_web::web::ServiceConfig;

/// Add controllers from all the submodules. They share one scope, so each registers its own paths.
pub fn _add_routes(cfg: &mut ServiceConfig) {
    cfg.configure(super::jwks::_add_routes)
        .configure(deep_link::_add_routes)
        .configure(launch::_add_routes)
        .configure(login::_add_routes)
        .configure(register::_add_routes);
}
