pub mod client;
mod grading;

use crate::prelude::*;

/// Add controllers from all the submodules.
#[doc(hidden)]
pub fn _add_routes(cfg: &mut ServiceConfig) {
    cfg.service(web::scope("/grading").configure(grading::_add_routes))
        .service(
            web::scope("/client")
                // Every response here is JSON; file contents are served from the file store.
                .wrap(actix_web::middleware::Compress::default())
                .configure(client::_add_routes),
        );
}
