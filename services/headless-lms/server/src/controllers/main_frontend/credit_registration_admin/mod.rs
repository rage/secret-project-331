/*!
Handlers for HTTP requests to `/api/v0/main-frontend/credit-registration-admin`.

Every mutating handler writes its `credit_registration_admin_actions` row in the transaction that has
the effect. Admins see recipient addresses and the study registry bodies in full; the
registry's own error text is returned to nobody.
*/

mod account_linking;
mod api_log;
mod audit;
mod courses;
mod dashboard;
mod enrolment_checks;
mod errors;
mod history;
mod ledger;
mod likely_ignoring_batch;
mod look_into;
mod materialize;
mod phases;
mod reconciliation;
mod sisu_catalog;
mod student_numbers;

use std::collections::HashMap;

use headless_lms_base::config::ApplicationConfiguration;
use headless_lms_models::credit_registration_account_linking_emails::{
    self, CreditRegistrationAccountLinkingEmail,
};
use headless_lms_models::credit_registration_admin_actions::{
    self, CreditRegistrationAdminAction, CreditRegistrationAdminActionTarget, GLOBAL_ADMIN_ROLE,
    ManualLinkingEmailSend, NewCreditRegistrationAdminAction,
};
use headless_lms_models::credit_registration_events::{
    self, CreditRegistrationEventKind, NewCreditRegistrationEvent,
};
use headless_lms_models::credit_registrations::AttentionRules;
use headless_lms_models::email_deliveries::EmailSendStatusReport;
use headless_lms_models::student_number_verification_tokens;
use headless_lms_utils::strings::non_empty_trimmed;
use utoipa::{OpenApi, ToSchema};

use crate::domain::authorization::AuthorizationToken;
use crate::prelude::*;
use secrecy::ExposeSecret;

#[derive(OpenApi)]
#[openapi(paths(
    dashboard::get_credit_registration_overview,
    dashboard::get_suotar_health,
    dashboard::admin_pause_phase,
    dashboard::admin_resume_phase,
    dashboard::admin_run_phase_now,
    ledger::list_credit_registrations_for_admin,
    ledger::list_credit_registration_ids_for_admin,
    ledger::get_credit_registrations_for_admin_by_ids,
    ledger::get_credit_registration_for_admin,
    ledger::admin_transition_credit_registration,
    ledger::admin_bulk_transition_credit_registrations,
    ledger::admin_requeue_retryable_credit_registrations,
    errors::get_credit_registration_thresholds,
    errors::get_credit_registration_attention_items,
    errors::get_credit_registration_errors_by_code,
    errors::admin_dismiss_credit_registration_attention,
    errors::admin_add_credit_registration_note,
    phases::list_credit_registration_phases,
    api_log::list_suotar_api_calls,
    api_log::get_suotar_api_call,
    courses::get_credit_registration_stats_by_course,
    courses::admin_pause_course_module_credit_registration,
    courses::admin_resume_course_module_credit_registration,
    courses::admin_set_course_module_partial_attainment,
    courses::admin_create_external_credit_target,
    courses::admin_update_external_credit_target,
    courses::admin_delete_external_credit_target,
    courses::admin_pause_external_credit_target,
    courses::admin_resume_external_credit_target,
    courses::admin_get_external_credit_target_codes,
    courses::admin_save_external_credit_target_codes,
    reconciliation::get_credit_registration_reconciliation,
    audit::list_credit_registration_admin_actions,
    audit::get_credit_registration_earlier_reasons,
    audit::get_credit_registration_earlier_entries,
    history::get_credit_registration_pipeline_history,
    enrolment_checks::get_credit_registration_enrolment_checks,
    account_linking::get_account_linking_stats,
    account_linking::list_account_linking_emails,
    account_linking::list_account_linking_email_history,
    account_linking::admin_resend_account_linking_email,
    account_linking::admin_resolve_student_number_for_linking,
    account_linking::admin_manually_link_student_number,
    account_linking::admin_request_enrolment_list_fetch,
    account_linking::admin_dismiss_study_registry_conflict,
    account_linking::get_credit_registration_linking_candidates,
    look_into::admin_search_accounts_for_look_into,
    look_into::admin_check_same_person_for_look_into,
    look_into::admin_look_into_credit_registration,
    likely_ignoring_batch::admin_preview_likely_ignoring_batch,
    likely_ignoring_batch::admin_run_likely_ignoring_batch,
    account_linking::get_account_linking_courses,
    account_linking::get_account_linking_unlinked_enrolees,
    account_linking::get_account_linking_course_enrolees,
    courses::get_credit_registration_course_summary,
    student_numbers::list_verified_student_numbers_for_admin,
    student_numbers::admin_unlink_student_number,
    materialize::admin_materialize_credit_registrations,
    sisu_catalog::get_sisu_code_setup,
    sisu_catalog::get_sisu_code_documents,
    sisu_catalog::get_sisu_document,
    sisu_catalog::get_sisu_catalog_checks,
    sisu_catalog::get_sisu_catalog_system
), components(schemas(
    // Only query parameters name these, and utoipa takes schemas from bodies alone.
    headless_lms_models::credit_registration_account_linking_emails::LinkingEmailListStatus,
    audit::EarlierEntrySource,
    headless_lms_models::library::credit_registration::timeline::TimelinePhase,
    headless_lms_models::library::sisu_catalog::checks::SisuCatalogCheck,
    headless_lms_models::credit_registration_verdicts::CreditRegistrationVerdictKind
)))]
pub(crate) struct MainFrontendCreditRegistrationAdminApiDoc;

