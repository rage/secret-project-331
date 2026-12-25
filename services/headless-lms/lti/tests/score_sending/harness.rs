//! A course and an exam on a stub platform that keeps the grades it gets, as a real one does.

use std::collections::{BTreeMap, HashMap};
use std::future::Future;
use std::sync::{Arc, Mutex};
use std::time::Duration as StdDuration;

use headless_lms_base::config::LtiConfiguration;
use headless_lms_lti::audit::LaunchLog;
use headless_lms_lti::delivery::syncer::ScoreSyncer;
use headless_lms_lti::delivery::token_client::PlatformClient;
use headless_lms_lti::keys::LtiSigner;
use headless_lms_lti::protocol::ags::{SCOPE_LINE_ITEM_READONLY, SCOPE_SCORE};
use headless_lms_lti::protocol::claims::ClaimedIdentity;
use headless_lms_lti::protocol::roles::LtiClaimedRole;
use headless_lms_lti::state::{LaunchContent, PendingLaunch};
use headless_lms_lti::tool::linking::{self, LinkStanding};
use headless_lms_lti::{CourseContent, LtiTarget};
use headless_lms_models::course_instance_enrollments::{self, NewCourseInstanceEnrollment};
use headless_lms_models::library::user_exercise_state_updater::update_user_exercise_state;
use headless_lms_models::lti::LtiRole;
use headless_lms_models::lti::exam_scores::test_exam::TestExam;
use headless_lms_models::lti::lti_course_publications::LtiReportMode;
use headless_lms_models::lti::lti_platform_resource_links::{
    self, LtiPlatformResourceLink, NewLtiPlatformResourceLink,
};
use headless_lms_models::lti::lti_service_calls::{self, LtiServiceCallPageRow};
use headless_lms_models::lti::{
    lti_platform_deployments, lti_platform_registrations, lti_score_changes, platform_history,
};
use headless_lms_models::teacher_grading_decisions::{self, TeacherDecisionType};
use headless_lms_models::test_helper::*;
use headless_lms_models::{courses, exams, exercises, organizations, user_exercise_states, users};
use headless_lms_utils::cache::Cache;
use mockito::{Matcher, Request, ServerGuard};
use serde_json::{Value, json};
use tokio::sync::{OnceCell, oneshot};

use super::*;

const TOKEN: &str = "secret-token";

static DATABASE_URL: OnceCell<String> = OnceCell::const_new();

/// What the platform does with the scores of a column.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    Accepts,
    Refuses(usize),
    /// The grade is stored, but the answer says otherwise.
    StoresAndFails(usize),
}

/// A request with a score.
#[derive(Debug, Clone, PartialEq)]
pub struct Received {
    pub column: u32,
    pub sub: String,
    pub points: Option<f64>,
    pub maximum: Option<f64>,
}

type Hook = Box<dyn FnOnce() + Send>;

pub struct Stub {
    /// The access token that the platform gives and takes.
    token: String,
    /// The answer to every request for a token, instead of one.
    token_refusal: Option<(usize, String)>,
    /// The bodies of the requests for a token.
    token_requests: Vec<Vec<u8>>,
    /// The bodies of the scores since [`World::take_bodies`] was last called, without their times.
    bodies: Vec<Value>,
    /// Where every score is sent on to.
    redirect: Option<String>,
    /// Since [`World::take_received`] was last called, refused ones included.
    received: Vec<Received>,
    /// The grade and when it was given.
    grades: BTreeMap<(u32, String), (Option<f64>, DateTime<Utc>)>,
    /// The platform's id of the link that each column belongs to. A missing one is not found.
    owners: HashMap<u32, String>,
    answers: HashMap<u32, Answer>,
    /// The answer to every request, and `Retry-After`.
    down: Option<(usize, &'static str)>,
    /// The answer to a request for a column itself.
    reading_fails_with: Option<usize>,
    /// Runs when the next score has been stored and before it is answered.
    before_answer: Option<Hook>,
}

impl Default for Stub {
    fn default() -> Self {
        Self {
            token: TOKEN.to_string(),
            token_refusal: None,
            token_requests: Vec::new(),
            bodies: Vec::new(),
            redirect: None,
            received: Vec::new(),
            grades: BTreeMap::new(),
            owners: HashMap::new(),
            answers: HashMap::new(),
            down: None,
            reading_fails_with: None,
            before_answer: None,
        }
    }
}

fn column_of(request: &Request) -> u32 {
    let number = request.path().split('/').nth(2).unwrap();
    number.parse().unwrap()
}

impl Stub {
    fn has_token(&self, request: &Request) -> bool {
        let expected = format!("Bearer {}", self.token);
        request.header("authorization")[0] == expected.as_str()
    }

