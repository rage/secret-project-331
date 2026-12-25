/*!
Mock LTI platform: a stand-in for the platforms that launch this app.

Mounted at `/api/v0/mock-lti-platform` only when `TEST_MODE` and `LTI_ENABLED` are both on. State is
in memory, shared by the server's workers and lost on restart.

Everything a test sets or reads belongs to a `session`, an id of letters, digits, `-` and `_` that
the test picks. The session is part of the service URLs in the launch claims, so parallel tests with
their own sessions do not disturb each other. Users are linked per registration and `sub`, so a test
also needs its own `sub`s.

# Launching

- `GET launch`: starts a third-party login at this app's `/api/v0/lti/tool/login`. Only `session` is
  required:
  - `client_id`: [`CLIENT_ID`] by default. [`JWKS_CLIENT_ID`] has a key set URL instead of a PEM.
    [`FAILING_CLIENT_ID`] is for faults that repeat: five in a row pause the whole registration.
  - `sub`: the user; an anonymous launch without it.
  - `target`: the `target` custom parameter, such as `exam:<id>`.
  - `roles`: comma-separated, bare names or URIs; `Learner` by default.
  - `message_type`: `LtiResourceLinkRequest` by default.
  - `resource_link_id` (`link-<session>`), `context_id` (`context-<session>`), `context_title`,
    `resource_link_title` (left out by default).
  - `name`, `given_name`, `family_name`, `email`, `return_url`: left out by default.
  - `login_method=post`: post the login from a form instead of redirecting.
  - `fault`: what is wrong with the `id_token`.
- `GET` and `POST auth`: the OIDC authorization endpoint. Answers 400 to a request a real platform
  would refuse. Otherwise returns a form that posts `id_token` and `state` to our launch URL.
- `GET jwks.json`: the key that signs the `id_token`s.

`fault` is `bad_signature`, or `expired` for a token that expired ten minutes ago. To send the same token
twice, post what `last-launch` returns to its `redirect_uri` again.

# Services

- `POST token`: `client_credentials` with an assertion signed by our tool key.
- `GET ags/{session}/lineitems` and `lineitems/{id}`. A launch creates the line item of its resource link.
- `POST ags/{session}/lineitems/{id}/scores`: 409 if the timestamp is not newer than the user's last.
- `POST deep-link-return/{session}`: takes the tool's `LtiDeepLinkingResponse` in the form field
  `JWT`. Answers a page with the heading "Content received", or 400 and records nothing if the
  signature, `aud`, times, message type, version, deployment id or `data` is wrong, or `iss` is not
  the client of the session's last launch.

The `ags` routes need `?type_id=1`, which is in every URL they give out, as on some platforms.

# Control

- `GET control/sessions/{session}/scores`: every score POST, refused ones included, oldest first.
- `GET control/sessions/{session}/last-launch`: the last form of `auth` and its client id.
- `GET control/sessions/{session}/deep-linking-responses`: the claims of the accepted ones, oldest
  first.
- `PUT control/sessions/{session}/faults/{service}`: a [`ServiceFault`](state::ServiceFault) for
  `line_items` or `scores`. An empty object clears it.
- `POST syncer/tick?registration_id=`: sends the score deliveries that are due, of one registration or
  of all.
*/

pub mod ags;
pub mod auth;
pub mod control;
pub mod deep_linking;
pub mod state;
pub mod syncer;
#[cfg(test)]
mod tests;
pub mod token;

use actix_web::web::ServiceConfig;
use headless_lms_base::config::ApplicationConfiguration;

/// Must match `system-tests/src/utils/lti/mockPlatform.ts`, as must the client ids.
pub const ISSUER: &str = "https://mock-lti-platform.test";
/// The registration with a pasted PEM.
pub const CLIENT_ID: &str = "mock-lti-platform-client";
/// The registration with a key set URL.
pub const JWKS_CLIENT_ID: &str = "mock-lti-platform-jwks-client";
/// The registration that a test may make fail for long, which pauses all sending to it.
pub const FAILING_CLIENT_ID: &str = "mock-lti-platform-failing-client";
pub(crate) const CLIENT_IDS: [&str; 3] = [CLIENT_ID, JWKS_CLIENT_ID, FAILING_CLIENT_ID];
/// The deployment id of all.
pub const DEPLOYMENT_ID: &str = "1";
/// The other half of the key that signs `id_token`s, for the seeded registration.
pub const PUBLIC_KEY_PEM: &str = include_str!("test_public_key.pem");

/// An absolute URL of the mock.
pub fn mock_url(app_conf: &ApplicationConfiguration, path: &str) -> String {
    app_conf.public_url(&format!("/api/v0/mock-lti-platform/{path}"))
}

/// Add controllers from all the submodules. They share one scope, so each registers its own paths.
pub fn _add_routes(cfg: &mut ServiceConfig) {
    cfg.configure(ags::_add_routes)
        .configure(auth::_add_routes)
        .configure(control::_add_routes)
        .configure(deep_linking::_add_routes)
        .configure(syncer::_add_routes)
        .configure(token::_add_routes);
}