/// The rules every Needs attention count on these tabs is taken under.
async fn attention_rules(
    conn: &mut PgConnection,
    app_conf: &ApplicationConfiguration,
) -> Result<AttentionRules, ControllerError> {
    Ok(
        headless_lms_credit_registration::attention::attention_rules(
            conn,
            app_conf.suotar_configuration.account_linking_since,
        )
        .await?,
    )
}

/// Every handler here gates on the same check; a submodule calls this instead of repeating it.
async fn authorize_credit_registration_admin(
    conn: &mut PgConnection,
    user_id: Uuid,
) -> Result<AuthorizationToken, ControllerError> {
    authorize(
        conn,
        Act::AdministrateCreditRegistrations,
        Some(user_id),
        Res::GlobalPermissions,
    )
    .await
    .map_err(Into::into)
}

/// Refuses an empty or whitespace reason. Every audited action names one.
fn required_reason(reason: &str) -> Result<&str, ControllerError> {
    let trimmed = reason.trim();
    if trimmed.is_empty() {
        return Err(controller_err!(
            BadRequest,
            "A reason is required.".to_string()
        ));
    }
    Ok(trimmed)
}

/// Refuses an empty or whitespace student number, and returns it trimmed.
fn required_student_number(raw: &str) -> Result<&str, ControllerError> {
    non_empty_trimmed(raw)
        .ok_or_else(|| controller_err!(BadRequest, "Name a student number.".to_string()))
}

/// Records an admin action on the row's timeline without moving its state.
async fn insert_admin_action_event(
    tx: &mut PgConnection,
    id: Uuid,
    actor_user_id: Uuid,
    reason: &str,
) -> Result<(), ControllerError> {
    credit_registration_events::insert(
        tx,
        &NewCreditRegistrationEvent {
            actor_user_id: Some(actor_user_id),
            message: Some(reason.to_string()),
            ..NewCreditRegistrationEvent::new(id, CreditRegistrationEventKind::AdminAction)
        },
    )
    .await?;
    Ok(())
}

