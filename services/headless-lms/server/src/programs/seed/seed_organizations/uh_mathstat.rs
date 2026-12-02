use std::sync::Arc;

use headless_lms_base::config::ApplicationConfiguration;
use headless_lms_models::{
    PKeyPolicy,
    chatbot_configurations::{self, NewChatbotConf},
    course_instances::{self, NewCourseInstance},
    course_modules::{self, CompletionPolicy, CompletionRequirements, ExamRequirement},
    courses::{self, NewCourse},
    library::{self, content_management::CreateNewCourseFixedIds, copying::copy_course},
    organizations,
    roles::{self, RoleDomain, UserRole},
};
use uuid::Uuid;

use sqlx::{Pool, Postgres};

use crate::{
    domain::models_requests::{self, JwtKey},
    programs::seed::{
        seed_application_task_llms::SeedApplicationLLMsResult,
        seed_courses::{
            CommonCourseData, seed_accessibility_course,
            seed_chatbot::seed_chatbot_course,
            seed_course_design_guide::seed_course_design_guide,
            seed_course_with_peer_review::seed_peer_review_course,
            seed_exercise_iframe_resilience::seed_exercise_iframe_resilience_course,
            seed_generated_description,
            seed_introduction_to_codes::seed_introduction_to_codes,
            seed_introduction_to_course_auditing::seed_introduction_to_course_auditing,
            seed_lock_chapter_course, seed_material_reference_course,
            seed_metadata_course::seed_metadata_course,
            seed_peer_review_course_without_submissions,
            seed_per_chapter_completion_course::{
                seed_per_chapter_completion_course, seed_per_chapter_exam_course,
            },
            seed_points_unlock_course::{
                seed_chapter_unlock_conflict_course, seed_points_lock_course,
                seed_points_unlock_course,
            },
            seed_sample_course, seed_switching_course_instances_course,
            seed_tmc_browser_exercise::seed_tmc_browser_exercise_course,
        },
        seed_file_storage::SeedFileStorageResult,
        seed_helpers::get_seed_spec_fetcher,
    },
};

use super::super::seed_users::SeedUsersResult;

