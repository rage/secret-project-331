/*!
Functions and structs for interacting with the database.

Each submodule corresponds to a database table.
*/
// we always use --document-private-items, so this warning is moot
#![allow(rustdoc::private_intra_doc_links)]
pub mod advisory_locks;
pub mod agent_changeset_calls;
pub mod agent_changeset_entities;
pub mod agent_changesets;
pub mod altcha_spent_challenges;
pub mod application_task_default_language_models;
pub mod certificate_configuration_to_requirements;
pub mod certificate_configurations;
pub mod certificate_fonts;
pub mod chapter_lock_action_logs;
pub mod chapters;
pub mod chatbot_action_logs;
pub mod chatbot_configurations;
pub mod chatbot_configurations_models;
pub mod chatbot_conversation_message_messages;
pub mod chatbot_conversation_message_reasoning;
pub mod chatbot_conversation_message_tool_calls;
pub mod chatbot_conversation_message_tool_outputs;
pub mod chatbot_conversation_messages;
pub mod chatbot_conversation_messages_citations;
pub mod chatbot_conversation_suggested_messages;
pub mod chatbot_conversations;
pub mod chatbot_page_sync_statuses;
pub mod cheating_confirmation_grade_snapshots;
pub mod cms_ai;
pub mod code_giveaway_codes;
pub mod code_giveaways;
pub mod completion_registration_credit_justifications;
pub mod course_audiences;
pub mod course_background_question_answers;
pub mod course_background_questions;
pub mod course_custom_privacy_policy_checkbox_texts;
pub mod course_designer_plan_members;
pub mod course_designer_plans;
pub mod course_designer_stage_workspace;
pub mod course_exams;
pub mod course_instance_enrollments;
pub mod course_instances;
pub mod course_language_groups;
pub mod course_model_solution_settings;
pub mod course_module_completion_registered_to_study_registries;
pub mod course_module_completions;
pub mod course_module_ending_questions;
pub mod course_module_ending_questions_answers;
pub mod course_module_ending_questions_follow_up;
pub mod course_module_suotar_configurations;
pub mod course_modules;
pub mod course_page_markdown_content;
pub mod course_prerequisites;
pub mod courses;
pub mod credit_registration_account_linking_emails;
pub mod credit_registration_admin_actions;
pub mod credit_registration_daily_snapshots;
pub mod credit_registration_enrolment_check_outcomes;
pub mod credit_registration_enrolment_check_signals;
pub mod credit_registration_enrolment_routes;
pub mod credit_registration_events;
pub mod credit_registration_notices;
pub mod credit_registration_old_account_cases;
pub mod credit_registration_phase_state;
pub mod credit_registration_roster_schedules;
pub mod credit_registration_sisu_code_checks;
pub mod credit_registration_verdicts;
pub mod credit_registrations;
pub mod email_address_mail_budgets;
pub mod email_deliveries;
pub mod email_layouts;
pub mod email_templates;
pub mod email_verification_tokens;
pub mod ended_processed_exams;
pub mod entity_history;
pub mod error;
pub mod errors;
pub mod exams;
pub mod exercise_answer_snapshots;
pub mod exercise_answer_uploads;
pub mod exercise_language_groups;
pub mod exercise_numbers;
pub mod exercise_repositories;
pub mod exercise_repository_ssh_host_keys;
pub mod exercise_reset_logs;
pub mod exercise_service_info;
pub mod exercise_services;
pub mod exercise_slide_submission_shares;
pub mod exercise_slide_submissions;
pub mod exercise_slides;
pub mod exercise_spec_uploads;
pub mod exercise_task_gradings;
pub mod exercise_task_regrading_submissions;
pub mod exercise_task_spec_files;
pub mod exercise_task_submission_files;
pub mod exercise_task_submissions;
pub mod exercise_tasks;
pub mod exercises;
pub mod external_completions;
pub mod external_courses;
pub mod external_credit_target_codes;
pub mod external_credit_targets;
pub mod feedback;
pub mod feedback_categories;
pub mod file_uploads;
pub mod flagged_answers;
pub mod generated_certificates;
pub mod glossary;
pub mod join_code_uses;
pub mod library;
pub mod marketing_consents;
pub mod material_references;
pub mod moocfi_handoff_continuations;
pub mod moocfi_outbound_handoffs;
pub mod moocfi_redeemed_inbound_handoffs;
pub mod oauth_access_token;
pub mod oauth_auth_code;
pub mod oauth_client;
pub mod oauth_device_codes;
pub mod oauth_dpop_proofs;
pub mod oauth_refresh_tokens;
pub mod oauth_user_client_scopes;
pub mod offered_answers_to_peer_review_temporary;
pub mod open_university_registration_links;
pub mod organizations;
pub mod other_domain_to_course_redirections;
pub mod page_audio_files;
pub mod page_history;
pub mod page_history_spec_files;
pub mod page_language_groups;
pub mod page_visit_datum;
pub mod page_visit_datum_daily_visit_hashing_keys;
pub mod page_visit_datum_summary_by_courses;
pub mod page_visit_datum_summary_by_courses_countries;
pub mod page_visit_datum_summary_by_courses_device_types;
pub mod page_visit_datum_summary_by_pages;
pub mod pages;
pub mod partner_block;
pub mod peer_or_self_review_configs;
pub mod peer_or_self_review_question_submissions;
pub mod peer_or_self_review_questions;
pub mod peer_or_self_review_submissions;
pub mod peer_review_queue_entries;
pub mod pending_roles;
pub mod playground_examples;
pub mod points_breakdowns;
pub mod privacy_link;
pub mod proposed_block_edits;
pub mod proposed_page_edits;
pub mod re_exports;
pub mod regradings;
pub mod rejected_exercise_slide_submissions;
pub mod repository_exercises;
pub mod research_forms;
pub mod roles;
pub mod secret;
pub mod sisu_api_calls;
pub mod sisu_catalog_codes;
pub mod sisu_catalog_documents;
pub mod sisu_catalog_findings;
pub mod sisu_catalog_read_through;
pub mod sisu_tracked_realisations;
pub mod staff_security_verified_browsers;
pub mod staff_security_verified_networks;
pub mod statement_timeout;
pub mod student_countries;
pub mod student_number_verification_tokens;
pub mod study_registry_registrars;
pub mod study_registry_student_number_conflicts;
pub mod suotar_api_calls;
pub mod suotar_circuit_breakers;
pub mod suotar_endpoint_rate_limits;
pub mod suspected_cheaters;
pub mod teacher_grading_decisions;
pub mod teacher_newsletter_delivery_periods;
pub mod teacher_newsletter_items;
pub mod teacher_newsletter_subscriptions;
pub mod url_redirections;
pub mod user_ai_usage_notice_acknowledgements;
pub mod user_chapter_locking_statuses;
pub mod user_course_exercise_service_variables;
pub mod user_course_settings;
pub mod user_details;
pub mod user_email_codes;
pub mod user_exercise_slide_states;
pub mod user_exercise_states;
pub mod user_exercise_task_states;
pub mod user_passwords;
pub mod user_research_consents;
pub mod users;
pub mod verified_student_numbers;