/// Adds an admin note to the row's timeline and audit log in one transaction.
async fn add_admin_note(
    conn: &mut PgConnection,
    id: Uuid,
    actor_user_id: Uuid,
    note: &str,
) -> Result<(), ControllerError> {
    let mut tx = conn.begin().await?;
    insert_admin_action_event(&mut tx, id, actor_user_id, note).await?;
    credit_registration_admin_actions::record(
        &mut tx,
        &NewCreditRegistrationAdminAction {
            target_id: Some(id),
            reason: Some(note.to_string()),
            affected_row_count: Some(1),
            ..NewCreditRegistrationAdminAction::new(
                CreditRegistrationAdminAction::AddNote,
                CreditRegistrationAdminActionTarget::CreditRegistration,
                actor_user_id,
                GLOBAL_ADMIN_ROLE,
            )
        },
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct AdminLinkingEmail {
    pub id: Uuid,
    /// `None` for a mooc.fi target's mail.
    pub course_id: Option<Uuid>,
    pub external_credit_target_id: Option<Uuid>,
    pub student_number: String,
    pub sisu_person_id: String,
    /// In full.
    pub emailed_to: String,
    pub claimed_at: DateTime<Utc>,
    pub send_status: EmailSendStatusReport,
    pub token_claimed_by_user_id: Option<Uuid>,
    pub token_used_at: Option<DateTime<Utc>>,
    pub token_expires_at: Option<DateTime<Utc>>,
}

/// A linking email someone sent by hand, so others do not send the same one again.
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct AdminManualLinkingEmailSend {
    pub sent_at: DateTime<Utc>,
    pub sent_by_user_id: Uuid,
    pub sent_by_first_name: Option<String>,
    pub sent_by_last_name: Option<String>,
    pub sent_by_email: Option<String>,
    /// In full.
    pub emailed_to: Option<String>,
}

impl From<ManualLinkingEmailSend> for AdminManualLinkingEmailSend {
    fn from(send: ManualLinkingEmailSend) -> Self {
        Self {
            sent_at: send.sent_at,
            sent_by_user_id: send.sent_by_user_id,
            sent_by_first_name: send.sent_by_first_name,
            sent_by_last_name: send.sent_by_last_name,
            sent_by_email: send.sent_by_email,
            emailed_to: send.emailed_to,
        }
    }
}

/// The linking emails sent by hand for these courses or mooc.fi targets as a guess for a
/// registration's student, newest first, by registration id.
async fn manual_linking_email_sends_by_registration(
    conn: &mut PgConnection,
    source_ids: &[Uuid],
) -> Result<HashMap<Uuid, Vec<AdminManualLinkingEmailSend>>, ControllerError> {
    let mut by_registration: HashMap<Uuid, Vec<AdminManualLinkingEmailSend>> = HashMap::new();
    if source_ids.is_empty() {
        return Ok(by_registration);
    }
    let sends =
        credit_registration_admin_actions::get_manual_linking_email_sends(conn, source_ids).await?;
    for send in sends {
        if let Some(id) = send.credit_registration_id {
            by_registration.entry(id).or_default().push(send.into());
        }
    }
    Ok(by_registration)
}

/// Shared by the ledger detail view and the account-linking admin views: both show a person's linking
/// mails alongside the token each one carries.
async fn build_linking_emails(
    conn: &mut PgConnection,
    mails: Vec<CreditRegistrationAccountLinkingEmail>,
) -> Result<Vec<AdminLinkingEmail>, ControllerError> {
    let ids: Vec<Uuid> = mails.iter().map(|mail| mail.id).collect();
    let reports =
        credit_registration_account_linking_emails::get_send_status_reports(conn, &ids).await?;
    let token_ids: Vec<Uuid> = mails
        .iter()
        .filter_map(|mail| mail.student_number_verification_token_id)
        .collect();
    let tokens = student_number_verification_tokens::get_by_ids(conn, &token_ids).await?;
    Ok(mails
        .into_iter()
        .map(|mail| {
            let token = mail
                .student_number_verification_token_id
                .and_then(|token_id| tokens.get(&token_id));
            AdminLinkingEmail {
                send_status: reports.get(&mail.id).cloned().unwrap_or_else(
                    credit_registration_account_linking_emails::not_handed_over_yet,
                ),
                id: mail.id,
                course_id: mail.course_id,
                external_credit_target_id: mail.external_credit_target_id,
                student_number: mail.student_number.expose_secret().to_owned(),
                sisu_person_id: mail.sisu_person_id.expose_secret().to_owned(),
                emailed_to: mail.emailed_to.expose_secret().to_owned(),
                claimed_at: mail.sent_at,
                token_claimed_by_user_id: token.and_then(|row| row.claimed_by_user_id),
                token_used_at: token.and_then(|row| row.used_at),
                token_expires_at: token.map(|row| row.expires_at),
            }
        })
        .collect())
}

pub fn _add_routes(cfg: &mut ServiceConfig) {
    dashboard::_add_routes(cfg);
    sisu_catalog::_add_routes(cfg);
    ledger::_add_routes(cfg);
    errors::_add_routes(cfg);
    phases::_add_routes(cfg);
    api_log::_add_routes(cfg);
    courses::_add_routes(cfg);
    reconciliation::_add_routes(cfg);
    audit::_add_routes(cfg);
    history::_add_routes(cfg);
    enrolment_checks::_add_routes(cfg);
    account_linking::_add_routes(cfg);
    look_into::_add_routes(cfg);
    likely_ignoring_batch::_add_routes(cfg);
    student_numbers::_add_routes(cfg);
    materialize::_add_routes(cfg);
}
