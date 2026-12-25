/*!
Handlers for HTTP requests to `/api/v0/lti`, the LTI 1.3 protocol endpoints that other systems and
their browser redirects call. Mounted only when LTI is enabled, and [`platform`] only when external
tools are too.

No handler here may rely on the session cookie of a cross-site request: it is `SameSite=Strict`.
The manage endpoints are in [`crate::controllers::main_frontend::lti`].
*/

pub mod html;
pub mod jwks;
pub mod page_texts;
pub mod platform;
pub mod refusal_quota;
pub mod tool;

use actix_web::web::{self, ServiceConfig};

/// Add the controllers of the tool role. Those of the platform role have a setting of their own.
pub fn _add_routes(cfg: &mut ServiceConfig) {
    cfg.service(web::scope("/tool").configure(tool::_add_routes));
}