pub mod prelude;
#[cfg(any(test, feature = "test-helpers"))]
pub mod test_helper;

use exercises::Exercise;
use futures::future::BoxFuture;
use url::Url;
use user_exercise_states::UserExerciseState;
use uuid::Uuid;

pub use self::error::{HttpErrorType, ModelError, ModelErrorType, ModelResult};
use crate::prelude::*;

#[macro_use]
extern crate tracing;

/**
Helper struct to use with functions that insert data into the database.

## Examples

### Usage when inserting to a database

By calling `.into_uuid()` function implemented by `PKeyPolicy<Uuid>`, this enum can be used with
SQLX queries while letting the caller dictate how the primary key should be decided.

```no_check
# use headless_lms_models::{ModelResult, PKeyPolicy};
# use uuid::Uuid;
# use sqlx::PgConnection;
async fn insert(
    conn: &mut PgConnection,
    pkey_policy: PKeyPolicy<Uuid>,
) -> ModelResult<Uuid> {
    let res = sqlx::query!(
        "INSERT INTO organizations (id) VALUES ($1) RETURNING id",
        pkey_policy.into_uuid(),
    )
    .fetch_one(conn)
    .await?;
    Ok(res.id)
}

# async fn random_function(conn: &mut PgConnection) -> ModelResult<()> {
// Insert using generated id.
let foo_1_id = insert(conn, PKeyPolicy::Generate).await.unwrap();

// Insert using fixed id.
let uuid = Uuid::parse_str("8fce44cf-738e-4fc9-8d8e-47c350fd3a7f").unwrap();
let foo_2_id = insert(conn, PKeyPolicy::Fixed(uuid)).await.unwrap();
assert_eq!(foo_2_id, uuid);
# Ok(())
# }
```

### Usage in a higher-order function.

When `PKeyPolicy` is used with a higher-order function, an arbitrary struct can be provided
instead. The data can be mapped further by calling the `.map()` or `.map_ref()` methods.

```no_run
# use headless_lms_models::{ModelResult, PKeyPolicy};
# use uuid::Uuid;
# use sqlx::PgConnection;
# mod foos {
#   use headless_lms_models::{ModelResult, PKeyPolicy};
#   use uuid::Uuid;
#   use sqlx::PgConnection;
#   pub async fn insert(conn: &mut PgConnection, pkey_policy: PKeyPolicy<Uuid>) -> ModelResult<()> {
#       Ok(())
#   }
# }
# mod bars {
#   use headless_lms_models::{ModelResult, PKeyPolicy};
#   use uuid::Uuid;
#   use sqlx::PgConnection;
#   pub async fn insert(conn: &mut PgConnection, pkey_policy: PKeyPolicy<Uuid>) -> ModelResult<()> {
#       Ok(())
#   }
# }

struct FooBar {
    foo: Uuid,
    bar: Uuid,
}

async fn multiple_inserts(
    conn: &mut PgConnection,
    pkey_policy: PKeyPolicy<FooBar>,
) -> ModelResult<()> {
    foos::insert(conn, pkey_policy.map_ref(|x| x.foo)).await?;
    bars::insert(conn, pkey_policy.map_ref(|x| x.bar)).await?;
    Ok(())
}

# async fn some_function(conn: &mut PgConnection) {
// Insert using generated ids.
assert!(multiple_inserts(conn, PKeyPolicy::Generate).await.is_ok());

// Insert using fixed ids.
let foobar = FooBar {
    foo: Uuid::parse_str("52760668-cc9d-4144-9226-d2aacb83bea9").unwrap(),
    bar: Uuid::parse_str("ce9bd0cd-0e66-4522-a1b4-52a9347a115c").unwrap(),
};
assert!(multiple_inserts(conn, PKeyPolicy::Fixed(foobar)).await.is_ok());
# }
```
*/
pub enum PKeyPolicy<T> {
    /// Ids will be generated based on the associated data. Usually only used in
    /// local test environments where reproducible database states are desired.
    Fixed(T),
    /// Ids will be generated on the database level. This should be the default
    /// behavior.
    Generate,
}

