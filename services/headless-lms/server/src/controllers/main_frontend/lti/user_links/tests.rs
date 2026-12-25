//! The continue page and the account links, through the real routes. Needs `REDIS_URL` and fails without it.

use actix_web::http::StatusCode;
use actix_web::test::TestRequest;
use headless_lms_lti::audit::LaunchLog;
use headless_lms_lti::protocol::claims::ClaimedIdentity;
use headless_lms_lti::protocol::deep_linking::{DeepLinkingSettings, LTI_RESOURCE_LINK};
use headless_lms_lti::state::{LaunchContent, PendingLaunch};
use headless_lms_lti::{CourseContent, LtiTarget};
use models::courses::Course;
use models::lti::lti_launches::{self, LtiLaunch};
use models::lti::{
    self, LtiRole, lti_course_publications, lti_exam_publications, lti_platform_link_users,
    lti_platform_registrations, lti_user_links,
};
use models::test_helper::{
    insert_lti_platform_registration, insert_lti_platform_resource_link, insert_lti_test_exam,
};
use secrecy::ExposeSecret;
use serde_json::{Value, json};

use super::*;
use crate::test_helper::lti::*;
use crate::test_helper::*;

mod account_links;
mod left_behind;
mod meanwhile;
mod who_may_open;

const API: &str = "/api/v0/main-frontend/lti/user-links";

/// A launch on the continue page, with the cookie of the browser that made it.
#[derive(Clone)]
struct Waiting {
    code: String,
    cookie: Option<Cookie<'static>>,
    /// Its own row in the launch log.
    launch_id: Uuid,
}

impl Waiting {
    /// What the launch endpoint does at the end of a valid launch.
    async fn start(app: &TestApp, launch: &PendingLaunch) -> Self {
        let mut conn = app.pool.acquire().await.unwrap();
        let log = LaunchLog::new(LtiRole::Tool);
        let launch_id = log.record_accepted(&mut conn).await.unwrap();
        let launch = PendingLaunch {
            launch_id,
            ..launch.clone()
        };
        let ticket = app.store.put_pending_launch(&launch).await.unwrap();
        let response = continue_redirect(&ticket, &init_app_conf().unwrap()).unwrap();
        let code = ticket.code.expose_secret().to_string();
        assert_eq!(response.status(), StatusCode::SEE_OTHER);
        // The secret is only in the cookie.
        assert_eq!(
            response.headers().get(header::LOCATION).unwrap(),
            &format!("{CONTINUE_PAGE}?code={code}")
        );
        let cookie = response.cookies().next().unwrap().into_owned();
        assert_eq!(cookie.http_only(), Some(true));
        assert_eq!(cookie.value(), ticket.browser_secret.expose_secret());
        assert!(cookie.value().len() >= 32);
        Self {
            code,
            cookie: Some(cookie),
            launch_id,
        }
    }

    /// The code in a browser that has another value in the cookie, or no cookie.
    fn with_cookie(&self, value: Option<&str>) -> Self {
        let name = launch_cookie_name(&self.code.as_str().into());
        Self {
            cookie: value.map(|value| Cookie::new(name, value.to_string())),
            ..self.clone()
        }
    }

    /// Sends the cookie also after the browser was told to drop it.
    async fn send(&self, browser: &Browser, path: &str, mut body: Value) -> Answer {
        body["code"] = json!(self.code);
        let request = TestRequest::post()
            .uri(&format!("{API}/continue{path}"))
            .set_json(body);
        let answer = browser
            .send(match &self.cookie {
                Some(cookie) => request.cookie(cookie.clone()),
                None => request,
            })
            .await;
        if let Some(cookie) = &self.cookie {
            assert!(cookie.value().is_empty() || !answer.body.contains(cookie.value()));
        }
        answer
    }

    async fn step(&self, browser: &Browser, path: &str, body: Value) -> Value {
        let answer = self.send(browser, path, body).await;
        let step: Value = answer.json();
        let is_over = matches!(
            step["status"].as_str().unwrap(),
            "opened" | "anonymous" | "refused"
        );
        // The browser forgets the launch when it is over, and not before.
        assert_eq!(answer.cookies.len(), usize::from(is_over), "{step}");
        step
    }

