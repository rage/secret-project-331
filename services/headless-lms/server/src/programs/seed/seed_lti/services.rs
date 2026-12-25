//! LTI exercises and their scores.

use anyhow::ensure;
use chrono::{DateTime, Duration, Utc};
use headless_lms_lti::platform::ags::receive_score;
use headless_lms_lti::platform::exercise::ToolScoreOutcome;
use headless_lms_lti::platform::token::GRANTABLE_SCOPES;
use headless_lms_lti::protocol::ags::{
    ActivityProgress, GradingProgress, ReceivedScore, SCOPE_LINE_ITEM,
};
use headless_lms_models::PKeyPolicy;
use headless_lms_models::chapters::NewChapter;
use headless_lms_models::course_instances::CourseInstance;
use headless_lms_models::courses::{Course, NewCourse};
use headless_lms_models::exercises::{LTI_TOOL_EXERCISE_TYPE, lti_task_spec};
use headless_lms_models::library::content_management::{self, CreateNewCourseFixedIds};
use headless_lms_models::lti::LtiRegistrationState;
use headless_lms_models::lti::lti_tool_deployments::{self, LtiToolDeploymentScope};
use headless_lms_models::lti::lti_tool_registrations::{self, NewLtiToolRegistration};
use headless_lms_models::lti::lti_tool_resource_links::{
    self, LtiToolPlacement, NewLtiToolResourceLink,
};
use headless_lms_models::lti::{lti_tool_resource_link_users, lti_tool_user_ids};
use headless_lms_models::pages::{
    CmsPageExercise, CmsPageExerciseSlide, CmsPageExerciseTask, CmsPageUpdate,
};
use headless_lms_utils::attributes;
use headless_lms_utils::document_schema_processor::GutenbergBlock;
use serde_json::json;
use sqlx::PgConnection;
use uuid::{Uuid, uuid};

use super::LtiSeedContext;
use crate::domain::models_requests;
use crate::programs::seed::seed_helpers::{
    create_page, enroll, get_seed_spec_fetcher, insert_user_with_verified_email, paragraph,
};

pub const SERVICES_TOOL_ID: Uuid = uuid!("171d0000-0000-4a5e-9e6e-c0de00000001");
pub const SERVICES_TOOL_CLIENT_ID: &str = "lti-services-tool";
const SERVICES_COURSE_ID: Uuid = uuid!("171d0000-0000-4a5e-9e6e-c0de00000003");
const SERVICES_COURSE_INSTANCE_ID: Uuid = uuid!("171d0000-0000-4a5e-9e6e-c0de00000004");
const EXERCISE_COURSE_ID: Uuid = uuid!("171d0000-0000-4a5e-9e6e-c0de00000020");
const EXERCISE_COURSE_INSTANCE_ID: Uuid = uuid!("171d0000-0000-4a5e-9e6e-c0de00000021");
const EXERCISE_LINK_ID: Uuid = uuid!("171d0000-0000-4a5e-9e6e-c0de00000023");
const EXERCISE_ID: Uuid = uuid!("171d0000-0000-4a5e-9e6e-c0de00000024");
const CLOSED_LINK_ID: Uuid = uuid!("171d0000-0000-4a5e-9e6e-c0de00000201");
const CLOSED_EXERCISE_ID: Uuid = uuid!("171d0000-0000-4a5e-9e6e-c0de00000202");
const SCORED_LEARNER_SUB: &str = "171d0000-0000-4a5e-9e6e-c0de00000401";
const OTHER_TOOL_ID: Uuid = uuid!("171d0000-0000-4a5e-9e6e-c0de00000301");
const LAB_LINK_ID: Uuid = uuid!("171d0000-0000-4a5e-9e6e-c0de00000311");
const LAB_EXERCISE_ID: Uuid = uuid!("171d0000-0000-4a5e-9e6e-c0de00000312");
/// The public half of the LTI development key, so that the specs can sign as the tool.
const SERVICES_TOOL_PUBLIC_KEY: &str = include_str!("services_tool_public_key.pem");

/// Seeds a tool with exercises, some of them with its scores.
pub async fn seed(context: &LtiSeedContext) -> anyhow::Result<()> {
    let mut conn = context.db_pool.acquire().await?;
    lti_tool_registrations::insert(
        &mut conn,
        PKeyPolicy::Fixed(SERVICES_TOOL_ID),
        SERVICES_TOOL_CLIENT_ID,
        LtiRegistrationState::Active,
        &new_tool("Services test tool"),
    )
    .await?;
    seed_course(&mut conn, context).await?;
    seed_exercise_course(&mut conn, context).await
}