impl<T> PKeyPolicy<T> {
    /// Gets reference to the fixed data, if there are any.
    pub fn fixed(&self) -> Option<&T> {
        match self {
            PKeyPolicy::Fixed(t) => Some(t),
            PKeyPolicy::Generate => None,
        }
    }

    /// Maps `PKeyPolicy<T>` to `PKeyPolicy<U>` by applying a function to the contained value.
    pub fn map<U, F>(self, f: F) -> PKeyPolicy<U>
    where
        F: FnOnce(T) -> U,
    {
        match self {
            PKeyPolicy::Fixed(x) => PKeyPolicy::Fixed(f(x)),
            PKeyPolicy::Generate => PKeyPolicy::Generate,
        }
    }

    /// Maps a reference of contained data in `Fixed(T)` to `PKeyPolicy<U>` by applying a function
    /// to the contained value. This is useful whenever a referenced value can be used instead of
    /// having to consume the original value.
    pub fn map_ref<U, F>(&self, f: F) -> PKeyPolicy<U>
    where
        F: FnOnce(&T) -> U,
    {
        match self {
            PKeyPolicy::Fixed(x) => PKeyPolicy::Fixed(f(x)),
            PKeyPolicy::Generate => PKeyPolicy::Generate,
        }
    }
}

impl PKeyPolicy<Uuid> {
    /// Maps into the contained `Uuid` value or generates a new one.
    pub fn into_uuid(self) -> Uuid {
        match self {
            PKeyPolicy::Fixed(uuid) => uuid,
            PKeyPolicy::Generate => Uuid::new_v4(),
        }
    }
}

