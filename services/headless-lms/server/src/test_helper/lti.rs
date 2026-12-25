//! The harness of the LTI route tests: the real routes, a browser for each user, and two common scenes.
//! Anything that one test needs alone stays in that test.
//!
//! ```ignore
//! let app = TestApp::new().await;
//! let scene = ToolExercise::insert().await;
//! let learner = app.browser(scene.learner).await;
//! let (action, login) = learner.send(scene.launch()).await.form();
//! let other = app.browser(someone_else).await;
//! other.send(scene.launch()).await.refusal(LtiErrorCode::TargetNotFound).await;
//! ```

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::net::Ipv6Addr;
use std::rc::Rc;

use actix_http::Request;
use actix_session::{SessionMiddleware, storage::CookieSessionStore};
use actix_web::cookie::{Cookie, Key, time::Duration as CookieDuration};
use actix_web::http::{StatusCode, header};
use actix_web::test::{self, TestRequest};
use actix_web::{App, body, web};
use futures::future::LocalBoxFuture;
use headless_lms_base::config::ApplicationConfiguration;
use headless_lms_lti::keys::{JwksClient, LtiSigner};
use headless_lms_lti::state::LtiStateStore;
use headless_lms_lti::{LtiErrorCode, LtiTarget};
use headless_lms_models as models;
use headless_lms_models::course_instance_enrollments::NewCourseInstanceEnrollment;
use headless_lms_models::lti::lti_launches::{self, LtiLaunch, LtiLaunchFilters, LtiLaunchOutcome};
use headless_lms_models::lti::lti_tool_deployments::{self, LtiToolDeploymentScope};
use headless_lms_models::lti::lti_tool_notices::{self, LtiToolNoticeContent};
use headless_lms_models::lti::lti_tool_registrations::{
    self, LtiToolRegistration, NewLtiToolRegistration,
};
use headless_lms_models::lti::lti_tool_resource_links::LtiToolResourceLink;
use headless_lms_models::lti::{
    LtiRegistrationState, LtiRole, lti_exam_publications, lti_user_links,
};
use headless_lms_models::prelude::PKeyPolicy;
pub use headless_lms_models::test_helper::{LtiToolChange, a_tool};
use headless_lms_models::test_helper::{
    insert_lti_platform_registration, insert_lti_test_exam, insert_lti_tool_exercise_link,
    insert_opened_lti_platform_link, use_lti_tool_in_exercise,
};
use headless_lms_utils::cache::Cache;
use headless_lms_utils::safe_fetch::AllowedTargets;
use headless_lms_utils::strings::decode_html_entities;
use serde::de::DeserializeOwned;
use serde_json::Value;
use sqlx::postgres::PgConnectOptions;
use sqlx::{Connection, PgConnection, PgPool};
use uuid::Uuid;

use super::{
    IsolatedConn, connected_test_cache, init_app_conf, insert_data, isolated_database_url,
    test_login,
};

/// Where the app of these tests is.
pub const SITE: &str = "http://project-331.local";

/// What a notice about a tool with every setting on says.
pub const EVERYTHING: LtiToolNoticeContent = LtiToolNoticeContent {
    shows_name: true,
    shows_email: true,
    shows_link: true,
};

/// The inputs of a form.
pub type Fields = BTreeMap<String, String>;

type Routes = Rc<dyn Fn(Request) -> LocalBoxFuture<'static, Answer>>;

/// The real controller tree on the isolated database and the Redis of the tests.
pub struct TestApp {
    pub pool: PgPool,
    pub store: LtiStateStore,
    pub signer: web::Data<LtiSigner>,
    routes: Routes,
}

impl TestApp {
    pub async fn new() -> Self {
        Self::with_cache(connected_test_cache().await).await
    }

    /// Such as one that cannot be reached.
    pub async fn with_cache(cache: Cache) -> Self {
        Self::with(init_app_conf().unwrap(), cache).await
    }

    pub async fn with(app_conf: ApplicationConfiguration, cache: Cache) -> Self {
        let pool = PgPool::connect(&isolated_database_url().await)
            .await
            .unwrap();
        Self::with_pool(app_conf, cache, pool).await
    }

    /// Gives up soon on a locked row, so that a test can make one write fail by locking its row.
    pub async fn with_lock_timeout() -> Self {
        let options: PgConnectOptions = isolated_database_url().await.parse().unwrap();
        let pool = PgPool::connect_with(options.options([("lock_timeout", "500ms")]))
            .await
            .unwrap();
        Self::with_pool(init_app_conf().unwrap(), connected_test_cache().await, pool).await
    }