/// Calls the platform's services in the system tests.
fn new_tool(name: &str) -> NewLtiToolRegistration {
    NewLtiToolRegistration {
        name: name.to_string(),
        login_url: "http://lti-tool.test/login".to_string(),
        target_link_uri: "http://lti-tool.test/launch".to_string(),
        redirect_uris: vec!["http://lti-tool.test/launch".to_string()],
        public_key_pem: Some(SERVICES_TOOL_PUBLIC_KEY.to_string()),
        // The last one is allowed here to show that the platform still refuses it.
        allowed_scopes: GRANTABLE_SCOPES
            .into_iter()
            .chain([SCOPE_LINE_ITEM])
            .map(str::to_string)
            .collect(),
        ..Default::default()
    }
}

/// Of an exercise.
fn new_link(tool_id: Uuid, course_id: Uuid, title: &str) -> NewLtiToolResourceLink {
    NewLtiToolResourceLink {
        lti_tool_registration_id: tool_id,
        course_id,
        placement: LtiToolPlacement::Exercise,
        exercise_id: None,
        title: title.to_string(),
        description: None,
        target_link_uri: None,
        custom_parameters: Default::default(),
        opens_in_new_window: true,
    }
}

/// Creates a published course that differs from the other LTI courses only in what is given.
pub(super) async fn create_course(
    conn: &mut PgConnection,
    context: &LtiSeedContext,
    ids: CreateNewCourseFixedIds,
    name: &str,
    slug: &str,
    description: &str,
) -> anyhow::Result<(Course, CourseInstance)> {
    let (course, _, instance, _) = content_management::create_new_course(
        conn,
        &context.app_config,
        PKeyPolicy::Fixed(ids),
        NewCourse {
            name: name.to_string(),
            slug: slug.to_string(),
            organization_id: context.organization_id,
            language_code: "en".to_string(),
            teacher_in_charge_name: "admin".to_string(),
            teacher_in_charge_email: "admin@example.com".to_string(),
            description: description.to_string(),
            is_draft: false,
            is_test_mode: false,
            is_unlisted: false,
            copy_user_permissions: false,
            is_joinable_by_code_only: false,
            join_code: None,
            ask_marketing_consent: false,
            flagged_answers_threshold: Some(3),
            can_add_chatbot: false,
        },
        context.users.admin_user_id,
        get_seed_spec_fetcher(),
        models_requests::fetch_service_info,
    )
    .await?;
    Ok((course, instance))
}

async fn create_chapter(
    conn: &mut PgConnection,
    context: &LtiSeedContext,
    course_id: Uuid,
    name: &str,
) -> anyhow::Result<Uuid> {
    let (chapter, _) = content_management::create_new_chapter(
        conn,
        PKeyPolicy::Generate,
        &NewChapter {
            name: name.to_string(),
            color: None,
            course_id,
            chapter_number: 1,
            front_page_id: None,
            opens_at: Some(Utc::now()),
            deadline: None,
            course_module_id: None,
            unlock_points_percentage_override: None,
            completion_points_percentage_override: None,
        },
        context.users.admin_user_id,
        get_seed_spec_fetcher(),
        models_requests::fetch_service_info,
    )
    .await?;
    Ok(chapter.id)
}

/// A course that has the tool, with a learner who has launched its exercise, which is past its deadline.
async fn seed_course(conn: &mut PgConnection, context: &LtiSeedContext) -> anyhow::Result<()> {
    let (course, instance) = create_course(
        conn,
        context,
        CreateNewCourseFixedIds {
            course_id: SERVICES_COURSE_ID,
            default_course_instance_id: SERVICES_COURSE_INSTANCE_ID,
        },
        "LTI services",
        "lti-services",
        "Has a tool that calls the platform's services.",
    )
    .await?;
    let learner = seed_user(conn, 0x11, "learner-1").await?;
    enroll(conn, learner, course.id, instance.id).await?;

    lti_tool_deployments::insert(
        conn,
        PKeyPolicy::Generate,
        SERVICES_TOOL_ID,
        LtiToolDeploymentScope::Course(course.id),
    )
    .await?;
    let name = "Closed tool exercise";
    lti_tool_resource_links::insert(
        conn,
        PKeyPolicy::Fixed(CLOSED_LINK_ID),
        &new_link(SERVICES_TOOL_ID, course.id, name),
    )
    .await?;
    let chapter_id = create_chapter(conn, context, course.id, "Tools").await?;
    let yesterday = Utc::now() - Duration::days(1);
    create_page(
        conn,
        course.id,
        context.users.admin_user_id,
        Some(chapter_id),
        exercise_page(
            CLOSED_LINK_ID,
            CLOSED_EXERCISE_ID,
            name,
            "/chapter-1/closed",
            Some(yesterday),
        ),
    )
    .await?;
    lti_tool_resource_link_users::record(conn, CLOSED_LINK_ID, learner).await?;
    // Specs send scores for this id.
    lti_tool_user_ids::insert(conn, SERVICES_TOOL_ID, learner, &SCORED_LEARNER_SUB.into()).await?;
    Ok(())
}

