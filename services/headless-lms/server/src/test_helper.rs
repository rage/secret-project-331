use crate::{
    config::{ServerConfig, ServerConfigBuilder},
    setup_tracing,
};
use actix_http::Request;
use actix_session::Session;
use actix_web::cookie::Cookie;
use actix_web::dev::{Service, ServiceResponse};
use actix_web::{HttpResponse, test, web};
use headless_lms_base::config::ApplicationConfiguration;
pub use headless_lms_models::test_helper::init_file_store;

use headless_lms_utils::{
    cache::Cache, file_store::local_file_store::LocalFileStore, services::tmc::TmcClient,
};
use secrecy::SecretString;
use sqlx::{Connection, PgConnection, Postgres, Transaction};
use std::{env, sync::Arc};
use tokio::sync::{Mutex, OnceCell};
use uuid::Uuid;

pub mod lti;

pub fn init_app_conf() -> anyhow::Result<ApplicationConfiguration> {
    let app_config = ApplicationConfiguration::mock_conf()?;
    Ok(app_config)
}

pub async fn test_config() -> ServerConfig {
    let database_url = env::var("DATABASE_URL")
        .unwrap_or_else(|_| headless_lms_models::test_helper::test_database_url());
    ServerConfigBuilder {
        database_url: SecretString::new(database_url.into()),
        oauth_application_id: "some-id".to_string(),
        oauth_secret: SecretString::new("some-secret".into()),
        auth_url: "http://example.com".parse().unwrap(),
        token_url: "http://example.com/token".parse().unwrap(),
        icu4x_postcard_path: "/icu4x.postcard.2".to_string(),
        file_store: Arc::new(
            LocalFileStore::new("uploads".into(), "http://localhost:3000".to_string())
                .expect("Failed to initialize test file store"),
        ),
        app_conf: init_app_conf().expect("Failed to initialize mock app configuration"),
        redis_url: SecretString::new("redis://example.com".into()),
        mock_suotar_redis_db_index: 2,
        tmc_client: TmcClient::mock_for_test(),
        altcha_hmac_secret: SecretString::new("test-helper-intentionally-public".into()),
        answer_proof_settings: Default::default(),
    }
    .build()
    .await
    .unwrap()
}

/// The Redis URL for tests that need a real Redis, or `None` when it isn't configured (such tests
/// no-op instead of failing). Lives here because `env_guard::env_var_reads_are_centralized` only
/// permits direct env reads in the central config modules and in this test helper.
pub fn test_redis_url() -> Option<String> {
    env::var("REDIS_URL").ok()
}