    async fn with_pool(app_conf: ApplicationConfiguration, cache: Cache, pool: PgPool) -> Self {
        let app_conf = web::Data::new(app_conf);
        let signer = LtiSigner::from_config(&app_conf.lti_configuration).unwrap();
        let signer = web::Data::new(signer);
        let store = LtiStateStore::new(cache.clone());
        // For the key set of a test server.
        let jwks = JwksClient::new(cache.clone(), AllowedTargets::AlsoLocal);
        let session = SessionMiddleware::builder(CookieSessionStore::default(), Key::generate());
        let service = test::init_service(
            App::new()
                .app_data(app_conf.clone())
                .app_data(web::Data::new(pool.clone()))
                .app_data(web::Data::new(cache))
                .app_data(web::Data::new(store.clone()))
                .app_data(signer.clone())
                .app_data(web::Data::new(jwks))
                .route("/test-login/{user_id}", web::post().to(test_login))
                .service(web::scope("/api/v0").configure(|cfg| {
                    crate::controllers::configure_controllers(cfg, app_conf.clone())
                }))
                .wrap(session.cookie_secure(false).build()),
        )
        .await;
        let service = Rc::new(service);
        let routes: Routes = Rc::new(move |request| {
            let service = service.clone();
            Box::pin(async move {
                let path = request.path().to_string();
                let response = test::call_service(&*service, request).await;
                let (_, response) = response.into_parts();
                Answer {
                    path,
                    status: response.status(),
                    headers: response.headers().clone(),
                    cookies: response.cookies().map(Cookie::into_owned).collect(),
                    body: {
                        let bytes = body::to_bytes(response.into_body()).await;
                        String::from_utf8(bytes.ok().unwrap().to_vec()).unwrap()
                    },
                }
            })
        });
        Self {
            pool,
            store,
            signer,
            routes,
        }
    }

    /// Where the user is signed in.
    pub async fn browser(&self, user_id: Uuid) -> Browser {
        let browser = self.guest();
        let request = TestRequest::post().uri(&format!("/test-login/{user_id}"));
        assert_eq!(browser.send(request).await.status, StatusCode::OK);
        browser
    }

    /// Where nobody is signed in.
    pub fn guest(&self) -> Browser {
        Browser {
            routes: self.routes.clone(),
            cookies: RefCell::default(),
            address: Ipv6Addr::from(Uuid::new_v4().as_u128()),
        }
    }

    /// Opens a tool past both steps of the login, and returns the claims the tool gets.
    pub async fn open_tool(&self, browser: &Browser, launch: TestRequest) -> Value {
        let (_, login) = browser.send(launch).await.form();
        self.claims_in(&browser.authorize(&login).await.form().1)
    }

    /// What we signed in the `id_token` of a form.
    pub fn claims_in(&self, form: &Fields) -> Value {
        let token = form["id_token"].as_str().into();
        self.signer.verify(&token).unwrap().into_value()
    }

    /// What the launch log says of the user's changes to a publication, oldest first.
    pub async fn logged_changes(
        &self,
        target: LtiTarget,
        user: Uuid,
        registration: Uuid,
    ) -> Vec<String> {
        let filters = LtiLaunchFilters {
            user_id: Some(user),
            registration_id: Some(registration),
            ..Default::default()
        };
        let mut conn = self.pool.acquire().await.unwrap();
        let mut rows = lti_launches::get_page(&mut conn, &filters, 100, 0)
            .await
            .unwrap();
        let target = target.to_string();
        rows.retain(|row| row.target.as_ref() == Some(&target));
        assert!(rows.iter().all(|row| row.message_type.is_none()));
        let details = rows.into_iter().rev().filter_map(|row| row.error_detail);
        details.collect()
    }
}

/// What [`a_tool`] sends to the auth endpoint after a login initiation.
pub fn auth_parameters(login: &Fields) -> Fields {
    [
        ("client_id", login["client_id"].as_str()),
        ("redirect_uri", &a_tool().redirect_uris[0]),
        ("response_type", "id_token"),
        ("response_mode", "form_post"),
        ("scope", "openid"),
        ("prompt", "none"),
        ("nonce", "the-nonce"),
        ("login_hint", &login["login_hint"]),
        ("lti_message_hint", &login["lti_message_hint"]),
        ("state", "the state & more"),
    ]
    .map(|(name, value)| (name.to_string(), value.to_string()))
    .into()
}

pub fn auth_request(parameters: &Fields) -> TestRequest {
    TestRequest::post()
        .uri("/api/v0/lti/platform/auth")
        .set_form(parameters)
}

/// Keeps its cookies, and sends each only to its path. Has an address of its own, because quotas are shared by the whole process.
pub struct Browser {
    routes: Routes,
    cookies: RefCell<Vec<Cookie<'static>>>,
    pub address: Ipv6Addr,
}