    fn give_token(&mut self, request: &Request) -> (usize, String) {
        self.token_requests.push(request.body().unwrap().clone());
        self.token_refusal.clone().unwrap_or_else(|| {
            let token =
                json!({ "access_token": self.token, "token_type": "bearer", "expires_in": 3600 });
            (200, token.to_string())
        })
    }

    fn take_score(&mut self, request: &Request) -> usize {
        if !self.has_token(request) {
            return 401;
        }
        let mut score: Value = serde_json::from_slice(request.body().unwrap()).unwrap();
        let column = column_of(request);
        let sub = score["userId"].as_str().unwrap().to_string();
        let points = score["scoreGiven"].as_f64();
        self.received.push(Received {
            column,
            sub: sub.clone(),
            points,
            maximum: score["scoreMaximum"].as_f64(),
        });
        let time = score.as_object_mut().unwrap().remove("timestamp").unwrap();
        let time: DateTime<Utc> = time.as_str().unwrap().parse().unwrap();
        self.bodies.push(score);
        if self.redirect.is_some() {
            return 307;
        }
        if let Some((status, _)) = self.down {
            return status;
        }
        if !self.owners.contains_key(&column) {
            return 404;
        }
        let status = match self
            .answers
            .get(&column)
            .copied()
            .unwrap_or(Answer::Accepts)
        {
            Answer::Accepts => 200,
            Answer::Refuses(status) => return status,
            Answer::StoresAndFails(status) => status,
        };
        let earlier = self.grades.get(&(column, sub.clone()));
        if earlier.is_some_and(|(_, earlier)| time.timestamp() <= earlier.timestamp()) {
            return 409;
        }
        self.grades.insert((column, sub), (points, time));
        status
    }
}

/// A platform's link, and the column that its launches name.
#[derive(Debug, Clone)]
pub struct Link {
    /// The platform's own id.
    pub name: String,
    pub target: LtiTarget,
    pub column: u32,
    pub context: String,
}

pub struct World {
    pub pool: PgPool,
    cache: Cache,
    pub config: LtiConfiguration,
    server: ServerGuard,
    stub: Arc<Mutex<Stub>>,
    pub registration: Uuid,
    pub deployment: Uuid,
    pub org: Uuid,
    pub group: Uuid,
    pub course: Uuid,
    pub instance: Uuid,
    /// Worth 10 points each.
    pub exercises: [Uuid; 2],
    /// Worth 4 and 6 points. Never ends until [`Self::end_exam`].
    pub exam: TestExam,
}

impl World {
    /// Scores of the course and the exam are sent.
    pub async fn new() -> Self {
        let database_url = DATABASE_URL
            .get_or_init(|| recreate_isolated_database("lti_score_sending"))
            .await;
        let pool = PgPool::connect(database_url).await.unwrap();
        let mut tx = pool.begin().await.unwrap();
        let user = insert_user(&mut tx).await;
        let slug = Uuid::new_v4().to_string();
        let org = organizations::insert(&mut tx, PKeyPolicy::Generate, "", &slug, None, false)
            .await
            .unwrap();
        insert_data!(tx: tx, user: user, org: org; course: course, instance: instance, course_module: _module, chapter: chapter, page: page, exercise: exercise);
        let second = exercises::insert(&mut tx, PKeyPolicy::Generate, course, "", page, chapter, 1)
            .await
            .unwrap();
        for id in [exercise, second] {
            exercises::edit_for_testing(&mut tx, id, |it| it.score_maximum = 10)
                .await
                .unwrap();
        }
        let exam = TestExam::insert(&mut tx, org, course, page, chapter).await;
        exam.set_end(&mut tx, Some(Utc::now() + Duration::days(300)))
            .await;
        let group = courses::get_course_language_group_id(&mut tx, course)
            .await
            .unwrap();
        let registration = insert_lti_platform_registration(&mut tx).await.id;
        let server = mockito::Server::new_async().await;
        let token_url = format!("{}/token", server.url());
        lti_platform_registrations::set_site_for_testing(&mut tx, registration, &token_url, &[])
            .await
            .unwrap();
        let deployment = lti_platform_deployments::insert(
            &mut tx,
            PKeyPolicy::Generate,
            registration,
            "1",
            None,
        )
        .await
        .unwrap()
        .id;
        tx.commit().await.unwrap();
        let mut world = Self {
            cache: connected_cache().await,
            pool,
            config: LtiConfiguration::mock_conf(),
            server,
            stub: Arc::default(),
            registration,
            deployment,
            org,
            group,
            course,
            instance: instance.id,
            exercises: [exercise, second],
            exam,
        };
        world.serve().await;
        world.send_course_scores(true, LtiReportMode::Points).await;
        world.send_exam_scores(true).await;
        world
    }