/// A cache of the Redis at `REDIS_URL`, once it has connected. Panics without one.
pub async fn connected_test_cache() -> Cache {
    let redis_url = test_redis_url().expect("these tests need REDIS_URL");
    let cache = Cache::new(&redis_url).expect("REDIS_URL is not a Redis URL");
    for _ in 0..50 {
        if cache.initial_connection_successful() {
            return cache;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    panic!("REDIS_URL is set but Redis cannot be reached");
}

/// Puts a user into the session without going through a login flow.
pub async fn test_login(user_id: web::Path<Uuid>, session: Session) -> HttpResponse {
    let now = chrono::Utc::now();
    let user = headless_lms_models::users::User {
        id: *user_id,
        created_at: now,
        updated_at: now,
        deleted_at: None,
        upstream_id: None,
        email_domain: None,
    };
    crate::domain::authentication::remember(&session, user).expect("remember the user");
    HttpResponse::Ok().finish()
}

/// The session cookie of the user, from an app that serves [`test_login`] at
/// `/test-login/{user_id}`.
pub async fn sign_in(
    app: &impl Service<Request, Response = ServiceResponse, Error = actix_web::Error>,
    user_id: Uuid,
) -> Cookie<'static> {
    let request = test::TestRequest::post()
        .uri(&format!("/test-login/{user_id}"))
        .to_request();
    let response = test::call_service(app, request).await;
    assert!(response.status().is_success(), "{}", response.status());
    let cookie = response.response().cookies().next();
    cookie.expect("session cookie").into_owned()
}

static ISOLATED_DATABASE_URL: OnceCell<String> = OnceCell::const_new();

/// The server tests' own database, for tests whose subject reads their fixtures over another
/// connection (an app's pool, a second session) and so must commit them. Pass it to such pools and
/// connections; [`IsolatedConn`] inserts the fixtures.
///
/// Recreated from the migrations once per run and shared by every committing test in it, so a test
/// must scope its assertions to its own rows.
pub async fn isolated_database_url() -> String {
    ISOLATED_DATABASE_URL
        .get_or_init(|| headless_lms_models::test_helper::recreate_isolated_database("server"))
        .await
        .clone()
}

// tried storing PgPool here but that caused strange errors
static DB_URL: Mutex<Option<String>> = Mutex::const_new(None);

async fn get_or_init_db() -> String {
    // if initialized, return a connection to the pool
    let mut guard = DB_URL.lock().await;
    if let Some(db) = guard.as_ref() {
        return db.clone();
    }

    // initialize logging and db
    let db = env::var("DATABASE_URL")
        .unwrap_or_else(|_| "postgres://headless-lms@localhost:54328/headless_lms_dev".to_string());
    let _ = setup_tracing();

    // store initialized pool and return connection
    guard.replace(db.clone());
    db
}

/// Wrapper to ensure the test database isn't used without a transaction
pub struct Conn(PgConnection);

impl Conn {
    /// Initializes the test database and returns a connection wrapper
    pub async fn init() -> Conn {
        let db = get_or_init_db().await;
        let conn = PgConnection::connect(&db)
            .await
            .expect("failed to connect to db");
        Conn(conn)
    }

    /// Starts a postgres transaction
    pub async fn begin(&mut self) -> Tx<'_> {
        Tx(self.0.begin().await.expect("failed to begin test tx"))
    }
}

/// Wrapper to ensure the transaction isn't committed
pub struct Tx<'a>(Transaction<'a, Postgres>);

impl Tx<'_> {
    pub async fn begin(&mut self) -> Tx<'_> {
        Tx(self.0.begin().await.unwrap())
    }

    pub async fn rollback(self) {
        self.0.rollback().await.unwrap()
    }
}

impl<'a> AsRef<Transaction<'a, Postgres>> for Tx<'a> {
    fn as_ref(&self) -> &Transaction<'a, Postgres> {
        &self.0
    }
}

impl<'a> AsMut<Transaction<'a, Postgres>> for Tx<'a> {
    fn as_mut(&mut self) -> &mut Transaction<'a, Postgres> {
        &mut self.0
    }
}

/// A connection to [`isolated_database_url`], the one database a test may commit to; [`Conn`] is
/// for everything else.
pub struct IsolatedConn(PgConnection);

impl IsolatedConn {
    pub async fn init() -> IsolatedConn {
        let conn = PgConnection::connect(&isolated_database_url().await)
            .await
            .expect("failed to connect to the isolated db");
        IsolatedConn(conn)
    }

    pub async fn begin(&mut self) -> IsolatedTx<'_> {
        IsolatedTx(self.0.begin().await.expect("failed to begin test tx"))
    }
}

/// A transaction in [`isolated_database_url`], which unlike [`Tx`] may be committed.
pub struct IsolatedTx<'a>(Transaction<'a, Postgres>);

impl IsolatedTx<'_> {
    pub async fn commit(self) {
        self.0.commit().await.expect("failed to commit test tx")
    }

    pub async fn rollback(self) {
        self.0
            .rollback()
            .await
            .expect("failed to roll back test tx")
    }
}

impl<'a> AsRef<Transaction<'a, Postgres>> for IsolatedTx<'a> {
    fn as_ref(&self) -> &Transaction<'a, Postgres> {
        &self.0
    }
}

impl<'a> AsMut<Transaction<'a, Postgres>> for IsolatedTx<'a> {
    fn as_mut(&mut self) -> &mut Transaction<'a, Postgres> {
        &mut self.0
    }
}

