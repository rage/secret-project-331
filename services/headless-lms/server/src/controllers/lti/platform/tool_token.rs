//! The `LtiToolToken` extractor: a tool's access token and its scopes.

use actix_web::FromRequest;
use actix_web::dev::Payload;
use actix_web::http::header;
use futures_util::{FutureExt, future::LocalBoxFuture};
use headless_lms_base::config::ApplicationConfiguration;
use headless_lms_lti::platform::token;
use models::library::oauth::bearer::bearer_token;
use secrecy::SecretString;

use crate::domain::error::OAuthErrorCode;
use crate::domain::oauth::helpers::{oauth_error, oauth_invalid_token};
use crate::domain::rate_limit_middleware_builder::EndpointLimiters;
use crate::prelude::*;

/// A valid access token of an active tool, from `Authorization: Bearer`. Any other request gets a
/// 401.
///
/// It says who calls, not what they may touch: check the scope with [`Self::require_scope`], and
/// that the addressed course or line item belongs to [`Self::tool_registration_id`].
#[derive(Debug, Clone)]
pub struct LtiToolToken {
    tool_registration_id: Uuid,
    scopes: Vec<String>,
}

impl LtiToolToken {
    /// The `lti_tool_registrations` row.
    pub fn tool_registration_id(&self) -> Uuid {
        self.tool_registration_id
    }

    /// A 403 unless the token has `scope`, one of the constants in `protocol::ags`.
    pub fn require_scope(&self, scope: &str) -> Result<(), ControllerError> {
        if self.scopes.iter().any(|granted| granted == scope) {
            Ok(())
        } else {
            Err(oauth_error(
                OAuthErrorCode::InsufficientScope,
                "The access token does not have the required scope",
                None,
                None,
            ))
        }
    }
}

/// Counts a request against the tool's quota, whatever address it calls from. A 429 with
/// `Retry-After` when the quota is used up.
pub(super) fn check_tool_limit(
    limits: &EndpointLimiters,
    tool_registration_id: Uuid,
) -> Result<(), ControllerError> {
    limits
        .check_key(tool_registration_id.to_string())
        .map_err(|retry_after| ControllerError::too_many_requests(retry_after, "Too many requests"))
}

impl FromRequest for LtiToolToken {
    type Error = ControllerError;
    type Future = LocalBoxFuture<'static, Result<Self, ControllerError>>;

    fn from_request(req: &HttpRequest, _payload: &mut Payload) -> Self::Future {
        let pool = req.app_data::<web::Data<PgPool>>().cloned();
        let app_conf = req
            .app_data::<web::Data<ApplicationConfiguration>>()
            .cloned();
        let bearer = req
            .headers()
            .get(header::AUTHORIZATION)
            .and_then(|value| value.to_str().ok())
            .and_then(bearer_token)
            .map(SecretString::from);

        async move {
            let (Some(pool), Some(app_conf)) = (pool, app_conf) else {
                return Err(controller_err!(
                    InternalServerError,
                    "Missing application data".to_string()
                ));
            };
            let bearer = bearer.ok_or_else(|| oauth_invalid_token("Missing bearer token"))?;
            let mut conn = pool.acquire().await?;
            let hmac_key = &app_conf.oauth_server_configuration.oauth_token_hmac_key;
            let token = token::find(&mut conn, &bearer, hmac_key)
                .await?
                .ok_or_else(|| oauth_invalid_token("The access token is not valid"))?;
            Ok(Self {
                tool_registration_id: token.lti_tool_registration_id,
                scopes: token.scopes,
            })
        }
        .boxed_local()
    }
}

#[cfg(test)]
mod tests {
    use actix_web::http::StatusCode;
    use actix_web::{App, test};
    use chrono::Duration;
    use headless_lms_lti::protocol::ags::{SCOPE_LINE_ITEM_READONLY, SCOPE_SCORE};
    use models::library::oauth::token_digest_sha256;
    use models::lti::{LtiRegistrationState, lti_access_tokens, lti_tool_registrations};
    use models::test_helper::{edit_lti_tool_registration, insert_lti_tool_registration};
    use secrecy::ExposeSecret;

    use super::*;
    use crate::test_helper::*;

    async fn needs_score(token: LtiToolToken) -> ControllerResult<String> {
        token.require_scope(SCOPE_SCORE)?;
        skip_authorize().authorized_ok(token.tool_registration_id().to_string())
    }