    async fn serve(&mut self) {
        let (status, body) = (self.stub.clone(), self.stub.clone());
        self.server
            .mock("POST", Matcher::Regex(r"^/token(\?.*)?$".to_string()))
            .with_status_code_from_request(move |request| {
                status.lock().unwrap().give_token(request).0
            })
            .with_body_from_request(move |request| {
                let mut stub = body.lock().unwrap();
                let answer = stub.give_token(request).1;
                // The status callback has recorded this request already.
                stub.token_requests.pop();
                answer.into_bytes()
            })
            .create_async()
            .await;
        let (stub, headers, redirects) = (self.stub.clone(), self.stub.clone(), self.stub.clone());
        self.server
            .mock(
                "POST",
                Matcher::Regex(r"^/columns/\d+/scores(\?.*)?$".to_string()),
            )
            .with_status_code_from_request(move |request| {
                let (status, hook) = {
                    let mut stub = stub.lock().unwrap();
                    (stub.take_score(request), stub.before_answer.take())
                };
                if let Some(hook) = hook {
                    hook();
                }
                status
            })
            .with_header_from_request("retry-after", move |_| {
                let down = headers.lock().unwrap().down;
                down.map(|(_, retry_after)| retry_after)
                    .unwrap_or_default()
                    .to_string()
            })
            .with_header_from_request("location", move |_| {
                let redirect = redirects.lock().unwrap().redirect.clone();
                redirect.unwrap_or_default()
            })
            .create_async()
            .await;
        let (status, body) = (self.stub.clone(), self.stub.clone());
        self.server
            .mock("GET", Matcher::Regex(r"^/columns/\d+(\?.*)?$".to_string()))
            .with_status_code_from_request(move |request| {
                let stub = status.lock().unwrap();
                if !stub.has_token(request) {
                    return 401;
                }
                let is_found = stub.owners.contains_key(&column_of(request));
                stub.down
                    .map(|(status, _)| status)
                    .or(stub.reading_fails_with)
                    .unwrap_or(if is_found { 200 } else { 404 })
            })
            .with_body_from_request(move |request| {
                let stub = body.lock().unwrap();
                let owner = stub.owners.get(&column_of(request));
                json!({ "resourceLinkId": owner }).to_string().into_bytes()
            })
            .create_async()
            .await;
    }

    pub async fn conn(&self) -> sqlx::pool::PoolConnection<sqlx::Postgres> {
        self.pool.acquire().await.unwrap()
    }