/// A course with an exercise of each tool. Only the first tool can show submitted work. Both have
/// scored student 4; the first has not scored student 5, and a spec scores student 3.
async fn seed_exercise_course(
    conn: &mut PgConnection,
    context: &LtiSeedContext,
) -> anyhow::Result<()> {
    let (course, instance) = create_course(
        conn,
        context,
        CreateNewCourseFixedIds {
            course_id: EXERCISE_COURSE_ID,
            default_course_instance_id: EXERCISE_COURSE_INSTANCE_ID,
        },
        "LTI exercise",
        "lti-exercise",
        "Has exercises that external tools provide.",
    )
    .await?;
    let scored = context.users.student_4_user_id;
    for learner in [
        context.users.student_3_user_id,
        scored,
        context.users.student_5_user_id,
    ] {
        enroll(conn, learner, course.id, instance.id).await?;
    }
    lti_tool_registrations::insert(
        conn,
        PKeyPolicy::Fixed(OTHER_TOOL_ID),
        "lti-other-services-tool",
        LtiRegistrationState::Active,
        &new_tool("Other services test tool"),
    )
    .await?;
    let chapter_id = create_chapter(conn, context, course.id, "Simulations").await?;
    for (tool_id, link_id, exercise_id, name, url_path, points, comment) in [
        (
            SERVICES_TOOL_ID,
            EXERCISE_LINK_ID,
            EXERCISE_ID,
            "Simulation",
            "/chapter-1/simulation",
            3.0,
            Some("Well done.\nThe <b>last</b> part is missing."),
        ),
        (
            OTHER_TOOL_ID,
            LAB_LINK_ID,
            LAB_EXERCISE_ID,
            "Lab work",
            "/chapter-1/lab-work",
            2.0,
            None,
        ),
    ] {
        lti_tool_deployments::insert(
            conn,
            PKeyPolicy::Generate,
            tool_id,
            LtiToolDeploymentScope::Course(course.id),
        )
        .await?;
        lti_tool_resource_links::insert(
            conn,
            PKeyPolicy::Fixed(link_id),
            &new_link(tool_id, course.id, name),
        )
        .await?;
        create_page(
            conn,
            course.id,
            context.users.admin_user_id,
            Some(chapter_id),
            exercise_page(link_id, exercise_id, name, url_path, None),
        )
        .await?;

        // A learner's launch and the tool's score.
        lti_tool_resource_link_users::record(conn, link_id, scored).await?;
        let sub = lti_tool_user_ids::sub_for(conn, tool_id, scored).await?;
        let outcome = receive_score(
            conn,
            tool_id,
            link_id,
            &ReceivedScore {
                user_id: sub.into(),
                score_given: Some(points),
                score_maximum: Some(4.0),
                activity_progress: ActivityProgress::Completed,
                grading_progress: GradingProgress::FullyGraded,
                timestamp: Utc::now(),
                comment: comment.map(str::to_string),
                submitted_at: None,
            },
            Utc::now(),
        )
        .await?;
        ensure!(
            outcome == ToolScoreOutcome::Recorded,
            "the score was not recorded: {}",
            outcome.as_str()
        );
    }
    Ok(())
}