/// A "trait alias" so this `for<'a>` ... string doesn't need to be repeated everywhere
/// Arguments:
///   `Url`: The URL that the request is sent to (the exercise service's endpoint)
///   `&str`: Exercise type/service slug
///   `Option<Value>`: The Json for the request, for example the private spec in a public spec request
///   `Option<RepositoryExercise>`: The current version of the repository exercise the task uses
pub trait SpecFetcher:
    for<'a> Fn(
    Url,
    &'a str,
    Option<&'a serde_json::Value>,
    Option<&'a repository_exercises::RepositoryExercise>,
) -> BoxFuture<'a, ModelResult<serde_json::Value>>
{
}

impl<
    T: for<'a> Fn(
        Url,
        &'a str,
        Option<&'a serde_json::Value>,
        Option<&'a repository_exercises::RepositoryExercise>,
    ) -> BoxFuture<'a, ModelResult<serde_json::Value>>,
> SpecFetcher for T
{
}

/// Either a course or exam id.
///
/// Exercises can either be part of courses or exams. Many user-related actions need to differentiate
/// between two, so `CourseOrExamId` helps when handling these separate scenarios.
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone, Copy, Hash)]
pub enum CourseOrExamId {
    Course(Uuid),
    Exam(Uuid),
}

impl CourseOrExamId {
    pub fn from_course_and_exam_ids(
        course_id: Option<Uuid>,
        exam_id: Option<Uuid>,
    ) -> ModelResult<Self> {
        match (course_id, exam_id) {
            (None, None) => Err(ModelError::new(
                ModelErrorType::Generic,
                "Expected either course or exam id, but neither were provided.",
                None,
            )),
            (Some(course_id), None) => Ok(Self::Course(course_id)),
            (None, Some(exam_id)) => Ok(Self::Exam(exam_id)),
            (Some(_), Some(_)) => Err(ModelError::new(
                ModelErrorType::Generic,
                "Expected either course or exam id, but both were provided.",
                None,
            )),
        }
    }

    pub fn to_course_and_exam_ids(&self) -> (Option<Uuid>, Option<Uuid>) {
        match self {
            CourseOrExamId::Course(course_id) => (Some(*course_id), None),
            CourseOrExamId::Exam(exam_id) => (None, Some(*exam_id)),
        }
    }
}

impl TryFrom<UserExerciseState> for CourseOrExamId {
    type Error = ModelError;

    fn try_from(user_exercise_state: UserExerciseState) -> Result<Self, Self::Error> {
        Self::from_course_and_exam_ids(user_exercise_state.course_id, user_exercise_state.exam_id)
    }
}

impl TryFrom<&UserExerciseState> for CourseOrExamId {
    type Error = ModelError;

    fn try_from(user_exercise_state: &UserExerciseState) -> Result<Self, Self::Error> {
        Self::from_course_and_exam_ids(user_exercise_state.course_id, user_exercise_state.exam_id)
    }
}

impl TryFrom<Exercise> for CourseOrExamId {
    type Error = ModelError;

    fn try_from(exercise: Exercise) -> Result<Self, Self::Error> {
        Self::from_course_and_exam_ids(exercise.course_id, exercise.exam_id)
    }
}

impl TryFrom<&Exercise> for CourseOrExamId {
    type Error = ModelError;

    fn try_from(exercise: &Exercise) -> Result<Self, Self::Error> {
        Self::from_course_and_exam_ids(exercise.course_id, exercise.exam_id)
    }
}
