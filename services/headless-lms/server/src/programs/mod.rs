/*!
Executable programs that can be started. Contains for example the server program, background services, and utility programs.
*/
pub mod calculate_page_visit_stats;
pub mod chatbot_syncer;
pub mod course_designer_weekly_digest;
pub mod credit_registration_workers;
pub mod doc_file_generator;
pub mod email_deliver;
pub mod ended_exams_processor;
pub mod exercise_answer_upload_reaper;
pub mod exercise_spec_upload_reaper;
pub mod lti_failure_digest;
pub mod lti_reaper;
pub mod lti_syncer;
pub mod mailchimp_syncer;
pub mod open_university_registration_link_fetcher;
pub mod peer_review_updater;
pub mod regrader;
pub mod seed;
pub mod service_info_fetcher;
pub mod sorter;
pub mod start_server;
pub mod sync_tmc_users;
pub mod teacher_newsletter;