/// A page with one exercise of the link's tool.
fn exercise_page(
    link_id: Uuid,
    exercise_id: Uuid,
    name: &str,
    url_path: &str,
    deadline: Option<DateTime<Utc>>,
) -> CmsPageUpdate {
    let id = |number: u128| Uuid::from_u128(exercise_id.as_u128() + number);
    let slide_id = id(1);
    CmsPageUpdate {
        url_path: url_path.to_string(),
        title: name.to_string(),
        chapter_id: None,
        hidden: false,
        content: vec![
            // Has the page's main heading.
            GutenbergBlock::hero_section(name, "An exercise in an external tool."),
            GutenbergBlock {
                client_id: id(3),
                name: "moocfi/exercise".to_string(),
                is_valid: true,
                attributes: attributes! {
                    "id": exercise_id,
                    "name": name,
                    "dropCap": false,
                },
                inner_blocks: vec![],
            },
        ],
        exercises: vec![CmsPageExercise {
            id: exercise_id,
            name: name.to_string(),
            order_number: 0,
            score_maximum: 10,
            max_tries_per_slide: None,
            limit_number_of_tries: false,
            deadline,
            needs_peer_review: false,
            needs_self_review: false,
            peer_or_self_review_config: None,
            peer_or_self_review_questions: None,
            use_course_default_peer_or_self_review_config: false,
            teacher_reviews_answer_after_locking: false,
            uses_lti_tool: true,
        }],
        exercise_slides: vec![CmsPageExerciseSlide {
            id: slide_id,
            exercise_id,
            order_number: 0,
        }],
        exercise_tasks: vec![CmsPageExerciseTask {
            id: id(2),
            exercise_slide_id: slide_id,
            assignment: json!([paragraph("Run the simulation twice.", id(4))]),
            exercise_type: LTI_TOOL_EXERCISE_TYPE.to_string(),
            private_spec: Some(lti_task_spec(link_id)),
            order_number: 0,
            private_spec_files: vec![],
            repository_exercise_id: None,
        }],
    }
}

async fn seed_user(conn: &mut PgConnection, number: u128, name: &str) -> anyhow::Result<Uuid> {
    insert_user_with_verified_email(
        conn,
        PKeyPolicy::Fixed(Uuid::from_u128(SERVICES_TOOL_ID.as_u128() + number)),
        &format!("lti-services-{name}@example.com"),
        Some("Services"),
        Some(name),
    )
    .await
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use headless_lms_base::config::LtiConfiguration;
    use headless_lms_lti::keys::{LtiSigner, rsa_public_key_from_pem};
    use headless_lms_models::test_helper::{init_app_conf, recreate_isolated_database};
    use headless_lms_models::{exercises, organizations, user_exercise_states};
    use sqlx::PgPool;

    use super::*;
    use crate::domain::models_requests::JwtKey;
    use crate::programs::seed::{seed_helpers::init_seed_spec_fetcher, seed_users::seed_users};

    /// The seed runs without exercise services, so a mistake in it shows before the system tests.
    #[tokio::test]
    async fn the_seed_has_scored_exercises() {
        let url = recreate_isolated_database("lti_services_seed").await;
        let db_pool = PgPool::connect(&url).await.unwrap();
        let mut conn = db_pool.acquire().await.unwrap();
        let organization_id = organizations::insert(
            &mut conn,
            PKeyPolicy::Generate,
            "LTI fixtures",
            "lti",
            None,
            false,
        )
        .await
        .unwrap();
        let context = LtiSeedContext {
            users: seed_users(db_pool.clone()).await.unwrap(),
            db_pool,
            app_config: init_app_conf().unwrap(),
            organization_id,
            base_url: "http://project-331.local".to_string(),
            jwt_key: Arc::new(JwtKey::test_key()),
        };
        // Fails only if another test has done it.
        let _ = init_seed_spec_fetcher(context.base_url.clone(), context.jwt_key.clone());
        seed(&context).await.unwrap();

        for (id, points) in [(EXERCISE_ID, 7.5), (LAB_EXERCISE_ID, 5.0)] {
            let exercise = exercises::get_by_id(&mut conn, id).await.unwrap();
            let state = user_exercise_states::get_users_current_by_exercise(
                &mut conn,
                context.users.student_4_user_id,
                &exercise,
            )
            .await
            .unwrap();
            assert_eq!(state.score_given, Some(points));
        }
    }

    #[test]
    fn the_seeded_tool_has_the_development_key() {
        let seeded = rsa_public_key_from_pem(SERVICES_TOOL_PUBLIC_KEY).unwrap();
        let signer = LtiSigner::from_config(&LtiConfiguration::mock_conf()).unwrap();
        assert_eq!(seeded.algorithm, signer.public_keys().keys[0].algorithm);
    }
}