/// A file store backed by a temp dir, for tests that upload real bytes.
///
/// `LocalFileStore` is unusable for that: it demands the `HEADLESS_LMS_CACHE_FILES_PATH` env var,
/// and mutating the environment from a test that runs alongside others is worse than implementing
/// the handful of methods tests reach.
pub struct TempFileStore(pub tempfile::TempDir);

#[async_trait::async_trait(?Send)]
impl headless_lms_utils::file_store::FileStore for TempFileStore {
    async fn upload(
        &self,
        path: &std::path::Path,
        contents: Vec<u8>,
        _mime_type: &str,
    ) -> headless_lms_utils::prelude::UtilResult<()> {
        let full = self.0.path().join(path);
        if let Some(parent) = full.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }
        tokio::fs::write(full, contents).await?;
        Ok(())
    }

    async fn upload_stream(
        &self,
        path: &std::path::Path,
        mut contents: headless_lms_utils::file_store::GenericPayload,
        mime_type: &str,
    ) -> headless_lms_utils::prelude::UtilResult<()> {
        use futures::StreamExt;
        let mut bytes = Vec::new();
        while let Some(chunk) = contents.next().await {
            bytes.extend_from_slice(&chunk?);
        }
        self.upload(path, bytes, mime_type).await
    }

    async fn download(
        &self,
        path: &std::path::Path,
    ) -> headless_lms_utils::prelude::UtilResult<Vec<u8>> {
        Ok(tokio::fs::read(self.0.path().join(path)).await?)
    }

    async fn download_stream(
        &self,
        path: &std::path::Path,
    ) -> headless_lms_utils::prelude::UtilResult<
        Box<dyn futures::Stream<Item = std::io::Result<bytes::Bytes>>>,
    > {
        let file = tokio::fs::File::open(self.0.path().join(path)).await?;
        Ok(Box::new(tokio_util::io::ReaderStream::new(file)))
    }

    async fn get_direct_download_url(
        &self,
        path: &std::path::Path,
    ) -> headless_lms_utils::prelude::UtilResult<String> {
        let full_path = self.0.path().join(path);
        tokio::fs::metadata(&full_path).await?;
        Ok(format!("file://{}", full_path.display()))
    }

    async fn get_direct_attachment_download_url(
        &self,
        path: &std::path::Path,
        _file_name: &str,
    ) -> headless_lms_utils::prelude::UtilResult<String> {
        self.get_direct_download_url(path).await
    }

    async fn delete(&self, path: &std::path::Path) -> headless_lms_utils::prelude::UtilResult<()> {
        use headless_lms_base::error::backend_error::BackendError;
        use headless_lms_utils::prelude::{UtilError, UtilErrorType};

        tokio::fs::remove_file(self.0.path().join(path))
            .await
            .map_err(|err| {
                if err.kind() == std::io::ErrorKind::NotFound {
                    UtilError::new(
                        UtilErrorType::FileNotFound,
                        err.to_string(),
                        Some(err.into()),
                    )
                } else {
                    err.into()
                }
            })
    }

    fn get_cache_files_folder_path(
        &self,
    ) -> headless_lms_utils::prelude::UtilResult<&std::path::Path> {
        Ok(self.0.path())
    }
}

/// The `message_key` a controller error puts in its response body, which is the part of an error a
/// client branches on.
pub fn message_key_of(error: &crate::domain::error::ControllerError) -> String {
    use actix_web::ResponseError;
    use futures::FutureExt;
    let response = error.error_response();
    let bytes = actix_web::body::to_bytes(response.into_body())
        .now_or_never()
        .expect("response should resolve immediately")
        .expect("body bytes");
    let value: serde_json::Value = serde_json::from_slice(&bytes).expect("json");
    value["message_key"]
        .as_str()
        .unwrap_or_default()
        .to_string()
}