impl Browser {
    pub async fn send(&self, request: TestRequest) -> Answer {
        let mut request = request.peer_addr((self.address, 443).into()).to_request();
        for cookie in self.cookies.borrow().iter() {
            if is_sent_to(cookie, request.path()) {
                let cookie = cookie.stripped().encoded().to_string();
                let headers = request.headers_mut();
                headers.append(header::COOKIE, cookie.parse().unwrap());
            }
        }
        let answer = (self.routes)(request).await;
        let mut kept = self.cookies.borrow_mut();
        for cookie in &answer.cookies {
            kept.retain(|earlier| earlier.name() != cookie.name());
            if cookie.max_age() != Some(CookieDuration::ZERO) {
                kept.push(cookie.clone());
            }
        }
        drop(kept);
        answer
    }

    /// Sends what [`a_tool`] does after a login initiation.
    pub async fn authorize(&self, login: &Fields) -> Answer {
        self.send(auth_request(&auth_parameters(login))).await
    }

    /// The value of a cookie that the browser has now.
    pub fn cookie(&self, name: &str) -> Option<String> {
        let cookies = self.cookies.borrow();
        let cookie = cookies.iter().find(|cookie| cookie.name() == name)?;
        Some(cookie.value().to_string())
    }
}

/// As browsers match the cookie's path.
fn is_sent_to(cookie: &Cookie<'_>, path: &str) -> bool {
    let allowed = cookie.path().unwrap_or("/");
    path.strip_prefix(allowed)
        .is_some_and(|rest| rest.is_empty() || allowed.ends_with('/') || rest.starts_with('/'))
}

/// A response with its body read.
pub struct Answer {
    path: String,
    pub status: StatusCode,
    pub headers: header::HeaderMap,
    pub cookies: Vec<Cookie<'static>>,
    pub body: String,
}

