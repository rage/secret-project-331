use headless_lms_base::config::ApplicationConfiguration;
use headless_lms_utils::file_store::local_file_store::LocalFileStore;
use sqlx::{Connection, PgConnection, Postgres, Transaction};
use std::collections::HashSet;
use std::env;
use std::fmt::Debug;
use std::time::Duration;
use tokio::sync::Mutex;
use uuid::Uuid;

use chrono::{Days, Utc};

use crate::{
    ModelResult, PKeyPolicy, chapters,
    chatbot_configurations::{self, NewChatbotConf},
    chatbot_conversation_message_messages::MessageRole,
    chatbot_conversation_message_reasoning::ChatbotConversationMessageReasoning,
    chatbot_conversation_message_tool_calls::{ChatbotConversationMessageToolCall, ToolKind},
    chatbot_conversation_message_tool_outputs::ChatbotConversationMessageToolOutput,
    chatbot_conversation_messages::{ChatbotConversationMessage, Message},
    chatbot_conversations, courses, database_sessions,
    exams::{self, NewExam},
    exercise_slide_submissions, exercise_task_gradings, exercise_task_submissions, exercises,
    lti::{
        LtiRegistrationState, lti_platform_deployments, lti_platform_link_users,
        lti_platform_registrations::{self, LtiPlatformRegistration, NewLtiPlatformRegistration},
        lti_platform_resource_links::{self, LtiPlatformResourceLink, NewLtiPlatformResourceLink},
        lti_score_changes::{self, LtiScoreChange, ScoreChangeKind},
        lti_scores,
        lti_tool_deployments::{self, LtiToolDeploymentScope},
        lti_tool_registrations::{self, LtiToolRegistration, NewLtiToolRegistration},
        lti_tool_resource_link_users,
        lti_tool_resource_links::{
            self, LtiToolPlacement, LtiToolResourceLink, LtiToolResourceLinkSettings,
            NewLtiToolResourceLink,
        },
        target::LtiTarget,
    },
    pages::{self, PageVisibility},
    user_course_settings, user_exercise_states,
};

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
    let _ = headless_lms_base::tracing::setup_tracing();

    // store initialized pool and return connection
    guard.replace(db.clone());
    db
}

/// The database for tests that commit their own fixtures: `DATABASE_URL_TEST`, else the test
/// database of the dev cluster.
pub fn test_database_url() -> String {
    env::var("DATABASE_URL_TEST").unwrap_or_else(|_| {
        if env::var_os("KUBERNETES_SERVICE_HOST").is_some() {
            "postgres://headless-lms:only-for-local-development-intentionally-public@postgres/headless_lms_test".to_string()
        } else {
            "postgres://headless-lms@localhost:54328/headless_lms_test".to_string()
        }
    })
}

/// Creates `<test database>_<suffix>` afresh from the migrations and returns its URL: a suite's own
/// database for tests that must commit fixtures, kept apart from the dev cluster and other suites.
///
/// Drops any existing database of that name first, so call it once per process and cache the URL,
/// and give each suite its own `suffix`. A concurrent run of the same suite, say from another
/// worktree, waits here until this process exits instead of dropping the database under it.
pub async fn recreate_isolated_database(suffix: &str) -> String {
    use sqlx::migrate::MigrateDatabase;

    let mut url = url::Url::parse(&test_database_url()).expect("a valid test database url");
    let name = format!("{}_{suffix}", url.path().trim_start_matches('/'));
    // Advisory locks are per database; this is the one `create_database` connects to as well.
    let mut maintenance_url = url.clone();
    maintenance_url.set_path("postgres");
    let mut lock_conn = PgConnection::connect(maintenance_url.as_str())
        .await
        .expect("connecting to the maintenance database");
    crate::advisory_locks::lock_for_session(&mut lock_conn, &name)
        .await
        .expect("locking the isolated database");
    url.set_path(&name);
    let url = url.to_string();
    if Postgres::database_exists(&url)
        .await
        .expect("checking for the isolated database")
    {
        Postgres::drop_database(&url)
            .await
            .expect("dropping the previous isolated database");
    }
    Postgres::create_database(&url)
        .await
        .expect("creating the isolated database");
    let mut conn = PgConnection::connect(&url)
        .await
        .expect("connecting to the isolated database");
    sqlx::migrate!("../migrations")
        .run(&mut conn)
        .await
        .expect("migrating the isolated database");
    // The lock lasts as long as the session, so keep the connection open until the process exits;
    // a failed setup drops it so a retry isn't left waiting.
    std::mem::forget(lock_conn);
    url
}

