//! This app's public keys, the same set under both roles.

use actix_web::http::header::CACHE_CONTROL;
use headless_lms_lti::keys::LtiSigner;

use crate::prelude::*;

/**
GET `/api/v0/lti/tool/jwks.json` and `/api/v0/lti/platform/jwks.json` - The keys that verify our LTI
messages, as an RFC 7517 key set.
*/
#[instrument(skip_all)]
async fn get_jwks(signer: web::Data<LtiSigner>) -> ControllerResult<HttpResponse> {
    skip_authorize().authorized_ok(
        HttpResponse::Ok()
            // Short, so that a key published before a rotation is soon known everywhere.
            .insert_header((CACHE_CONTROL, "public, max-age=300"))
            .json(signer.public_keys()),
    )
}

/// For the scope of each role.
pub fn _add_routes(cfg: &mut ServiceConfig) {
    cfg.route("/jwks.json", web::get().to(get_jwks));
}

#[cfg(test)]
mod tests {
    use super::*;
    use actix_web::{App, test};
    use headless_lms_base::config::LtiConfiguration;

    use crate::controllers::configure_controllers;
    use crate::test_helper::init_app_conf;

    #[actix_web::test]
    async fn each_role_that_is_on_publishes_the_signing_key() {
        let signer =
            web::Data::new(LtiSigner::from_config(&LtiConfiguration::mock_conf()).unwrap());
        let keys = serde_json::to_value(signer.public_keys()).unwrap();
        for tools_enabled in [true, false] {
            let mut app_conf = init_app_conf().unwrap();
            app_conf.lti_configuration.tools_enabled = tools_enabled;
            let app_conf = web::Data::new(app_conf);
            let app = test::init_service(
                App::new()
                    .app_data(signer.clone())
                    .configure(|cfg| configure_controllers(cfg, app_conf)),
            )
            .await;
            for (uri, is_mounted) in [
                ("/lti/tool/jwks.json", true),
                ("/lti/platform/jwks.json", tools_enabled),
            ] {
                let request = test::TestRequest::get().uri(uri).to_request();
                let response = test::call_service(&app, request).await;
                assert_eq!(response.status().is_success(), is_mounted, "{uri}");
                if is_mounted {
                    let body: serde_json::Value = test::read_body_json(response).await;
                    assert_eq!(body, keys, "{uri}");
                }
            }
        }
    }
}