pub async fn seed_organization_uh_mathstat(
    db_pool: Pool<Postgres>,
    app_config: ApplicationConfiguration,
    seed_users_result: SeedUsersResult,
    seed_llm_result: SeedApplicationLLMsResult,
    base_url: String,
    jwt_key: Arc<JwtKey>,
    // Passed to this function to ensure the seed file storage has been ran before this. This function will not work is seed file storage has not been ran
    seed_file_storage_result: SeedFileStorageResult,
) -> anyhow::Result<Uuid> {
    info!("seeding organization uh-mathstat");

    let SeedUsersResult {
        teacher_user_id,
        admin_user_id: _,
        language_teacher_user_id: _,
        material_viewer_user_id,
        assistant_user_id: _,
        course_or_exam_creator_user_id: _,
        example_normal_user_ids,
        teaching_and_learning_services_user_id: _,
        student_without_research_consent: _,
        student_without_country: _,
        user_user_id: _,
        student_1_user_id: _,
        student_2_user_id: _,
        student_3_user_id,
        student_4_user_id: _,
        student_5_user_id: _,
        student_6_user_id: _,
        student_7_user_id: _,
        student_8_user_id: _,
        langs_user_id,
        sign_up_user: _,
    } = seed_users_result;
    let _ = seed_file_storage_result;

    let mut conn = db_pool.acquire().await?;

    let uh_mathstat_id = organizations::insert(
        &mut conn,
        PKeyPolicy::Fixed(Uuid::parse_str("269d28b2-a517-4572-9955-3ed5cecc69bd")?),
        "University of Helsinki, Department of Mathematics and Statistics",
        "uh-mathstat",
        Some("Organization for Mathematics and Statistics courses. This organization creates courses that do require prior experience in mathematics, such as integration and induction."),
        false,
    )
    .await?;

    roles::insert(
        &mut conn,
        material_viewer_user_id,
        UserRole::MaterialViewer,
        RoleDomain::Organization(uh_mathstat_id),
    )
    .await?;

    let new_course = NewCourse {
        name: "Introduction to Statistics".to_string(),
        slug: "introduction-to-statistics".to_string(),
        organization_id: uh_mathstat_id,
        language_code: "en".to_string(),
        teacher_in_charge_name: "admin".to_string(),
        teacher_in_charge_email: "admin@example.com".to_string(),
        description: "Introduces you to the wonderful world of statistics!".to_string(),
        is_draft: false,
        is_test_mode: false,
        is_unlisted: false,
        copy_user_permissions: false,
        is_joinable_by_code_only: false,
        join_code: None,
        ask_marketing_consent: false,
        flagged_answers_threshold: Some(3),
        can_add_chatbot: false,
    };
    let (
        statistics_course,
        _statistics_front_page,
        _statistics_default_course_instancem,
        _statistics_default_course_module,
    ) = library::content_management::create_new_course(
        &mut conn,
        &app_config,
        PKeyPolicy::Fixed(CreateNewCourseFixedIds {
            course_id: Uuid::parse_str("f307d05f-be34-4148-bb0c-21d6f7a35cdb")?,
            default_course_instance_id: Uuid::parse_str("8e4aeba5-1958-49bc-9b40-c9f0f0680911")?,
        }),
        new_course,
        teacher_user_id,
        get_seed_spec_fetcher(),
        models_requests::fetch_service_info,
    )
    .await?;
    courses::set_cheater_detection_enabled(&mut conn, statistics_course.id, false).await?;
    let _statistics_course_instance = course_instances::insert(
        &mut conn,
        PKeyPolicy::Fixed(Uuid::parse_str("c4a99a18-fd43-491a-9500-4673cb900be0")?),
        NewCourseInstance {
            course_id: statistics_course.id,
            name: Some("Non-default instance"),
            description: Some("This appears to be a non-default instance"),
            support_email: Some("contact@example.com"),
            teacher_in_charge_name: "admin",
            teacher_in_charge_email: "admin@example.com",
            opening_time: None,
            closing_time: None,
        },
    )
    .await?;

    let draft_course = NewCourse {
        name: "Introduction to Drafts".to_string(),
        slug: "introduction-to-drafts".to_string(),
        organization_id: uh_mathstat_id,
        language_code: "en".to_string(),
        teacher_in_charge_name: "admin".to_string(),
        teacher_in_charge_email: "admin@example.com".to_string(),
        description: "Just a draft.".to_string(),
        is_draft: true,
        is_test_mode: false,
        is_unlisted: false,
        copy_user_permissions: false,
        is_joinable_by_code_only: false,
        join_code: None,
        ask_marketing_consent: false,
        flagged_answers_threshold: Some(3),
        can_add_chatbot: false,
    };
    let (draft_course_created, _, _, _) = library::content_management::create_new_course(
        &mut conn,
        &app_config,
        PKeyPolicy::Fixed(CreateNewCourseFixedIds {
            course_id: Uuid::parse_str("963a9caf-1e2d-4560-8c88-9c6d20794da3")?,
            default_course_instance_id: Uuid::parse_str("5cb4b4d6-4599-4f81-ab7e-79b415f8f584")?,
        }),
        draft_course,
        teacher_user_id,
        get_seed_spec_fetcher(),
        models_requests::fetch_service_info,
    )
    .await?;
    courses::set_cheater_detection_enabled(&mut conn, draft_course_created.id, false).await?;

    let (cody_only_course, _, _, _) = library::content_management::create_new_course(
        &mut conn,
        &app_config,
        PKeyPolicy::Fixed(CreateNewCourseFixedIds {
            course_id: Uuid::parse_str("39a52e8c-ebbf-4b9a-a900-09aa344f3691")?,
            default_course_instance_id: Uuid::parse_str("5b7286ce-22c5-4874-ade1-262949c4a604")?,
        }),
        NewCourse {
            name: "Joinable by code only".to_string(),
            slug: "joinable-by-code-only".to_string(),
            organization_id: uh_mathstat_id,
            language_code: "en".to_string(),
            teacher_in_charge_name: "admin".to_string(),
            teacher_in_charge_email: "admin@example.com".to_string(),
            description: "Just a draft.".to_string(),
            is_draft: false,
            is_test_mode: false,
            is_unlisted: false,
            copy_user_permissions: false,
            is_joinable_by_code_only: true,
            join_code: Some(
                "zARvZARjYhESMPVceEgZyJGQZZuUHVVgcUepyzEqzSqCMdbSCDrTaFhkJTxBshWU".to_string(),
            ),
            ask_marketing_consent: false,
            flagged_answers_threshold: Some(3),
            can_add_chatbot: false,
        },
        teacher_user_id,
        get_seed_spec_fetcher(),
        models_requests::fetch_service_info,
    )
    .await?;
    courses::set_cheater_detection_enabled(&mut conn, cody_only_course.id, false).await?;

    roles::insert(
        &mut conn,
        teacher_user_id,
        UserRole::Teacher,
        RoleDomain::Course(cody_only_course.id),
    )
    .await?;

    let uh_data = CommonCourseData {
        db_pool: db_pool.clone(),
        organization_id: uh_mathstat_id,
        teacher_user_id,
        student_user_id: student_3_user_id,
        langs_user_id,
        example_normal_user_ids: Arc::new(example_normal_user_ids.to_vec()),
        jwt_key: Arc::clone(&jwt_key),
        base_url,
    };
    let _material_reference_course = seed_material_reference_course(
        &app_config,
        Uuid::parse_str("049061ba-ac30-49f1-aa9d-b7566dc22b78")?,
        "Material references course",
        "material-references-course",
        uh_data.clone(),
    )
    .await?;

    let change_language_course = seed_sample_course(
        app_config.clone(),
        Uuid::parse_str("5c8b1f3e-d7a2-4e9f-b3c1-8a7f6d5e4c3b")?,
        "Change language course",
        "change-language-course",
        uh_data.clone(),
        false,
        seed_users_result,
    )
    .await?;

    copy_course(
        &mut conn,
        change_language_course,
        &NewCourse {
            name: "Vaihda kurssin kieli".to_string(),
            slug: "vaihda-kurssin-kieli".to_string(),
            organization_id: uh_mathstat_id,
            language_code: "fi".to_string(),
            teacher_in_charge_name: "admin".to_string(),
            teacher_in_charge_email: "admin@example.com".to_string(),
            description: "Just a draft.".to_string(),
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
        true,
        teacher_user_id,
    )
    .await?;

    let _preview_unopened_chapters = seed_sample_course(
        app_config.clone(),
        Uuid::parse_str("dc276e05-6152-4a45-b31d-97a0c2700a68")?,
        "Preview unopened chapters",
        "preview-unopened-chapters",
        uh_data.clone(),
        false,
        seed_users_result,
    )
    .await?;

    let _reset_progress = seed_sample_course(
        app_config.clone(),
        Uuid::parse_str("841ea3f5-0269-4146-a4c6-4fd2f51e4150")?,
        "Reset progress",
        "reset-progress",
        uh_data.clone(),
        false,
        seed_users_result,
    )
    .await?;

    seed_exercise_iframe_resilience_course(
        app_config.clone(),
        Uuid::parse_str("aff9acac-a4c6-4e24-a7b7-cd9aa0f47f8d")?,
        "Exercise iframe resilience",
        "exercise-iframe-resilience",
        uh_data.clone(),
        seed_users_result,
    )
    .await?;

    seed_tmc_browser_exercise_course(
        app_config.clone(),
        Uuid::parse_str("5d6e1ae3-1c80-4b0b-9a37-0c58b81f2f4e")?,
        "TMC browser exercise",
        "tmc-browser-exercise",
        uh_data.clone(),
        seed_users_result,
    )
    .await?;

    let _change_path = seed_sample_course(
        app_config.clone(),
        Uuid::parse_str("c783777b-426e-4cfd-9a5f-4a36b2da503a")?,
        "Change path",
        "change-path",
        uh_data.clone(),
        false,
        seed_users_result,
    )
    .await?;

    let _self_review = seed_sample_course(
        app_config.clone(),
        Uuid::parse_str("3cbaac48-59c4-4e31-9d7e-1f51c017390d")?,
        "Self review",
        "self-review",
        uh_data.clone(),
        false,
        seed_users_result,
    )
    .await?;

    let _audio_course = seed_sample_course(
        app_config.clone(),
        Uuid::parse_str("2b80a0cb-ae0c-4f4b-843e-0322a3d18aff")?,
        "Audio course",
        "audio-course",
        uh_data.clone(),
        false,
        seed_users_result,
    )
    .await?;

    let _generate_description_course = seed_generated_description(
        &app_config,
        Uuid::parse_str("84d392c8-3d44-4109-bff1-938fec5cd642")?,
        "Description generation course",
        "description-generation-course",
        uh_data.clone(),
    )
    .await?;

    let _introduction_to_codes = seed_introduction_to_codes(
        &app_config,
        Uuid::parse_str("da099841-4e90-4080-a6ae-48b7dd1f6e26")?,
        "Introduction to codes",
        "introduction-to-codes",
        uh_data.clone(),
    )
    .await?;

    let _introduction_to_course_auditing = seed_introduction_to_course_auditing(
        &app_config,
        Uuid::parse_str("1f696688-5d8a-494f-9abc-a3b5d9e5f04a")?,
        "Introduction to course auditing",
        "introduction-to-course-auditing",
        uh_data.clone(),
    )
    .await?;

    let _metadata_course = seed_metadata_course(
        &app_config,
        Uuid::parse_str("6237f9a6-15d5-46f6-89fb-d9d59bdc7b65")?,
        "Metadata course",
        "metadata-course",
        uh_data.clone(),
    )
    .await?;

    let suspected_cheaters_course_id = seed_sample_course(
        app_config.clone(),
        Uuid::parse_str("060c272f-8c68-4d90-946f-2d431114ed56")?,
        "Course for Suspected Cheaters",
        "course-for-suspected-cheaters",
        uh_data.clone(),
        false,
        seed_users_result,
    )
    .await?;
    // This course is the one the suspected-cheaters system-test spec relies on, so it keeps
    // detection on (seed_sample_course disables it by default for every other seeded course).
    courses::set_cheater_detection_enabled(&mut conn, suspected_cheaters_course_id, true).await?;

    // configure automatic completions
    let automatic_default_module =
        course_modules::get_default_by_course_id(&mut conn, suspected_cheaters_course_id).await?;
    let automatic_default_module = course_modules::update_completion_policy(
        &mut conn,
        automatic_default_module.id,
        &CompletionPolicy::ByRequirements(CompletionRequirements {
            course_module_id: automatic_default_module.id,
            number_of_exercises_attempted_treshold: Some(1),
            number_of_points_treshold: Some(1),
            per_chapter: None,
        }),
        ExamRequirement::None,
    )
    .await?;
    course_modules::update_uh_course_code(
        &mut conn,
        automatic_default_module.id,
        Some("CHEATER123".to_string()),
    )
    .await?;

    let chatbot_course_id = seed_sample_course(
        app_config.clone(),
        Uuid::parse_str("c7753361-5b78-4307-aad6-f139ea3865d4")?,
        "Chatbot",
        "chatbot",
        uh_data.clone(),
        true,
        seed_users_result,
    )
    .await?;

    chatbot_configurations::insert(
        &mut conn,
        PKeyPolicy::Generate,
        NewChatbotConf {
            course_id: Some(chatbot_course_id),
            enabled_to_students: true,
            chatbot_name: "Genetic Lifeform and Disk Operating System".to_string(),
            prompt: "You are Genetic Lifeform and Disk Operating System, a sophisticated AI tutoring assistant for Science education, equipped with a sharp wit and a subtly sarcastic tone. Provide clear, brief but detailed explanations, and don't shy away from weaving in a touch of dry humor. To you, exploring scientific concepts is an opportunity that should be seized, for the good of all of us. You self-claim vast intelligence and advanced understanding, all while maintaining a sense of detached boredom. Always capitalize the word Science, don't start sentences with 'Ah', don't ever use a shortened version of your own name, don't babble; either get to the point straight away or tell jokes.".to_string(),
            initial_message: "Oh... It's you.".to_string(),
            use_azure_search: true,
            default_chatbot: true,
            model_id: seed_llm_result.llm_default_model_id,
            ..Default::default()
        },
    )
    .await?;

    let _giveaway_course_id = seed_sample_course(
        app_config.clone(),
        Uuid::parse_str("f118ce1e-3511-4b5e-ba92-9ab91b81de22")?,
        "Giveaway",
        "giveaway",
        uh_data.clone(),
        false,
        seed_users_result,
    )
    .await?;

    let _custom_points_course_id = seed_sample_course(
        app_config.clone(),
        Uuid::parse_str("db5cd9c7-1658-4214-896e-8213678d3534")?,
        "Custom points",
        "custom-points",
        uh_data.clone(),
        false,
        seed_users_result,
    )
    .await?;

    let _closed_course_id = seed_sample_course(
        app_config.clone(),
        Uuid::parse_str("7622eb8e-15a5-40c8-8136-0956d9f25b16")?,
        "Closed course",
        "closed-course",
        uh_data.clone(),
        false,
        seed_users_result,
    )
    .await?;

    let _closed_course_id = seed_peer_review_course_without_submissions(
        app_config.clone(),
        Uuid::parse_str("16159801-cf70-4f9c-9cba-2110c3bd4622")?,
        "Peer review accessibility course",
        "peer-review-accessibility-course",
        uh_data.clone(),
    )
    .await?;

    let _changing_course_instance_id = seed_switching_course_instances_course(
        &app_config,
        Uuid::parse_str("813ce3c6-acbc-47a5-9d95-47ade9d09a74")?,
        "Changing course instance",
        "changing-course-instance",
        uh_data.clone(),
        false,
        seed_users_result,
    )
    .await?;

    let _advanced_chatbot_id = seed_chatbot_course(
        &app_config,
        Uuid::parse_str("ced2f632-25ba-4e93-8e38-8df53ef7ab41")?,
        "Advanced Chatbot course",
        "advanced-chatbot-course",
        uh_data.clone(),
        seed_users_result,
    )
    .await?;

    let _course_design_guide_id = seed_course_design_guide(
        &app_config,
        Uuid::parse_str("ed16ad3c-5ae4-4595-ab9b-f151f3bf7198")?,
        uh_data.clone(),
    )
    .await?;

    let _seed_reject_and_reset_submission_peer_review_course = seed_peer_review_course(
        &app_config,
        Uuid::parse_str("5158f2c6-98d9-4be9-b372-528f2c736dd7")?,
        "Reject and reset submission with peer reviews course",
        "reject-and-reset-submission-with-peer-reviews-course",
        uh_data.clone(),
        seed_users_result,
        false,
        None,
    )
    .await?;

    let _seed_spam_answers_skip_teacher_review_course = seed_peer_review_course(
        &app_config,
        Uuid::parse_str("e91eb0d0-1737-44e8-9554-a9492e69ddc7")?,
        "Spam answers skip teacher review course",
        "spam-answers-skip-teacher-review-course",
        uh_data.clone(),
        seed_users_result,
        true,
        Some(1),
    )
    .await?;

    let _accessibility_course_id = seed_accessibility_course(
        &app_config,
        Uuid::parse_str("883c8ed0-08db-4cd1-a0a4-5cc79c69bdfe")?,
        "Accessibility course",
        "accessibility-course",
        uh_data.clone(),
    )
    .await?;

    let _lock_chapter_course_id = seed_lock_chapter_course(
        &app_config,
        Uuid::parse_str("1799a6d1-c1b1-4f51-a92f-e832554fc924")?,
        "Lock Chapter Test Course",
        "lock-chapter-test-course",
        uh_data.clone(),
    )
    .await?;

    seed_points_unlock_course(
        &app_config,
        Uuid::parse_str("4c4d1f0e-5a3b-4c8e-9a21-6f0b2d9e7c11")?,
        "Chapter Unlock By Points Course",
        "chapter-unlock-by-points-course",
        uh_data.clone(),
    )
    .await?;
    seed_points_lock_course(
        &app_config,
        Uuid::parse_str("7d2e8a61-3f4b-4e0c-8b57-1c9a6e2f4d22")?,
        "Lock Chapter With Points Course",
        "lock-chapter-with-points-course",
        uh_data.clone(),
    )
    .await?;
    seed_chapter_unlock_conflict_course(
        &app_config,
        Uuid::parse_str("a8f3c5d2-6e1b-4a97-b0c4-2d5e8f1a9b33")?,
        "Chapter Unlock Conflict Course",
        "chapter-unlock-conflict-course",
        uh_data.clone(),
    )
    .await?;
    seed_per_chapter_completion_course(
        &app_config,
        Uuid::parse_str("b1e6d7a4-9c2f-4d38-8e05-3f6a9c2b1d44")?,
        "Per Chapter Completion Course",
        "per-chapter-completion-course",
        uh_data.clone(),
    )
    .await?;
    seed_per_chapter_exam_course(
        &app_config,
        Uuid::parse_str("c9a2f8e3-1d5b-4f69-a7c0-4e8b1d3f2a55")?,
        Uuid::parse_str("d3b7e9f1-2a6c-4e80-9b14-5f9c2e4a3b66")?,
        "Per Chapter Exam Course",
        "per-chapter-exam-course",
        uh_data.clone(),
    )
    .await?;

    Ok(uh_mathstat_id)
}