pub fn init_app_conf() -> ModelResult<ApplicationConfiguration> {
    let app_config = ApplicationConfiguration::mock_conf()?;
    Ok(app_config)
}

/// A file store for tests that only need download URLs, not stored bytes.
///
/// Built field-wise because `LocalFileStore::new` insists on `HEADLESS_LMS_CACHE_FILES_PATH`, which
/// no test environment sets; nothing here reaches the cache, and setting the variable from one test
/// would race every other test in the binary.
pub fn init_file_store() -> LocalFileStore {
    LocalFileStore {
        base_path: "uploads".into(),
        base_url: "http://localhost:3000".to_string(),
        cache_files_path: env::temp_dir(),
    }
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
        Tx(self.0.begin().await.expect("failed to begin test tx"))
    }

    pub async fn rollback(self) {
        self.0
            .rollback()
            .await
            .expect("failed to roll back test tx")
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

pub const TEST_HELPER_EXERCISE_SERVICE_NAME: &str = "exercise_type";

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
    // arg before potential ; has no name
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
        #[allow(unused_mut)]
        let mut $tx = conn.begin().await;
    };
    (@inner tx: $tx:ident; user: $user:ident) => {
        let rs = <::rand::distr::Alphanumeric as ::rand::distr::SampleString>::sample_string(
            &::rand::distr::Alphanumeric,
            &mut ::rand::rng(),
            8,
        );
        let $user =
            $crate::users::insert($tx.as_mut(), $crate::PKeyPolicy::Generate, &format!("{rs}@example.com"), None, None)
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
            $crate::organizations::insert($tx.as_mut(), $crate::PKeyPolicy::Generate, "", &rs, None, false)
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
        let $course = $crate::library::content_management::create_new_course(
            $tx.as_mut(),
            &app_config,
            $crate::PKeyPolicy::Generate,
            $crate::courses::NewCourse {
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
        let $instance = $crate::course_instances::insert(
            $tx.as_mut(),
            $crate::PKeyPolicy::Generate,
            $crate::course_instances::NewCourseInstance {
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
        let $course_module = $crate::course_modules::insert($tx.as_mut(), $crate::PKeyPolicy::Generate, &$crate::course_modules::NewCourseModule::new($course, Some("extra module".to_string()), 999)).await.unwrap();
    };
    (@inner tx: $tx:ident, user: $user:ident, org: $org:ident, course: $course: ident, instance: $instance:ident, course_module: $course_module:ident; chapter: $chapter:ident) => {
        let $chapter = $crate::library::content_management::create_new_chapter(
            $tx.as_mut(),
            $crate::PKeyPolicy::Generate,
            &$crate::chapters::NewChapter {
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
        let $page = $crate::pages::insert_page(
            $tx.as_mut(),
            $crate::pages::NewPage {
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
        $crate::exercises::insert($tx.as_mut(), $crate::PKeyPolicy::Generate, $course, "", $page, $chapter, 0)
            .await
            .unwrap();
    };
    (@inner tx: $tx:ident, user: $user:ident, org: $org:ident, course: $course: ident, instance: $instance:ident, course_module: $course_module:ident, chapter: $chapter:ident, page: $page:ident, exercise: $exercise:ident; slide: $exercise_slide:ident) => {
        let $exercise_slide =
               $crate::exercise_slides::insert($tx.as_mut(), $crate::PKeyPolicy::Generate, $exercise, 0)
                   .await
                   .unwrap();
    };
    (@inner tx: $tx:ident, user: $user:ident, org: $org:ident, course: $course: ident, instance: $instance:ident, course_module: $course_module:ident, chapter: $chapter:ident, page: $page:ident, exercise: $exercise:ident, slide: $exercise_slide:ident; task: $exercise_task:ident) => {
        let $exercise_task = $crate::exercise_tasks::insert(
            $tx.as_mut(),
            $crate::PKeyPolicy::Generate,
            $crate::exercise_tasks::NewExerciseTask {
                exercise_slide_id: $exercise_slide,
                exercise_type: TEST_HELPER_EXERCISE_SERVICE_NAME.to_string(),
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
#[allow(unused)]
async fn _test() {
    insert_data!(tx:t, user:u, org:o, course:c, instance:i, course_module:m, chapter:c, page:p, exercise:e, slide:s, task:tsk);
    insert_data!(:tx, :user, :org, :course, :instance, :course_module, :chapter, :page, :exercise, :slide, :task);
}

/// Inserts a publicly accessible chatbot configuration and a conversation for it, returning their
/// ids. Needs no course, which keeps a committed fixture small enough to delete again.
pub async fn insert_chatbot_conversation(conn: &mut PgConnection) -> (Uuid, Uuid) {
    insert_chatbot_conversation_suggesting_messages(conn, false).await
}

/// [insert_chatbot_conversation] with the configuration's next-message suggestions turned on or off.
pub async fn insert_chatbot_conversation_suggesting_messages(
    conn: &mut PgConnection,
    suggest_next_messages: bool,
) -> (Uuid, Uuid) {
    let unique = Uuid::new_v4().to_string();
    let configuration = chatbot_configurations::insert(
        conn,
        PKeyPolicy::Generate,
        NewChatbotConf {
            chatbot_name: unique.clone(),
            model_id: Uuid::new_v4(),
            publicly_accessible: true,
            suggest_next_messages,
            ..Default::default()
        },
    )
    .await
    .expect("the chatbot configuration is inserted");
    let conversation = chatbot_conversations::create_for_user_and_configuration(
        conn,
        PKeyPolicy::Generate,
        None,
        Some(unique),
        configuration.id,
    )
    .await
    .expect("the conversation is inserted");
    (configuration.id, conversation.id)
}

/// A text message of a chatbot conversation, ready to be inserted, with no token estimate.
pub fn chatbot_text_message(
    conversation_id: Uuid,
    message_role: MessageRole,
    text: &str,
    response_id: Option<&str>,
) -> ChatbotConversationMessage {
    ChatbotConversationMessage::text(
        conversation_id,
        message_role,
        text.to_string(),
        0,
        response_id.map(|id| id.to_string()),
    )
}

/// A tool call of a chatbot conversation, ready to be inserted.
pub fn chatbot_tool_call_message(
    conversation_id: Uuid,
    tool_call_id: &str,
    tool_kind: ToolKind,
    response_id: &str,
) -> ChatbotConversationMessage {
    ChatbotConversationMessage {
        conversation_id,
        message: Message::ToolCall(ChatbotConversationMessageToolCall {
            tool_name: "course_structure".to_string(),
            tool_call_id: tool_call_id.to_string(),
            tool_kind,
            response_id: response_id.to_string(),
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// The output that answers a [chatbot_tool_call_message], ready to be inserted.
pub fn chatbot_tool_output_message(
    conversation_id: Uuid,
    tool_call_id: &str,
    tool_kind: ToolKind,
    response_id: &str,
) -> ChatbotConversationMessage {
    ChatbotConversationMessage {
        conversation_id,
        message: Message::ToolOutput(ChatbotConversationMessageToolOutput {
            output: "output".to_string(),
            tool_call_id: tool_call_id.to_string(),
            tool_kind,
            response_id: response_id.to_string(),
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// A reasoning item of a chatbot conversation, ready to be inserted.
///
/// Only an item with `encrypted_content` can be replayed to the model, so a test asserting what a
/// later turn sends decides whether it has one.
pub fn chatbot_reasoning_message(
    conversation_id: Uuid,
    reasoning_id: &str,
    response_id: &str,
    encrypted_content: Option<&str>,
) -> ChatbotConversationMessage {
    ChatbotConversationMessage {
        conversation_id,
        message: Message::Reasoning(ChatbotConversationMessageReasoning {
            reasoning_id: reasoning_id.to_string(),
            response_id: response_id.to_string(),
            encrypted_content: encrypted_content.map(str::to_string),
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// An active platform with unique values. Its key is a URL that nothing serves.
pub async fn insert_lti_platform_registration(conn: &mut PgConnection) -> LtiPlatformRegistration {
    let issuer = format!("https://{}.example.com", Uuid::new_v4());
    lti_platform_registrations::insert(
        conn,
        PKeyPolicy::Generate,
        LtiRegistrationState::Active,
        &NewLtiPlatformRegistration {
            name: "Test platform".to_string(),
            client_id: Some(Uuid::new_v4().to_string()),
            auth_login_url: Some(format!("{issuer}/auth")),
            auth_token_url: Some(format!("{issuer}/token")),
            jwks_url: Some(format!("{issuer}/jwks")),
            issuer: Some(issuer),
            ..Default::default()
        },
    )
    .await
    .expect("the platform registration is inserted")
}

/// Edits the registration as it is now.
pub async fn edit_lti_platform_registration(
    conn: &mut PgConnection,
    id: Uuid,
    edit: impl FnOnce(&mut NewLtiPlatformRegistration),
) -> LtiPlatformRegistration {
    let now = lti_platform_registrations::get_by_id(conn, id)
        .await
        .expect("the platform registration exists");
    let shown = now.updated_at;
    let mut new = now.into();
    edit(&mut new);
    lti_platform_registrations::update(conn, id, shown, &new)
        .await
        .expect("the platform registration is edited")
        .expect("nobody else edited the platform registration")
}

/// Edits the registration as it is now.
pub async fn edit_lti_tool_registration(
    conn: &mut PgConnection,
    id: Uuid,
    edit: impl FnOnce(&mut NewLtiToolRegistration),
) -> LtiToolRegistration {
    let now = lti_tool_registrations::get_by_id(conn, id)
        .await
        .expect("the tool registration exists");
    let mut new = NewLtiToolRegistration {
        name: now.name,
        login_url: now.login_url,
        target_link_uri: now.target_link_uri,
        deep_linking_url: now.deep_linking_url,
        redirect_uris: now.redirect_uris,
        jwks_url: now.jwks_url,
        public_key_pem: now.public_key_pem,
        allowed_scopes: now.allowed_scopes,
        share_name: now.share_name,
        share_email: now.share_email,
        allow_media_capture: now.allow_media_capture,
        custom_parameters: serde_json::from_value(now.custom_parameters)
            .expect("the parameters are strings"),
        operator_name: now.operator_name,
        privacy_policy_url: now.privacy_policy_url,
    };
    edit(&mut new);
    lti_tool_registrations::update(conn, id, now.updated_at, &new)
        .await
        .expect("the tool registration is edited")
        .expect("nobody else edited the tool registration")
}

/// Edits the settings of the link as they are now.
pub async fn edit_lti_tool_link_settings(
    conn: &mut PgConnection,
    id: Uuid,
    edit: impl FnOnce(&mut LtiToolResourceLinkSettings),
) {
    let now = lti_tool_resource_links::get_by_id(conn, id)
        .await
        .expect("the resource link exists");
    let mut settings = LtiToolResourceLinkSettings {
        title: now.title,
        description: now.description,
        target_link_uri: now.target_link_uri,
        custom_parameters: serde_json::from_value(now.custom_parameters)
            .expect("the parameters are strings"),
        opens_in_new_window: now.opens_in_new_window,
    };
    edit(&mut settings);
    lti_tool_resource_links::update_settings(conn, id, &settings)
        .await
        .expect("the resource link is edited");
}

/// Makes `course` a version of `original` in another language, and returns their language group.
/// Pages and exercises stay unpaired.
pub async fn make_language_version(
    conn: &mut PgConnection,
    original: Uuid,
    course: Uuid,
    language_code: &str,
) -> Uuid {
    let language_group = courses::get_course_language_group_id(conn, original)
        .await
        .expect("the original course exists");
    courses::edit_for_testing(conn, course, |course| {
        course.language_code = language_code.to_string();
        course.course_language_group_id = language_group;
    })
    .await
    .expect("the course is moved to the language group");
    language_group
}

/// Something that may stop the launches and scores of a course's tool.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LtiToolChange {
    MakeCourseDraft(Uuid),
    DeleteCourse(Uuid),
    HidePagesOfCourse(Uuid),
    DeletePagesOfCourse(Uuid),
    /// The chapters open tomorrow.
    CloseChaptersOfCourse(Uuid),
    /// The chapters had their deadline yesterday.
    EndChaptersOfCourse(Uuid),
    DeleteExercise(Uuid),
    /// The exercise had its deadline yesterday.
    EndExercise(Uuid),
    StopUsingToolInExercise(Uuid),
    DeleteLinksOfCourse(Uuid),
    DeleteLink(Uuid),
    /// Removes all deployments of the tool.
    WithdrawTool(Uuid),
    DeactivateTool(Uuid),
    DeleteTool(Uuid),
    /// The user no longer takes any language version of the course.
    LeaveCourse {
        user: Uuid,
        course: Uuid,
    },
    ForgetLaunches {
        user: Uuid,
        link: Uuid,
    },
}

impl LtiToolChange {
    /// Fails if there is nothing to change.
    pub async fn apply(self, conn: &mut PgConnection) -> ModelResult<()> {
        let now = Utc::now();
        let (yesterday, tomorrow) = (now - Days::new(1), now + Days::new(1));
        match self {
            Self::MakeCourseDraft(id) => {
                courses::edit_for_testing(conn, id, |course| course.is_draft = true).await
            }
            Self::DeleteCourse(id) => {
                courses::edit_for_testing(conn, id, |course| course.deleted_at = Some(now)).await
            }
            Self::HidePagesOfCourse(course) => {
                for page in pages_of(conn, course).await? {
                    pages::edit_for_testing(conn, page, |page| page.hidden = true).await?;
                }
                Ok(())
            }
            Self::DeletePagesOfCourse(course) => {
                for page in pages_of(conn, course).await? {
                    pages::edit_for_testing(conn, page, |page| page.deleted_at = Some(now)).await?;
                }
                Ok(())
            }
            Self::CloseChaptersOfCourse(course) => {
                for chapter in chapters_of(conn, course).await? {
                    chapters::edit_for_testing(conn, chapter, |chapter| {
                        chapter.opens_at = Some(tomorrow);
                    })
                    .await?;
                }
                Ok(())
            }
            Self::EndChaptersOfCourse(course) => {
                for chapter in chapters_of(conn, course).await? {
                    chapters::edit_for_testing(conn, chapter, |chapter| {
                        chapter.deadline = Some(yesterday);
                    })
                    .await?;
                }
                Ok(())
            }
            Self::DeleteExercise(id) => {
                exercises::edit_for_testing(conn, id, |exercise| exercise.deleted_at = Some(now))
                    .await
            }
            Self::EndExercise(id) => exercises::set_deadline(conn, id, Some(yesterday)).await,
            Self::StopUsingToolInExercise(id) => {
                exercises::edit_for_testing(conn, id, |exercise| exercise.uses_lti_tool = false)
                    .await
            }
            Self::DeleteLinksOfCourse(course) => {
                let links = lti_tool_resource_links::get_by_course(conn, course).await?;
                assert_ne!(links, []);
                for link in links {
                    lti_tool_resource_links::delete(conn, link.id).await?;
                }
                Ok(())
            }
            Self::DeleteLink(id) => lti_tool_resource_links::delete(conn, id).await,
            Self::WithdrawTool(id) => {
                let deployments = lti_tool_deployments::get_by_registration(conn, id).await?;
                assert_ne!(deployments, []);
                for deployment in deployments {
                    lti_tool_deployments::delete(conn, deployment.id).await?;
                }
                Ok(())
            }
            Self::DeactivateTool(id) => {
                let inactive = LtiRegistrationState::Inactive;
                lti_tool_registrations::set_state(conn, id, inactive)
                    .await
                    .map(|_| ())
            }
            Self::DeleteTool(id) => lti_tool_registrations::delete(conn, id).await,
            Self::LeaveCourse { user, course } => {
                let group = courses::get_course_language_group_id(conn, course).await?;
                user_course_settings::delete_for_testing(conn, user, group).await
            }
            Self::ForgetLaunches { user, link } => {
                let launches = lti_tool_resource_link_users::get(conn, link, user)
                    .await?
                    .expect("the user has launched the link");
                lti_tool_resource_link_users::edit_for_testing(conn, launches.id, |launches| {
                    launches.deleted_at = Some(now);
                })
                .await
            }
        }
    }
}

async fn pages_of(conn: &mut PgConnection, course_id: Uuid) -> ModelResult<Vec<Uuid>> {
    let pages =
        pages::get_all_by_course_id_and_visibility(conn, course_id, PageVisibility::Any).await?;
    assert!(!pages.is_empty(), "the course has no pages");
    Ok(pages.iter().map(|page| page.id).collect())
}

async fn chapters_of(conn: &mut PgConnection, course_id: Uuid) -> ModelResult<Vec<Uuid>> {
    let chapters = chapters::get_course_chapters(conn, course_id).await?;
    assert!(!chapters.is_empty(), "the course has no chapters");
    Ok(chapters.iter().map(|chapter| chapter.id).collect())
}

/// The points of the user's live state in the exercise.
pub async fn exercise_points(
    conn: &mut PgConnection,
    user_id: Uuid,
    exercise_id: Uuid,
) -> Option<f32> {
    user_exercise_states::get_by_user_ids_and_exercise_id(conn, &[user_id], exercise_id)
        .await
        .expect("the state can be read")
        .first()
        .and_then(|state| state.score_given)
}

/// What the feedback on the user's latest answer to the exercise says.
pub async fn latest_feedback(
    conn: &mut PgConnection,
    user_id: Uuid,
    exercise_id: Uuid,
) -> Option<String> {
    let submissions =
        exercise_slide_submissions::get_users_submissions_for_exercise(conn, user_id, exercise_id)
            .await
            .expect("the submissions can be read");
    let latest = submissions.first().expect("the exercise is answered").id;
    let app_conf = init_app_conf().expect("the test configuration is valid");
    let tasks = exercise_task_submissions::get_by_exercise_slide_submission_id(
        conn,
        latest,
        &init_file_store(),
        &app_conf,
    )
    .await
    .expect("the task submissions can be read");
    exercise_task_gradings::get_by_exercise_task_submission_id(conn, tasks[0].id)
        .await
        .expect("the grading can be read")
        .expect("the answer is graded")
        .feedback_text
}

/// Removes the notes about the learner's scores and returns what they ask for, with their links.
pub async fn take_lti_score_changes(
    conn: &mut PgConnection,
    user_id: Uuid,
) -> Vec<(Uuid, ScoreChangeKind)> {
    take_lti_notes(conn, |note| note.user_id == Some(user_id))
        .await
        .into_iter()
        .map(|note| (note.lti_platform_resource_link_id, note.kind))
        .collect()
}

/// As [`take_lti_score_changes`], the notes about everyone's scores under the link.
pub async fn take_lti_link_score_changes(
    conn: &mut PgConnection,
    link_id: Uuid,
) -> Vec<ScoreChangeKind> {
    take_lti_notes(conn, |note| {
        note.lti_platform_resource_link_id == link_id && note.user_id.is_none()
    })
    .await
    .into_iter()
    .map(|note| note.kind)
    .collect()
}

/// Removes the wanted notes and returns them.
pub async fn take_lti_notes(
    conn: &mut PgConnection,
    is_wanted: impl Fn(&LtiScoreChange) -> bool,
) -> Vec<LtiScoreChange> {
    let mut notes = lti_score_changes::get_all(conn)
        .await
        .expect("the notes can be read");
    notes.retain(is_wanted);
    let ids: Vec<Uuid> = notes.iter().map(|note| note.id).collect();
    lti_score_changes::delete_for_testing(conn, &ids)
        .await
        .expect("the notes can be removed");
    notes
}

/// Removes all notes and returns the links that had any.
pub async fn take_noted_lti_links(conn: &mut PgConnection) -> HashSet<Uuid> {
    take_lti_notes(conn, |_| true)
        .await
        .into_iter()
        .map(|note| note.lti_platform_resource_link_id)
        .collect()
}

/// Merges the notes of a platform on which one learner has a score, and returns its row.
pub async fn merged_lti_score(conn: &mut PgConnection, registration_id: Uuid) -> Uuid {
    lti_score_changes::merge(conn, registration_id)
        .await
        .expect("the notes and scores can be read");
    let due = lti_scores::get_next_due(conn, registration_id)
        .await
        .expect("the notes and scores can be read");
    due.expect("a score is due").id
}

/// [`insert_lti_platform_resource_link`] that the users have opened.
pub async fn insert_opened_lti_platform_link(
    conn: &mut PgConnection,
    registration_id: Uuid,
    target: LtiTarget,
    users: &[Uuid],
) -> Uuid {
    let link = insert_lti_platform_resource_link(conn, registration_id, target)
        .await
        .id;
    for &user in users {
        lti_platform_link_users::record(conn, link, user, target, true)
            .await
            .expect("the opening is recorded");
    }
    link
}

/// A link that opens `target`, in a new deployment of the platform.
pub async fn insert_lti_platform_resource_link(
    conn: &mut PgConnection,
    registration_id: Uuid,
    target: LtiTarget,
) -> LtiPlatformResourceLink {
    let deployment = lti_platform_deployments::insert(
        conn,
        PKeyPolicy::Generate,
        registration_id,
        &Uuid::new_v4().to_string(),
        None,
    )
    .await
    .expect("the platform deployment is inserted");
    let line_item_url = format!(
        "https://platform.example.com/lineitems/{}/lineitem?type_id=1",
        deployment.id
    );
    let link = lti_platform_resource_links::store_launched(
        conn,
        NewLtiPlatformResourceLink {
            lti_platform_deployment_id: deployment.id,
            resource_link_id: "1",
            target,
            title: None,
            context_id: None,
            context_title: None,
            line_item_url: Some(&line_item_url),
            line_items_url: None,
            ags_scopes: &[],
        },
    )
    .await
    .expect("the platform resource link is inserted");
    let mut tx = conn.begin().await.expect("a transaction begins");
    lti_platform_resource_links::confirm_line_item(&mut tx, link.id, &line_item_url)
        .await
        .expect("the line item is put in use");
    take_lti_link_score_changes(&mut tx, link.id).await;
    tx.commit().await.expect("the transaction commits");
    lti_platform_resource_links::get_by_id(conn, link.id)
        .await
        .expect("the platform resource link is found")
}

/// An active tool with unique values. Its key is a URL that nothing serves.
pub async fn insert_lti_tool_registration(conn: &mut PgConnection) -> LtiToolRegistration {
    let client_id = Uuid::new_v4().to_string();
    let active = LtiRegistrationState::Active;
    lti_tool_registrations::insert(conn, PKeyPolicy::Generate, &client_id, active, &a_tool())
        .await
        .expect("the tool registration is inserted")
}

/// A tool that gets no personal data and has no scopes. Change it with `..a_tool()`.
pub fn a_tool() -> NewLtiToolRegistration {
    NewLtiToolRegistration {
        name: "Test tool".to_string(),
        login_url: "https://tool.example.com/login".to_string(),
        target_link_uri: "https://tool.example.com/launch".to_string(),
        redirect_uris: vec!["https://tool.example.com/launch".to_string()],
        jwks_url: Some("https://tool.example.com/jwks".to_string()),
        ..Default::default()
    }
}

/// A course link of the tool, which is made available in the course. Once per tool and course.
pub async fn insert_lti_tool_resource_link(
    conn: &mut PgConnection,
    registration_id: Uuid,
    course_id: Uuid,
) -> LtiToolResourceLink {
    lti_tool_deployments::insert(
        conn,
        PKeyPolicy::Generate,
        registration_id,
        LtiToolDeploymentScope::Course(course_id),
    )
    .await
    .expect("the deployment is inserted");
    lti_tool_resource_links::insert(
        conn,
        PKeyPolicy::Generate,
        &NewLtiToolResourceLink {
            lti_tool_registration_id: registration_id,
            course_id,
            placement: LtiToolPlacement::CourseLink,
            exercise_id: None,
            title: "Test link".to_string(),
            description: None,
            target_link_uri: None,
            custom_parameters: Default::default(),
            opens_in_new_window: false,
        },
    )
    .await
    .expect("the resource link is inserted")
}

/// The link of a tool's exercise, or without one, as the editor makes it before the page is saved.
pub async fn insert_lti_tool_exercise_link(
    conn: &mut PgConnection,
    registration_id: Uuid,
    course_id: Uuid,
    exercise_id: Option<Uuid>,
) -> LtiToolResourceLink {
    lti_tool_resource_links::insert(
        conn,
        PKeyPolicy::Generate,
        &NewLtiToolResourceLink {
            lti_tool_registration_id: registration_id,
            course_id,
            placement: LtiToolPlacement::Exercise,
            exercise_id,
            title: "Simulation".to_string(),
            description: None,
            target_link_uri: None,
            custom_parameters: Default::default(),
            opens_in_new_window: false,
        },
    )
    .await
    .expect("the resource link is inserted")
}

/// Makes the exercise one of an external tool. It has no link yet.
pub async fn use_lti_tool_in_exercise(conn: &mut PgConnection, exercise_id: Uuid) {
    exercises::edit_for_testing(conn, exercise_id, |exercise| exercise.uses_lti_tool = true)
        .await
        .expect("the exercise is updated");
}

/// An exam with no time window or questions.
pub async fn insert_lti_test_exam(conn: &mut PgConnection, organization_id: Uuid) -> Uuid {
    exams::insert(
        conn,
        PKeyPolicy::Generate,
        &NewExam {
            name: "Test exam".to_string(),
            starts_at: None,
            ends_at: None,
            time_minutes: 60,
            organization_id,
            minimum_points_treshold: 0,
            grade_manually: false,
        },
    )
    .await
    .expect("the exam is inserted")
}

/// The id of the connection's database session.
pub async fn backend_pid(conn: &mut PgConnection) -> i32 {
    database_sessions::get_own_pid(conn)
        .await
        .expect("the session has an id")
}

/// Runs `waiting`, which uses the session `waiter`, until it waits for a lock that the session
/// `holder` has. Fails if it finishes instead, or has not reached the lock in 30 seconds.
pub async fn run_until_blocked(
    observer: &mut PgConnection,
    waiting: &mut (impl Future<Output: Debug> + Unpin),
    waiter: i32,
    holder: i32,
) {
    let blocked = async {
        for _ in 0..600 {
            let is_blocked = database_sessions::is_blocked_by(observer, waiter, holder)
                .await
                .expect("the sessions can be looked up");
            if is_blocked {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("session {waiter} did not reach a lock of session {holder} in 30 seconds");
    };
    tokio::select! {
        result = waiting => panic!("session {waiter} finished without waiting: {result:?}"),
        () = blocked => {}
    }
}