    pub fn column_url(&self, column: u32) -> String {
        format!("{}/columns/{column}", self.server.url())
    }

    /// A link with a column of its own.
    pub fn link_to(&self, target: LtiTarget, column: u32) -> Link {
        let name = format!("link-{column}");
        self.own_column(column, &name);
        Link {
            name,
            target,
            column,
            context: "course".to_string(),
        }
    }

    pub fn course_link(&self, column: u32) -> Link {
        let target = LtiTarget::Content(CourseContent::Course {
            language_group: self.group,
        });
        self.link_to(target, column)
    }

    pub fn exam_link(&self, column: u32) -> Link {
        self.link_to(LtiTarget::Exam(self.exam.id), column)
    }

    /// Makes the column the link's on the platform.
    pub fn own_column(&self, column: u32, link: &str) {
        let mut stub = self.stub.lock().unwrap();
        stub.owners.insert(column, link.to_string());
    }

    pub fn remove_column(&self, column: u32) {
        self.stub.lock().unwrap().owners.remove(&column);
    }

    pub fn answer(&self, column: u32, answer: Answer) {
        self.stub.lock().unwrap().answers.insert(column, answer);
    }

    /// Every request gets the status until this is called with `None`.
    pub fn go_down(&self, down: Option<(usize, &'static str)>) {
        self.stub.lock().unwrap().down = down;
    }

    pub fn fail_reading_columns(&self, status: Option<usize>) {
        self.stub.lock().unwrap().reading_fails_with = status;
    }

    /// The platform takes no other access token from now on.
    pub fn renew_token(&self, token: &str) {
        self.stub.lock().unwrap().token = token.to_string();
    }

    pub fn refuse_tokens(&self, refusal: Option<(usize, Value)>) {
        self.stub.lock().unwrap().token_refusal =
            refusal.map(|(status, body)| (status, body.to_string()));
    }

    /// The bodies of the requests for a token so far.
    pub fn token_requests(&self) -> Vec<Vec<u8>> {
        self.stub.lock().unwrap().token_requests.clone()
    }

    /// Every score is sent on to the address.
    pub fn redirect_to(&self, url: &str) {
        self.stub.lock().unwrap().redirect = Some(url.to_string());
    }

    pub fn url(&self) -> String {
        self.server.url()
    }

    /// Moves the platform to `site`, and lets its addresses be on the other origins too.
    pub async fn set_site(&self, site: &str, extra_origins: &[String]) {
        let token_url = format!("{site}/token");
        self.set_token_url(&token_url, extra_origins).await;
    }

    pub async fn set_token_url(&self, url: &str, extra_origins: &[String]) {
        lti_platform_registrations::set_site_for_testing(
            &mut *self.conn().await,
            self.registration,
            url,
            extra_origins,
        )
        .await
        .unwrap();
    }

    /// Edits every link of the platform without anything being noted.
    pub async fn edit_links(&self, edit: impl Fn(&mut LtiPlatformResourceLink)) {
        let conn = &mut *self.conn().await;
        let links = lti_platform_resource_links::get_by_deployment(conn, self.deployment)
            .await
            .unwrap();
        assert!(!links.is_empty(), "nobody has opened a link");
        for link in links {
            lti_platform_resource_links::edit_for_testing(conn, link.id, &edit)
                .await
                .unwrap();
        }
    }

    /// Everything that was requested, in order.
    pub async fn calls(&self) -> Vec<LtiServiceCallPageRow> {
        let conn = &mut *self.conn().await;
        let mut calls = lti_service_calls::get_page(conn, Some(self.registration), false, 100, 0)
            .await
            .unwrap();
        calls.reverse();
        calls
    }

    pub async fn user(&self) -> Uuid {
        insert_user(&mut *self.conn().await).await
    }

    /// Someone who studies the course.
    pub async fn learner(&self) -> Uuid {
        let user = self.user().await;
        self.enroll(user, self.course, self.instance).await;
        user
    }

    pub async fn enroll(&self, user: Uuid, course: Uuid, instance: Uuid) {
        let mut conn = self.conn().await;
        course_instance_enrollments::insert_enrollment_and_set_as_current(
            &mut conn,
            NewCourseInstanceEnrollment {
                user_id: user,
                course_id: course,
                course_instance_id: instance,
            },
        )
        .await
        .unwrap();
    }

    /// Stores what a launch of the link says. Returns the id of the row.
    pub async fn launch(&self, link: &Link) -> Uuid {
        let url = self.column_url(link.column);
        self.launch_naming(link, Some(&url)).await
    }

    pub async fn launch_naming(&self, link: &Link, line_item_url: Option<&str>) -> Uuid {
        let mut conn = self.conn().await;
        lti_platform_resource_links::store_launched(
            &mut conn,
            NewLtiPlatformResourceLink {
                lti_platform_deployment_id: self.deployment,
                resource_link_id: &link.name,
                target: link.target,
                title: None,
                context_id: Some(&link.context),
                context_title: None,
                line_item_url,
                line_items_url: None,
                ags_scopes: &[
                    SCOPE_SCORE.to_string(),
                    SCOPE_LINE_ITEM_READONLY.to_string(),
                ],
            },
        )
        .await
        .unwrap()
        .id
    }

    /// The user opens the link from the platform as `sub`, and confirms the link of the accounts.
    pub async fn open_as(&self, user: Uuid, link: &Link, sub: &str) -> Uuid {
        self.open_with_role(user, link, sub, true).await
    }

    /// As [`Self::open_as`], with a role that platforms give no grades to.
    pub async fn open_as_staff(&self, user: Uuid, link: &Link) -> Uuid {
        self.open_with_role(user, link, &sub_of(user), false).await
    }

    async fn open_with_role(&self, user: Uuid, link: &Link, sub: &str, is_learner: bool) -> Uuid {
        let resource_link_id = self.launch(link).await;
        let mut conn = self.conn().await;
        let launch_id = LaunchLog::new(LtiRole::Tool)
            .record_accepted(&mut conn)
            .await
            .unwrap();
        let launch = PendingLaunch {
            launch_id,
            registration_id: self.registration,
            deployment_id: Uuid::nil(),
            sub: sub.try_into().ok(),
            content: LaunchContent::Open {
                target: link.target,
                resource_link_id,
                return_url: None,
            },
            roles: if is_learner {
                vec![]
            } else {
                vec![LtiClaimedRole::Instructor]
            },
            locale: None,
            from_frame: false,
            platform_name: String::new(),
            identity: ClaimedIdentity::default(),
        };
        let mut tx = conn.begin().await.unwrap();
        let standing = linking::open(&mut tx, &launch, user, true).await.unwrap();
        tx.commit().await.unwrap();
        assert!(matches!(standing, LinkStanding::Linked(_)), "{standing:?}");
        resource_link_id
    }

    pub async fn open(&self, user: Uuid, link: &Link) -> Uuid {
        self.open_as(user, link, &sub_of(user)).await
    }

    /// Learners who have opened the link, and its id.
    pub async fn learners_of(&self, link: &Link, count: usize) -> (Vec<Uuid>, Uuid) {
        let mut learners = Vec::new();
        let mut id = Uuid::nil();
        for _ in 0..count {
            let learner = self.learner().await;
            id = self.open(learner, link).await;
            learners.push(learner);
        }
        (learners, id)
    }

    /// The platform has accepted a score there, so it is known whose the column is.
    pub async fn use_link(&self, link: &Link) {
        let (learners, _) = self.learners_of(link, 1).await;
        if link.target == LtiTarget::Exam(self.exam.id) {
            self.give_in_exam(learners[0], 0, 1.0).await;
        } else {
            self.give(learners[0], 0, 1.0).await;
        }
        self.sync().await;
        assert_eq!(self.take_received().len(), 1);
    }

    /// Gives the learner points in an exercise of the course.
    pub async fn give(&self, user: Uuid, exercise: usize, points: f32) {
        self.give_in(self.course, self.exercises[exercise], user, points)
            .await;
    }

    pub async fn give_in(&self, course: Uuid, exercise: Uuid, user: Uuid, points: f32) {
        let mut tx = self.pool.begin().await.unwrap();
        let state = user_exercise_states::get_or_create_user_exercise_state(
            &mut tx,
            user,
            exercise,
            Some(course),
            None,
        )
        .await
        .unwrap()
        .id;
        teacher_grading_decisions::upsert_by_state_id_and_exercise_id(
            &mut tx,
            state,
            exercise,
            TeacherDecisionType::CustomPoints,
            points,
            None,
            None,
            false,
        )
        .await
        .unwrap();
        update_user_exercise_state(&mut tx, state).await.unwrap();
        tx.commit().await.unwrap();
    }

    pub async fn reset_exercise(&self, user: Uuid, exercise: usize) {
        let mut conn = self.conn().await;
        let reset = [(user, vec![self.exercises[exercise]])];
        exercises::reset_exercises_for_selected_users(&mut conn, &reset, None, self.course, None)
            .await
            .unwrap();
    }

    /// Answers and grades an exercise of the exam.
    pub async fn give_in_exam(&self, user: Uuid, exercise: usize, points: f32) {
        let mut tx = self.pool.begin().await.unwrap();
        self.exam
            .answer(&mut tx, user, exercise, None, GradingProgress::Pending)
            .await;
        self.exam.grade(&mut tx, user, exercise, points).await;
        tx.commit().await.unwrap();
    }

    /// The results are final from now on, and nothing has happened since the end.
    pub async fn end_exam(&self) {
        self.later(Duration::minutes(6)).await;
        self.set_exam_end(Utc::now() - Duration::minutes(6)).await;
    }

    pub async fn set_exam_end(&self, at: DateTime<Utc>) {
        self.exam.set_end(&mut *self.conn().await, Some(at)).await;
        self.exam_edited().await;
    }

    pub async fn reset_exam(&self, user: Uuid) {
        let mut conn = self.conn().await;
        exams::reset_progress_by_exam_id_and_user_id(&mut conn, self.exam.id, user)
            .await
            .unwrap();
    }

    pub fn signer(&self) -> Arc<LtiSigner> {
        Arc::new(LtiSigner::from_config(&self.config).unwrap())
    }

    pub fn client(&self) -> PlatformClient {
        let cache = self.cache.clone();
        PlatformClient::new(self.pool.clone(), cache, self.signer(), &self.config)
    }

    pub fn syncer(&self) -> ScoreSyncer {
        let signer = self.signer();
        ScoreSyncer::new(self.pool.clone(), self.cache.clone(), signer, &self.config)
    }

    /// One pass of the syncer.
    pub async fn pass(&self) {
        let registration = Some(self.registration);
        self.syncer().run_once(registration).await.unwrap();
    }

    /// Everything that happens without waiting.
    pub async fn sync(&self) {
        for _ in 0..100 {
            self.pass().await;
            let is_waiting = self.has_notes().await;
            if !is_waiting {
                break;
            }
            // Another test's syncer may have locked them.
            tokio::time::sleep(StdDuration::from_millis(20)).await;
        }
        self.pass().await;
    }

    async fn has_notes(&self) -> bool {
        let conn = &mut *self.conn().await;
        let notes = lti_score_changes::get_all(conn).await.unwrap();
        let links = lti_platform_resource_links::get_by_deployment(conn, self.deployment)
            .await
            .unwrap();
        links.iter().any(|link| {
            notes
                .iter()
                .any(|note| note.lti_platform_resource_link_id == link.id)
        })
    }

    pub async fn sync_after(&self, time: Duration) {
        self.later(time).await;
        self.sync().await;
    }

    /// Runs a pass, and `change` while its first score is on its way.
    pub async fn sync_while(&self, change: impl Future<Output = ()>) {
        let (arrived, has_arrived) = oneshot::channel();
        let (go_on, may_go_on) = std::sync::mpsc::channel();
        self.before_answer(Box::new(move || {
            let _ = arrived.send(());
            let _ = may_go_on.recv_timeout(StdDuration::from_secs(10));
        }));
        tokio::join!(self.pass(), async {
            has_arrived.await.unwrap();
            change.await;
            go_on.send(()).unwrap();
        });
    }

    /// The syncer's process ends after the platform has stored its first score and before it answers.
    pub async fn crash_while_sending(&self) {
        let (arrived, has_arrived) = oneshot::channel();
        self.before_answer(Box::new(move || {
            let _ = arrived.send(());
            std::thread::sleep(StdDuration::from_millis(300));
        }));
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let database_url = DATABASE_URL.get().unwrap().clone();
        let (config, registration) = (self.config.clone(), self.registration);
        runtime.spawn(async move {
            let pool = PgPool::connect(&database_url).await.unwrap();
            let signer = Arc::new(LtiSigner::from_config(&config).unwrap());
            let syncer = ScoreSyncer::new(pool, connected_cache().await, signer, &config);
            syncer.run_once(Some(registration)).await.unwrap();
        });
        has_arrived.await.unwrap();
        runtime.shutdown_background();
    }

    fn before_answer(&self, hook: Hook) {
        self.stub.lock().unwrap().before_answer = Some(hook);
    }

    /// Moves everything that has happened with the platform, and the end of the exam, into the past.
    pub async fn later(&self, time: Duration) {
        for (_, at) in self.stub.lock().unwrap().grades.values_mut() {
            *at -= time;
        }
        let conn = &mut *self.conn().await;
        platform_history::move_back_for_testing(conn, self.registration, time)
            .await
            .unwrap();
        exams::edit_for_testing(conn, self.exam.id, |exam| {
            exam.ends_at = exam.ends_at.map(|at| at - time);
        })
        .await
        .unwrap();
    }

    /// The scores that arrived since the last call, in order, refused ones included.
    pub fn take_received(&self) -> Vec<Received> {
        std::mem::take(&mut self.stub.lock().unwrap().received)
    }

    /// What came with the scores since the last call, without their times.
    pub fn take_bodies(&self) -> Vec<Value> {
        std::mem::take(&mut self.stub.lock().unwrap().bodies)
    }

    /// As [`Self::take_received`], only the points.
    pub fn take_points(&self) -> Vec<Option<f64>> {
        self.take_received()
            .into_iter()
            .map(|received| received.points)
            .collect()
    }

    /// The learner's grade on the platform: `None` if it never had one, `Some(None)` if it was cleared.
    pub fn grade(&self, column: u32, user: Uuid) -> Option<Option<f64>> {
        self.grade_of(column, &sub_of(user))
    }

    pub fn grade_of(&self, column: u32, sub: &str) -> Option<Option<f64>> {
        let stub = self.stub.lock().unwrap();
        let grade = stub.grades.get(&(column, sub.to_string()));
        grade.map(|(points, _)| *points)
    }

    /// A teacher types a grade on the platform.
    pub fn type_grade(&self, column: u32, user: Uuid, points: f64) {
        let mut stub = self.stub.lock().unwrap();
        let grade = stub.grades.get_mut(&(column, sub_of(user))).unwrap();
        grade.0 = Some(points);
    }
}

pub fn sub_of(user: Uuid) -> String {
    format!("sub-{user}")
}

async fn insert_user(conn: &mut PgConnection) -> Uuid {
    let email = format!("{}@example.com", Uuid::new_v4());
    users::insert(conn, PKeyPolicy::Generate, &email, None, None)
        .await
        .unwrap()
}

async fn connected_cache() -> Cache {
    let url = std::env::var("REDIS_URL").expect("these tests need REDIS_URL");
    let cache = Cache::new(&url).unwrap();
    for _ in 0..50 {
        if cache.initial_connection_successful() {
            return cache;
        }
        tokio::time::sleep(StdDuration::from_millis(100)).await;
    }
    panic!("no connection to Redis");
}