    async fn open(&self, browser: &Browser) -> Value {
        self.step(browser, "", json!({})).await
    }

    async fn confirm(&self, browser: &Browser, user_id: Uuid) -> Value {
        self.step(browser, "/confirm", json!({ "user_id": user_id }))
            .await
    }

    /// As the continue page does when nobody is signed in.
    async fn look(&self, browser: &Browser) -> Value {
        self.step(browser, "/signed-out", json!({})).await
    }

    async fn prefill(&self, browser: &Browser) -> Value {
        self.send(browser, "/sign-up-prefill", json!({}))
            .await
            .json()
    }
}

/// Opened, without a way back to the platform.
fn opened(path: &str) -> Value {
    json!({ "status": "opened", "path": path, "return_link": null })
}

/// What a course offers to someone who does not connect an account.
fn reading(path: &str) -> Value {
    json!({ "platform_name": PLATFORM, "path": path, "return_link": null })
}

fn sign_in_only() -> Value {
    json!({ "status": "sign_in", "reading": null })
}

#[track_caller]
fn assert_refused(step: &Value, code: LtiErrorCode) {
    assert_eq!(step["status"], "refused", "{step}");
    assert_eq!(step["error_code"], code.as_str());
}

const PLATFORM: &str = "Mock platform";

/// A published exam with its link in a platform, and two accounts that are not linked to the platform.
struct Fixture {
    learner: Uuid,
    other: Uuid,
    registration_id: Uuid,
    exam_id: Uuid,
    launch: PendingLaunch,
    path: String,
}

impl Fixture {
    async fn insert() -> Self {
        let mut conn = IsolatedConn::init().await;
        let mut tx = conn.begin().await;
        insert_data!(tx: tx; user: learner, :org);
        insert_data!(tx: tx; user: other);
        let registration_id = insert_lti_platform_registration(tx.as_mut()).await.id;
        let exam_id = insert_lti_test_exam(tx.as_mut(), org).await;
        let page = models::pages::NewPage {
            exercises: vec![],
            exercise_slides: vec![],
            exercise_tasks: vec![],
            content: vec![],
            url_path: "/".to_string(),
            title: "Exam".to_string(),
            course_id: None,
            exam_id: Some(exam_id),
            chapter_id: None,
            front_page_of_chapter_id: None,
            content_search_language: None,
            hidden: false,
        };
        models::pages::insert_exam_page(tx.as_mut(), exam_id, page, learner)
            .await
            .unwrap();
        lti_exam_publications::upsert(tx.as_mut(), exam_id, registration_id, true)
            .await
            .unwrap();
        let target = LtiTarget::Exam(exam_id);
        let link = insert_lti_platform_resource_link(tx.as_mut(), registration_id, target).await;
        let organization = models::organizations::get_organization(tx.as_mut(), org)
            .await
            .unwrap();
        tx.commit().await;
        Self {
            learner,
            other,
            registration_id,
            exam_id,
            launch: PendingLaunch {
                launch_id: Uuid::nil(),
                registration_id,
                deployment_id: link.lti_platform_deployment_id,
                sub: "7".try_into().ok(),
                content: LaunchContent::Open {
                    target,
                    resource_link_id: link.id,
                    return_url: None,
                },
                roles: vec![],
                locale: None,
                from_frame: false,
                platform_name: PLATFORM.to_string(),
                identity: ClaimedIdentity {
                    name: Some("Maija Mallikas".into()),
                    ..Default::default()
                },
            },
            path: format!("/org/{}/exams/{exam_id}", organization.slug),
        }
    }

    /// The platform's user asks for content instead.
    fn picker_launch(&self) -> PendingLaunch {
        PendingLaunch {
            content: LaunchContent::Pick(DeepLinkingSettings {
                deep_link_return_url: "https://moodle.example.com/return".to_string(),
                accept_types: vec![LTI_RESOURCE_LINK.to_string()],
                accept_presentation_document_targets: vec![],
                accept_multiple: None,
                accept_lineitem: None,
                data: Some("data".into()),
            }),
            ..self.launch.clone()
        }
    }

    async fn link(&self, sub: &str, user_id: Uuid) -> Uuid {
        let mut conn = connection().await;
        lti_user_links::insert(&mut conn, self.registration_id, &sub.into(), user_id)
            .await
            .unwrap()
            .id
    }