/// Stores `count` answerless pastes of the exercise, each with a live link, created `age` ago so
/// that they fill the paste cap but no rate-limit window.
pub async fn insert_aged_pastes_with_links(
    conn: &mut PgConnection,
    owner: &headless_lms_models::exercise_answer_snapshots::NewExerciseAnswerSnapshot,
    count: usize,
    age: chrono::Duration,
) {
    use headless_lms_models::{exercise_answer_snapshots, exercise_slide_submission_shares};
    for _ in 0..count {
        let snapshot = exercise_answer_snapshots::insert(
            conn,
            exercise_answer_snapshots::NewExerciseAnswerSnapshot { ..*owner },
            &[],
        )
        .await
        .expect("paste");
        exercise_answer_snapshots::backdate(conn, snapshot.id, age)
            .await
            .expect("aging the paste");
        let share = exercise_slide_submission_shares::insert_for_snapshot(
            conn,
            snapshot.id,
            owner.user_id,
            false,
        )
        .await
        .expect("link");
        exercise_slide_submission_shares::backdate(conn, share.id, age)
            .await
            .expect("aging the link");
    }
}

/// Adds a page to the course whose only content is the block of the tool link. Returns its id.
pub async fn insert_page_with_lti_tool_block(
    conn: &mut PgConnection,
    course_id: Uuid,
    link_id: Uuid,
) -> Uuid {
    use headless_lms_lti::platform::links::{LINK_ID_ATTRIBUTE, LTI_TOOL_BLOCK};
    use headless_lms_models::PKeyPolicy;
    use headless_lms_models::pages::{PageRow, PageVisibility};
    let course = headless_lms_models::courses::get_course(&mut *conn, course_id)
        .await
        .expect("the course exists");
    let pages = headless_lms_models::pages::get_all_by_course_id_and_visibility(
        &mut *conn,
        course_id,
        PageVisibility::Any,
    )
    .await
    .expect("the pages can be read");
    let content = serde_json::json!([{
        "clientId": Uuid::new_v4(),
        "name": LTI_TOOL_BLOCK,
        "isValid": true,
        "attributes": { LINK_ID_ATTRIBUTE: link_id },
        "innerBlocks": [],
    }]);
    let url_path = format!("/{link_id}");
    let row = PageRow {
        id: PKeyPolicy::Generate,
        course: Some(&course),
        exam_id: None,
        chapter_id: None,
        url_path: &url_path,
        title: "Tool",
        order_number: pages.len() as i32,
        hidden: false,
        content_search_language: None,
        page_language_group_id: None,
    };
    headless_lms_models::pages::insert_page_row(conn, row, &content)
        .await
        .expect("the page is inserted")
        .id
}

/// A `TempFileStore` whose directory is removed when it is dropped.
pub fn temp_file_store() -> TempFileStore {
    TempFileStore(tempfile::tempdir().expect("temp dir"))
}

