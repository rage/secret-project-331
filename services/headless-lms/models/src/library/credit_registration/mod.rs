//! The credit registration pipeline's rules, which the worker crate's phases apply.
//!
//! The pure half decides what each move does to a row (`outcomes`), how long to wait and what may
//! be retried (`backoff`, `classification`), what gets registered (`payload`, `grade_mapping`,
//! `enrolment_selection`), and what personal data is removed from what is kept (`scrub`). The rest are database steps
//! the phases run, such as `materialize`, `preconditions`, `enrolment_checks` and `account_linking`.
//! Every state change goes through `credit_registrations::transition`.

pub mod account_linking;
pub mod backoff;
pub mod classification;
pub mod config_validation;
pub mod course_unit_poll_slots;
pub mod enrolment_check_schedule;
pub mod enrolment_checks;
pub mod enrolment_selection;
pub mod grade_mapping;
pub mod hand_check_emails;
pub mod legacy_mirror;
pub mod likely_ignoring;
pub mod materialize;
pub mod moocfi_grade;
pub mod moocfi_recheck;
pub mod moocfi_report;
pub mod old_account;
pub mod outcomes;
pub mod payload;
pub mod pending_reason;
pub mod preconditions;
pub mod scrub;
pub mod sisu_day_gap;
pub mod sisu_name;
pub mod sisu_rejection;
pub mod student_facing_status;
pub mod student_notifications;
pub mod student_number;
pub mod student_number_change;
pub mod student_progress;
pub mod study_registry;
pub mod subject_withdrawal;
pub mod submission_context;
pub mod takeover;
pub mod timeline;

// Only symbols reached from outside this module in more than one place are hoisted here; everything
// else goes through its submodule's own path (`credit_registration::submodule::Item`).
pub use pending_reason::{
    CreditRegistrationPendingReason, PendingPreconditions, PendingReasonCounts,
};
pub use student_facing_status::{StageMatch, StudentFacingCreditRegistrationStatus};