    async fn linked_sub(&self, user_id: Uuid) -> Option<String> {
        let mut conn = connection().await;
        lti_user_links::get_by_registration_and_user(&mut conn, self.registration_id, user_id)
            .await
            .unwrap()
            .map(|link| link.sub.expose_secret().to_string())
    }

    async fn is_eligible(&self, user_id: Uuid) -> bool {
        lti_platform_link_users::has_launched_exam(&mut connection().await, self.exam_id, user_id)
            .await
            .unwrap()
    }

    async fn is_enrolled(&self, user_id: Uuid) -> bool {
        models::exams::get_enrollment(&mut connection().await, self.exam_id, user_id)
            .await
            .unwrap()
            .is_some()
    }
}

/// The same launch, but the platform does not say of whom.
fn anonymous(launch: &PendingLaunch) -> PendingLaunch {
    PendingLaunch {
        sub: None,
        ..launch.clone()
    }
}

async fn email_of(user_id: Uuid) -> String {
    models::user_details::get_user_details_by_user_id(&mut connection().await, user_id)
        .await
        .unwrap()
        .email
}

async fn logged(id: Uuid) -> LtiLaunch {
    lti_launches::get_by_id(&mut connection().await, id)
        .await
        .unwrap()
}

/// The launch log row that a refusal refers to.
async fn reference(step: &Value) -> LtiLaunch {
    logged(step["reference_id"].as_str().unwrap().parse().unwrap()).await
}

/// A published course that needs a join code, with a link to it in the platform.
struct CourseLaunch {
    course_id: Uuid,
    language_group: Uuid,
    launch: PendingLaunch,
    path: String,
}

impl CourseLaunch {
    async fn insert(fixture: &Fixture) -> Self {
        let mut conn = IsolatedConn::init().await;
        let mut tx = conn.begin().await;
        insert_data!(tx: tx; :user, :org, :course);
        let inserted = models::courses::get_course(tx.as_mut(), course)
            .await
            .unwrap();
        let organization = models::organizations::get_organization(tx.as_mut(), org)
            .await
            .unwrap();
        let language_group = inserted.course_language_group_id;
        let registration_id = fixture.registration_id;
        lti_course_publications::publish(tx.as_mut(), language_group, registration_id, true)
            .await
            .unwrap();
        let target = LtiTarget::Content(CourseContent::Course { language_group });
        let link = insert_lti_platform_resource_link(tx.as_mut(), registration_id, target).await;
        tx.commit().await;
        let course = Self {
            course_id: course,
            language_group,
            launch: PendingLaunch {
                deployment_id: link.lti_platform_deployment_id,
                content: LaunchContent::Open {
                    target,
                    resource_link_id: link.id,
                    return_url: None,
                },
                ..fixture.launch.clone()
            },
            path: format!("/org/{}/courses/{}", organization.slug, inserted.slug),
        };
        course.edit(|it| it.is_joinable_by_code_only = true).await;
        course
    }

    /// A course that needs no join code.
    async fn insert_public(fixture: &Fixture) -> Self {
        let course = Self::insert(fixture).await;
        course.edit(|it| it.is_joinable_by_code_only = false).await;
        course
    }

    async fn edit(&self, edit: impl FnOnce(&mut Course)) {
        models::courses::edit_for_testing(&mut connection().await, self.course_id, edit)
            .await
            .unwrap();
    }
}

/// How many launches that reached their target, course enrollments and courses open without a join code the
/// user has.
async fn left_by_launches(user_id: Uuid) -> (i64, usize, usize) {
    let conn = &mut connection().await;
    let rows = lti::user_data::count_rows_by_table(conn, user_id)
        .await
        .unwrap();
    let (_, launches) = rows
        .into_iter()
        .find(|(table, _)| table == "lti_platform_link_users")
        .unwrap();
    let enrollments = models::course_instance_enrollments::get_by_user_id(conn, user_id)
        .await
        .unwrap();
    let courses = models::join_code_uses::get_course_ids_by_user_id(conn, user_id)
        .await
        .unwrap();
    (launches, enrollments.len(), courses.len())
}