impl Answer {
    /// The `action` and the hidden inputs of the page's form.
    #[track_caller]
    pub fn form(&self) -> (String, Fields) {
        assert_eq!(self.status, StatusCode::OK, "{}", self.body);
        let unescape = |text: &str| decode_html_entities(text).into_owned();
        let form = regex::Regex::new(r#"<form method="post" action="([^"]*)">"#).unwrap();
        let input =
            regex::Regex::new(r#"<input type="hidden" name="([^"]*)" value="([^"]*)">"#).unwrap();
        let form = form.captures(&self.body).expect("a page with a form");
        let fields = input
            .captures_iter(&self.body)
            .map(|input| (unescape(&input[1]), unescape(&input[2])))
            .collect();
        (unescape(&form[1]), fields)
    }

    #[track_caller]
    pub fn json<T: DeserializeOwned>(&self) -> T {
        assert_eq!(self.status, StatusCode::OK, "{}", self.body);
        serde_json::from_str(&self.body).unwrap()
    }

    /// Checks that this refuses with the code and has no form. Returns the launch log row that the
    /// error page, or the redirect to it, refers to.
    pub async fn refusal(&self, code: LtiErrorCode) -> LtiLaunch {
        let location = self.headers.get(header::LOCATION);
        let (shown, reference) = match location.map(|location| location.to_str().unwrap()) {
            Some(location) => {
                let pattern = r"/lti/continue\?error=([^&]*)&reference=([^&]*)";
                captured(pattern, location)
            }
            None => {
                assert!(self.status.is_client_error(), "{}", self.body);
                assert!(!self.body.contains("<script"));
                let pattern = r"(?s)Error code: <code>([^<]*)</code>.*Reference: <code>([^<]*)<";
                captured(pattern, &self.body)
            }
        };
        assert_eq!(shown, code.as_str());
        let mut conn = IsolatedConn::init().await;
        let mut tx = conn.begin().await;
        let row = lti_launches::get_by_id(tx.as_mut(), reference.parse().unwrap())
            .await
            .unwrap();
        let role = if self.path.starts_with("/api/v0/lti/platform/") {
            LtiRole::Platform
        } else {
            LtiRole::Tool
        };
        assert_eq!(row.role, role);
        assert_eq!(row.outcome, LtiLaunchOutcome::Rejected);
        assert_eq!(row.error_code.as_deref(), Some(code.as_str()));
        assert_eq!(row.claims, None);
        row
    }
}

/// The two groups of the pattern.
fn captured(pattern: &str, text: &str) -> (String, String) {
    let captures = regex::Regex::new(pattern).unwrap().captures(text);
    let captures = captures.unwrap_or_else(|| panic!("no refusal: {text}"));
    (captures[1].to_string(), captures[2].to_string())
}

/// To the isolated database, outside any transaction.
pub async fn connection() -> PgConnection {
    PgConnection::connect(&isolated_database_url().await)
        .await
        .unwrap()
}

/// Makes the change in the isolated database.
pub async fn commit_change(change: LtiToolChange) {
    change.apply(&mut connection().await).await.unwrap();
}

/// We open a tool: an exercise with a tool, in an open course that the learner takes. The learner has
/// seen the notice about the tool.
pub struct ToolExercise {
    pub learner: Uuid,
    pub course: Uuid,
    pub exercise: Uuid,
    pub tool: LtiToolRegistration,
    pub link: LtiToolResourceLink,
}

impl ToolExercise {
    pub async fn insert() -> Self {
        Self::insert_with(a_tool()).await
    }

    /// With another tool, such as `NewLtiToolRegistration { share_name: true, ..a_tool() }`.
    pub async fn insert_with(tool: NewLtiToolRegistration) -> Self {
        let mut conn = IsolatedConn::init().await;
        let mut tx = conn.begin().await;
        insert_data!(tx: tx; user: learner, org: org, course: course, instance: instance, course_module: _module, chapter: chapter, page: _page, exercise: exercise, slide: _slide, task: task);
        models::course_instance_enrollments::insert_enrollment_and_set_as_current(
            tx.as_mut(),
            NewCourseInstanceEnrollment {
                user_id: learner,
                course_id: course,
                course_instance_id: instance.id,
            },
        )
        .await
        .unwrap();
        let client_id = Uuid::new_v4().to_string();
        let active = LtiRegistrationState::Active;
        let tool = lti_tool_registrations::insert(
            tx.as_mut(),
            PKeyPolicy::Generate,
            &client_id,
            active,
            &tool,
        )
        .await
        .unwrap();
        let scope = LtiToolDeploymentScope::Course(course);
        lti_tool_deployments::insert(tx.as_mut(), PKeyPolicy::Generate, tool.id, scope)
            .await
            .unwrap();
        use_lti_tool_in_exercise(tx.as_mut(), exercise).await;
        models::exercise_tasks::edit_for_testing(tx.as_mut(), task, |it| {
            it.exercise_type = models::exercises::LTI_TOOL_EXERCISE_TYPE.to_string();
        })
        .await
        .unwrap();
        let link =
            insert_lti_tool_exercise_link(tx.as_mut(), tool.id, course, Some(exercise)).await;
        lti_tool_notices::record(tx.as_mut(), learner, tool.id, EVERYTHING)
            .await
            .unwrap();
        tx.commit().await;
        Self {
            learner,
            course,
            exercise,
            tool,
            link,
        }
    }

    /// Opens the tool from the exercise.
    pub fn launch(&self) -> TestRequest {
        let exercise = self.exercise;
        TestRequest::get().uri(&format!("/api/v0/lti/platform/launch/exercise/{exercise}"))
    }
}

/// A platform opens us: an exam published to a platform, and a learner with a linked account who has
/// opened it from there.
pub struct OpenedLink {
    pub learner: Uuid,
    pub organization: Uuid,
    pub registration_id: Uuid,
    pub exam: Uuid,
    /// The `lti_platform_resource_links` row.
    pub link: Uuid,
    pub sub: &'static str,
}

impl OpenedLink {
    pub async fn insert() -> Self {
        let mut conn = IsolatedConn::init().await;
        let mut tx = conn.begin().await;
        insert_data!(tx: tx; user: learner, org: organization);
        let registration_id = insert_lti_platform_registration(tx.as_mut()).await.id;
        let exam = insert_lti_test_exam(tx.as_mut(), organization).await;
        lti_exam_publications::upsert(tx.as_mut(), exam, registration_id, true)
            .await
            .unwrap();
        let sub = "7";
        lti_user_links::insert(tx.as_mut(), registration_id, &sub.into(), learner)
            .await
            .unwrap();
        let target = LtiTarget::Exam(exam);
        let link =
            insert_opened_lti_platform_link(tx.as_mut(), registration_id, target, &[learner]).await;
        tx.commit().await;
        Self {
            learner,
            organization,
            registration_id,
            exam,
            link,
            sub,
        }
    }
}

#[actix_web::test]
async fn a_scene_opens_in_a_browser() {
    let app = TestApp::new().await;
    let scene = ToolExercise::insert().await;
    let learner = app.browser(scene.learner).await;
    let (action, login) = learner.send(scene.launch()).await.form();
    assert_eq!(action, scene.tool.login_url);
    assert_eq!(login["client_id"], scene.tool.client_id);
    let signed_out = app.guest().send(scene.launch()).await;
    assert!(signed_out.body.contains("not_signed_in"));

    let scene = OpenedLink::insert().await;
    let learner = app.browser(scene.learner).await;
    let own_links = TestRequest::get().uri("/api/v0/main-frontend/lti/user-links");
    let own_links: Value = learner.send(own_links).await.json();
    assert_eq!(own_links.as_array().unwrap().len(), 1);
}