    #[actix_web::test]
    async fn only_a_live_token_of_an_active_tool_with_the_scope_gets_through() {
        let app_conf = init_app_conf().unwrap();
        let hmac_key = app_conf
            .oauth_server_configuration
            .oauth_token_hmac_key
            .clone();
        let mut conn = IsolatedConn::init().await;
        let mut tx = conn.begin().await;
        let tool = insert_lti_tool_registration(tx.as_mut()).await.id;
        let removed_tool = insert_lti_tool_registration(tx.as_mut()).await.id;
        let narrowed_tool = insert_lti_tool_registration(tx.as_mut()).await.id;
        let score = [SCOPE_SCORE.to_string()];
        let other = [SCOPE_LINE_ITEM_READONLY.to_string()];
        let good = token::issue(tx.as_mut(), tool, &score, &hmac_key)
            .await
            .unwrap();
        let narrow = token::issue(tx.as_mut(), tool, &other, &hmac_key)
            .await
            .unwrap();
        let removed = token::issue(tx.as_mut(), removed_tool, &score, &hmac_key)
            .await
            .unwrap();
        lti_tool_registrations::delete(tx.as_mut(), removed_tool)
            .await
            .unwrap();
        let narrowed = token::issue(tx.as_mut(), narrowed_tool, &score, &hmac_key)
            .await
            .unwrap();
        // The narrowed tool was allowed the scope when its token was issued.
        for (tool, allowed) in [
            (tool, vec![SCOPE_SCORE, SCOPE_LINE_ITEM_READONLY]),
            (narrowed_tool, vec![SCOPE_LINE_ITEM_READONLY]),
        ] {
            edit_lti_tool_registration(tx.as_mut(), tool, |it| {
                it.allowed_scopes = allowed.into_iter().map(str::to_string).collect();
            })
            .await;
        }
        let inactive_tool = insert_lti_tool_registration(tx.as_mut()).await.id;
        let inactive = token::issue(tx.as_mut(), inactive_tool, &score, &hmac_key)
            .await
            .unwrap();
        let state = LtiRegistrationState::Inactive;
        lti_tool_registrations::set_state(tx.as_mut(), inactive_tool, state)
            .await
            .unwrap();
        let expired = Uuid::new_v4().to_string();
        lti_access_tokens::insert(
            tx.as_mut(),
            &token_digest_sha256(&expired, &hmac_key),
            tool,
            &score,
            Utc::now() - Duration::seconds(1),
        )
        .await
        .unwrap();
        tx.commit().await;

        let pool = PgPool::connect(&isolated_database_url().await)
            .await
            .unwrap();
        let app = test::init_service(
            App::new()
                .app_data(web::Data::new(pool))
                .app_data(web::Data::new(app_conf))
                .route("/", web::get().to(needs_score)),
        )
        .await;
        for (name, authorization, status, error) in [
            ("none", None, 401, "invalid_token"),
            (
                "basic",
                Some(format!("Basic {}", good.expose_secret())),
                401,
                "invalid_token",
            ),
            ("unknown", Some("Bearer x".into()), 401, "invalid_token"),
            (
                "expired",
                Some(format!("Bearer {expired}")),
                401,
                "invalid_token",
            ),
            (
                "removed",
                Some(format!("Bearer {}", removed.expose_secret())),
                401,
                "invalid_token",
            ),
            (
                "inactive",
                Some(format!("Bearer {}", inactive.expose_secret())),
                401,
                "invalid_token",
            ),
            (
                "narrowed",
                Some(format!("Bearer {}", narrowed.expose_secret())),
                403,
                "insufficient_scope",
            ),
            (
                "narrow",
                Some(format!("Bearer {}", narrow.expose_secret())),
                403,
                "insufficient_scope",
            ),
        ] {
            let mut request = test::TestRequest::get().uri("/");
            if let Some(authorization) = authorization {
                request = request.insert_header((header::AUTHORIZATION, authorization));
            }
            let response = test::call_service(&app, request.to_request()).await;
            assert_eq!(response.status().as_u16(), status, "{name}");
            assert!(response.headers().contains_key(header::WWW_AUTHENTICATE));
            let body: serde_json::Value = test::read_body_json(response).await;
            assert_eq!(body["error"], error, "{name}");
        }
        let request = test::TestRequest::get()
            .uri("/")
            .insert_header((
                header::AUTHORIZATION,
                format!("Bearer {}", good.expose_secret()),
            ))
            .to_request();
        let response = test::call_service(&app, request).await;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(test::read_body(response).await, tool.to_string());
    }
}
