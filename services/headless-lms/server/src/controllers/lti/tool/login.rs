//! OIDC login initiation by a platform.
//!
//! Registers `GET` and `POST /login`.

use actix_web::http::header::{CACHE_CONTROL, ContentType, LOCATION};
use headless_lms_lti::LtiResult;
use headless_lms_lti::audit::LaunchLog;
use headless_lms_lti::state::LtiStateStore;
use headless_lms_lti::tool::launch::{LoginRequest, start_login};
use headless_lms_utils::secret_string::expose_option;
use headless_lms_utils::strings::escape_html;
use models::lti::LtiRole;
use secrecy::SecretString;

use super::deep_link;
use super::launch::{LAUNCH_PATH, per_ip_limit, refuse, set_state_cookie};
use crate::controllers::lti::html;
use crate::controllers::lti::page_texts::PageTexts;
use crate::prelude::*;

/// Registered at the platform as the login initiation URL.
/// Skips the global rate limit, so it needs `per_ip_limit`.
pub const LOGIN_PATH: &str = "/api/v0/lti/tool/login";

/// Where the platform opened the launch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Placement {
    Window,
    Frame,
    /// Older Safari, and plain HTTP: the browser does not say.
    Unknown,
}

impl Placement {
    pub(super) fn of(request: &HttpRequest) -> Self {
        match request.headers().get("sec-fetch-dest") {
            Some(destination) if destination == "document" => Self::Window,
            Some(_) => Self::Frame,
            None => Self::Unknown,
        }
    }
}

/**
GET and POST `/api/v0/lti/tool/login` - The first step of a launch: remembers the login in this
browser and sends it to the platform, which answers to `launch`.

A framed login is not started. It gets a button that repeats the request in a new window, because
browsers drop our cookies in another site's frame and our pages refuse to be framed.
*/
#[instrument(skip_all)]
async fn login(
    request: HttpRequest,
    parameters: Result<
        web::Either<web::Form<LoginRequest>, web::Query<LoginRequest>>,
        actix_web::Error,
    >,
    pool: web::Data<PgPool>,
    store: web::Data<LtiStateStore>,
    app_conf: web::Data<ApplicationConfiguration>,
) -> ControllerResult<HttpResponse> {
    let token = skip_authorize();
    // An unreadable request is refused like one without an issuer, so it is logged too.
    let parameters = match parameters {
        Ok(web::Either::Left(form)) => form.into_inner(),
        Ok(web::Either::Right(query)) => query.into_inner(),
        Err(_) => LoginRequest::default(),
    };
    if Placement::of(&request) == Placement::Frame {
        return token.authorized_ok(button_page(
            PageTexts::of(&request),
            &parameters,
            None,
            &app_conf,
        ));
    }
    let mut log = LaunchLog::new(LtiRole::Tool);
    let response = match start(&request, &pool, &store, &app_conf, &parameters, &mut log).await {
        Ok((mut response, state)) => {
            set_state_cookie(&mut response, &state, &app_conf)?;
            response
        }
        Err(error) => refuse(&request, &pool, &log, None, &error).await,
    };
    token.authorized_ok(response)
}

/// Returns the answer and the state that its cookie must hold.
async fn start(
    request: &HttpRequest,
    pool: &PgPool,
    store: &LtiStateStore,
    app_conf: &ApplicationConfiguration,
    parameters: &LoginRequest,
    log: &mut LaunchLog,
) -> LtiResult<(HttpResponse, SecretString)> {
    let launch_url = app_conf.public_url(LAUNCH_PATH);
    let login = start_login(pool, store, parameters, &launch_url, log).await?;
    let response = if Placement::of(request) == Placement::Unknown {
        button_page(
            PageTexts::of(request),
            parameters,
            Some(&login.redirect),
            app_conf,
        )
    } else {
        HttpResponse::SeeOther()
            .insert_header((LOCATION, login.redirect.as_str()))
            .insert_header((CACHE_CONTROL, "no-store"))
            .finish()
    };
    Ok((response, login.state))
}

/// The page for a login that is or may be framed. Only the picker's window keeps its opener.
fn button_page(
    texts: &PageTexts,
    parameters: &LoginRequest,
    redirect: Option<&Url>,
    app_conf: &ApplicationConfiguration,
) -> HttpResponse {
    if deep_link::is_picker_login(parameters, app_conf) {
        deep_link::relay_page(texts, parameters, redirect)
    } else {
        break_out_page(texts, parameters, redirect)
    }
}

/// A button that repeats the login in a new window, which gets no opener and so no `from_frame`. With
/// `redirect`, a script first goes there if the page turns out not to be framed.
fn break_out_page(
    texts: &PageTexts,
    parameters: &LoginRequest,
    redirect: Option<&Url>,
) -> HttpResponse {
    let inputs = html::hidden_inputs(
        [
            ("iss", parameters.iss.as_deref()),
            ("client_id", parameters.client_id.as_deref()),
            ("login_hint", expose_option(&parameters.login_hint)),
            (
                "lti_message_hint",
                expose_option(&parameters.lti_message_hint),
            ),
        ]
        .into_iter()
        .filter_map(|(name, value)| Some((name, value?))),
    );
    let script = redirect
        .map(|redirect| {
            format!(
                r#"<a id="next" href="{}" hidden></a>
<script>if (window.top === window.self) location.replace(document.getElementById("next").href)</script>"#,
                escape_html(redirect.as_str())
            )
        })
        .unwrap_or_default();
    let [explanation, button, reload] = [
        texts.opens_in_new_window,
        texts.open_in_new_window,
        texts.reload_course,
    ]
    .map(escape_html);
    let body = format!(
        r#"{script}
<form method="post" action="{LOGIN_PATH}" target="_blank" rel="noopener">{inputs}
<p>{explanation}</p>
<button>{button}</button>
<p>{reload}</p>
</form>"#
    );
    HttpResponse::Ok()
        .insert_header(ContentType::html())
        .insert_header((CACHE_CONTROL, "no-store"))
        .body(html::document(
            &html::language_attributes(texts.language, texts.is_right_to_left),
            &button,
            html::STYLE,
            &body,
        ))
}

/**
Add a route for each controller in this module.

The name starts with an underline in order to appear before other functions in the module documentation.

We add the routes by calling the route method instead of using the route annotations because this method preserves the function signatures for documentation.
*/
pub fn _add_routes(cfg: &mut ServiceConfig) {
    cfg.service(
        web::resource("/login")
            .wrap(per_ip_limit())
            .route(web::get().to(login))
            .route(web::post().to(login)),
    );
}