#[macro_export]
/// Helper macro that can be used to conveniently insert data that has some prerequisites.
/// The macro accepts variable arguments in the following order:
///
/// tx, user, org, course, instance, course_module, chapter, page, exercise, slide, task
///
/// Arguments can be given in either of two forms:
///
/// 1. user: my_user_variable
/// 2. :user, which is shorthand for user: user
///
/// One of the commas can be replaced with a ;, arguments before that already exist and are used to insert the rest.
/// For example,
/// insert_data!(tx, user: u; :org, :course);
/// would use existing variables tx and u to insert and declare variables for an organization and course named org and course.
macro_rules! insert_data {
    // these rules transform individual arguments like "user" into "user: user"
    // arg before ; has no name
    ($($name:ident: $var:ident, )* :$ident:ident, $($tt:tt)*) => {
        insert_data!($($name: $var, )* $ident: $ident, $($tt)*);
    };
    // no ;, last arg has no name
    ($($name:ident: $var:ident, )* :$ident:ident) => {
        insert_data!($($name: $var, )* $ident: $ident);
    };
    // arg after ; has no name
    ($($name1:ident: $var1:ident),+; $($name2:ident: $var2:ident, )* :$ident:ident, $($tt:tt)*) => {
        insert_data!($($name1: $var1),*; $($name2: $var2, )* $ident: $ident, $($tt)*);
    };
    // ;, last arg has no name
    ($($name1:ident: $var1:ident),+; $($name2:ident: $var2:ident, )* :$ident:ident) => {
        insert_data!($($name1: $var1),*; $($name2: $var2, )* $ident: $ident);
    };
    // no ;, all args have names
    ($($name1:ident: $var1:ident),+) => {
        insert_data!(@inner $($name1: $var1),*);
    };
    // ;, all args have names
    ($($name1:ident: $var1:ident),+; $($name2:ident: $var2:ident),+) => {
        insert_data!(@inner $($name1: $var1),*; $($name2: $var2),*);
    };

    // these rules declare variables according to the args
    (@inner tx: $tx:ident) => {
        let mut conn = Conn::init().await;
        let mut $tx = conn.begin().await;
    };
    (@inner tx: $tx:ident; user: $user:ident) => {
        let rs = <::rand::distr::Alphanumeric as ::rand::distr::SampleString>::sample_string(
            &::rand::distr::Alphanumeric,
            &mut ::rand::rng(),
            8,
        );
        let $user =
            headless_lms_models::users::insert($tx.as_mut(), headless_lms_models::PKeyPolicy::Generate, &format!("{rs}@example.com"), None, None)
                .await
                .unwrap();
    };
    (@inner tx: $tx:ident, user: $user:ident; org: $org:ident) => {
        let rs = <::rand::distr::Alphanumeric as ::rand::distr::SampleString>::sample_string(
            &::rand::distr::Alphanumeric,
            &mut ::rand::rng(),
            8,
        );
        let $org =
            headless_lms_models::organizations::insert($tx.as_mut(), headless_lms_models::PKeyPolicy::Generate, "", &rs, Some(""), false)
                .await
                .unwrap();
    };
    (@inner tx: $tx:ident, user: $user:ident, org: $org:ident; course: $course: ident) => {
        let rs = <::rand::distr::Alphanumeric as ::rand::distr::SampleString>::sample_string(
            &::rand::distr::Alphanumeric,
            &mut ::rand::rng(),
            8,
        );
        let app_config = init_app_conf().expect("Application Configuration initialization failed");
        let $course = headless_lms_models::library::content_management::create_new_course(
            $tx.as_mut(),
            &app_config,
            headless_lms_models::PKeyPolicy::Generate,
            headless_lms_models::courses::NewCourse {
                name: rs.clone(),
                slug: rs.clone(),
                organization_id: $org,
                language_code: "en".to_string(),
                teacher_in_charge_name: rs.clone(),
                teacher_in_charge_email: format!("{rs}@example.com"),
                description: "description".to_string(),
                is_draft: false,
                is_test_mode: false,
                is_unlisted: false,
                copy_user_permissions: false,
                is_joinable_by_code_only: false,
                join_code: None,
                ask_marketing_consent:false,
                flagged_answers_threshold: Some(3),
                can_add_chatbot: false,
            },
            $user,
            |_, _, _, _| unimplemented!(),
            |_| unimplemented!(),
        )
        .await
        .unwrap().0.id;
    };
    (@inner tx: $tx:ident, user: $user:ident, org: $org:ident, course: $course: ident; instance: $instance:ident) => {
        let $instance = headless_lms_models::course_instances::insert(
            $tx.as_mut(),
            headless_lms_models::PKeyPolicy::Generate,
            headless_lms_models::course_instances::NewCourseInstance {
                course_id: $course,
                name: Some("instance"),
                description: Some("instance"),
                teacher_in_charge_name: "teacher",
                teacher_in_charge_email: "teacher@example.com",
                support_email: None,
                opening_time: None,
                closing_time: None,
            },
        )
        .await
        .unwrap();
    };
    (@inner tx: $tx:ident, user: $user:ident, org: $org:ident, course: $course: ident, instance: $instance:ident; course_module: $course_module:ident) => {
        let $course_module = headless_lms_models::course_modules::insert($tx.as_mut(), headless_lms_models::PKeyPolicy::Generate, &headless_lms_models::course_modules::NewCourseModule::new($course, Some("extra module".to_string()), 999)).await.unwrap();
    };
    (@inner tx: $tx:ident, user: $user:ident, org: $org:ident, course: $course: ident, instance: $instance:ident, course_module: $course_module:ident; chapter: $chapter:ident) => {
        let $chapter = headless_lms_models::library::content_management::create_new_chapter(
            $tx.as_mut(),
            headless_lms_models::PKeyPolicy::Generate,
            &headless_lms_models::chapters::NewChapter {
                name: "chapter".to_string(),
                color: None,
                course_id: $course,
                chapter_number: 1,
                front_page_id: None,
                deadline: None,
                opens_at: None,
                course_module_id: Some($course_module.id),
                unlock_points_percentage_override: None,
                completion_points_percentage_override: None,
            },
            $user,
            |_, _, _, _| unimplemented!(),
            |_| unimplemented!(),
        )
        .await
        .unwrap().0.id;
    };
    (@inner tx: $tx:ident, user: $user:ident, org: $org:ident, course: $course: ident, instance: $instance:ident, course_module: $course_module:ident, chapter: $chapter:ident; page: $page:ident) => {

        let $page = headless_lms_models::pages::insert_page(
            $tx.as_mut(),
            headless_lms_models::pages::NewPage {
                exercises: vec![],
                exercise_slides: vec![],
                exercise_tasks: vec![],
                content: vec![],
                url_path: "/page".to_string(),
                title: "t".to_string(),
                course_id: Some($course),
                exam_id: None,
                chapter_id: Some($chapter),
                front_page_of_chapter_id: Some($chapter),
                content_search_language: None,
                hidden: false,
            },
            $user,
            |_, _, _, _| unimplemented!(),
            |_| unimplemented!(),
        )
        .await
        .unwrap().id;
    };
    (@inner tx: $tx:ident, user: $user:ident, org: $org:ident, course: $course: ident, instance: $instance:ident, course_module: $course_module:ident, chapter: $chapter:ident, page: $page:ident; exercise: $exercise:ident) => {
        let $exercise =
        headless_lms_models::exercises::insert($tx.as_mut(), headless_lms_models::PKeyPolicy::Generate, $course, "", $page, $chapter, 0)
            .await
            .unwrap();
    };
    (@inner tx: $tx:ident, user: $user:ident, org: $org:ident, course: $course: ident, instance: $instance:ident, course_module: $course_module:ident, chapter: $chapter:ident, page: $page:ident, exercise: $exercise:ident; slide: $exercise_slide:ident) => {
        let $exercise_slide =
               headless_lms_models::exercise_slides::insert($tx.as_mut(), headless_lms_models::PKeyPolicy::Generate, $exercise, 0)
                   .await
                   .unwrap();
    };
    (@inner tx: $tx:ident, user: $user:ident, org: $org:ident, course: $course: ident, instance: $instance:ident, course_module: $course_module:ident, chapter: $chapter:ident, page: $page:ident, exercise: $exercise:ident, slide: $exercise_slide:ident; task: $exercise_task:ident) => {
        let $exercise_task = headless_lms_models::exercise_tasks::insert(
            $tx.as_mut(),
            headless_lms_models::PKeyPolicy::Generate,
            headless_lms_models::exercise_tasks::NewExerciseTask {
                exercise_slide_id: $exercise_slide,
                exercise_type: "exercise_type".to_string(),
                assignment: vec![],
                public_spec: Some(serde_json::Value::Null),
                private_spec: Some(serde_json::Value::Null),
                model_solution_spec: Some(serde_json::Value::Null),
                order_number: 0,
            }
        )
        .await
        .unwrap();
    };


    // no ;
    (@inner tx: $tx:ident $(, $prev_name:ident: $prev_var:ident)+) => {
        insert_data!(@inner tx: $tx);
        insert_data!(@inner tx: $tx; $($prev_name: $prev_var),*);
    };
    // ;
    (@inner $($prev_name:ident: $prev_var:ident),*; $next_name:ident: $next_var:ident, $($tt:tt)*) => {
        insert_data!(@inner $($prev_name: $prev_var),*; $next_name: $next_var);
        insert_data!(@inner $($prev_name: $prev_var, )* $next_name: $next_var; $($tt)*);
    };
}
pub use crate::insert_data;

// checks that correct usage of the macro compiles
async fn _test() {
    insert_data!(:tx, user:u, org:o, course: c, instance: _instance, :course_module, chapter: c, :page, exercise: e, :slide, task: task);
    println!("{task}")
}
