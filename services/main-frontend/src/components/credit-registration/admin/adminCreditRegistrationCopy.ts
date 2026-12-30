import type { RegistrationStatusState } from "@/components/credit-registration/registrationStatus/registrationStatusState"
import type {
  AdminManualLinkOutcome,
  CreditRegistrationAdminAction,
  CreditRegistrationAdminActionTarget,
  CreditRegistrationAlert,
  CreditRegistrationAlertId,
  CreditRegistrationAttentionReason,
  CreditRegistrationEnrolmentRoute,
  CreditRegistrationErrorCode,
  CreditRegistrationEventKind,
  CreditRegistrationPendingReason,
  CreditRegistrationState,
  EmailSendStatus,
  EnrolmentCheckGroup,
  EnrolmentCheckSource,
  LinkingCandidateSimilarity,
  ResendOutcome,
  Retryability,
  SisuRejectionReason,
  StudentNumberVerificationMethod,
  SuotarEndpoint,
} from "@/generated/api/types.generated"
import type { BadgeTone } from "@/shared-module/components"
import { formatSharePercent } from "@/shared-module/components"

import { TONE } from "../constants"
import type { CreditRegistrationTFunction } from "../constants"
import {
  isLedgerState,
  registrationErrorShortLabel,
  registrationLedgerStateLabel,
} from "../creditRegistrationCopy"
import { labelFrom, translateKey, widenedLookup } from "../labelFrom"
import type { SisuRejectionReasonKeys } from "../sisuRejectionCopy"
import { sisuRejectionSentences } from "../sisuRejectionCopy"

export {
  notificationEmailLabel as notificationKindLabel,
  studentNumberVerificationLabel as verificationMethodLabel,
} from "../teacherCreditRegistrations"

/** Where the admin wording names Suotar or the admin; teachers see only Sisu. */
const ADMIN_LEDGER_STATE_KEYS = {
  likely_ignoring_linking_emails:
    "credit-registration-admin-ledger-state-likely-ignoring-linking-emails",
  submitting: "credit-registration-admin-ledger-state-submitting",
  misregistered: "credit-registration-admin-ledger-state-misregistered",
} as const satisfies Partial<Record<CreditRegistrationState, string>>

const ADMIN_PENDING_REASON_STATE_KEYS = {
  course_code: "credit-registration-admin-ledger-state-pending-course-code",
} as const satisfies Partial<Record<CreditRegistrationPendingReason, string>>

const ADMIN_ERROR_CODE_SHORT_KEYS = {
  course_not_allowed: "credit-registration-admin-short-reason-course-not-allowed",
  service_temporarily_unavailable:
    "credit-registration-admin-short-reason-service-temporarily-unavailable",
  transport_error: "credit-registration-admin-short-reason-transport-error",
  sisu_timeout: "credit-registration-admin-short-reason-sisu-timeout",
  unauthorized: "credit-registration-admin-short-reason-unauthorized",
  unexpected_response: "credit-registration-admin-short-reason-unexpected-response",
} as const satisfies Partial<Record<CreditRegistrationErrorCode, string>>

/** `registrationLedgerStateLabel` as the admin dashboard words it. */
export const adminLedgerStateLabel = (
  t: CreditRegistrationTFunction,
  state: CreditRegistrationState,
  pendingReason?: CreditRegistrationPendingReason | null,
): string => {
  const adminKey =
    state === "pending" && pendingReason
      ? widenedLookup(ADMIN_PENDING_REASON_STATE_KEYS, pendingReason)
      : widenedLookup(ADMIN_LEDGER_STATE_KEYS, state)
  return adminKey
    ? translateKey(t, adminKey)
    : registrationLedgerStateLabel(t, state, pendingReason)
}

/** `registrationErrorShortLabel` as the admin dashboard words it. */
export const adminErrorShortLabel = (
  t: CreditRegistrationTFunction,
  errorCode: CreditRegistrationErrorCode | null | undefined,
): string | null => {
  const adminKey = errorCode ? widenedLookup(ADMIN_ERROR_CODE_SHORT_KEYS, errorCode) : undefined
  return adminKey ? translateKey(t, adminKey) : registrationErrorShortLabel(t, errorCode)
}

/** How much the link is worth as proof. */
const VERIFICATION_METHOD_TONES = {
  emailed_link: TONE.SUCCESS,
  admin_manual: TONE.NEUTRAL,
  study_registry: TONE.NEUTRAL,
} as const satisfies Record<StudentNumberVerificationMethod, BadgeTone>

export const verificationMethodTone = (
  method: StudentNumberVerificationMethod | null | undefined,
): BadgeTone =>
  method ? (widenedLookup(VERIFICATION_METHOD_TONES, method) ?? TONE.NEUTRAL) : TONE.NEUTRAL

const STATE_TONES = {
  pending: "upcoming",
  likely_ignoring_linking_emails: "upcoming",
  ready_to_submit: "current",
  resolving_enrolment: "current",
  checking_enrolment: "current",
  no_usable_enrolment: "action-needed",
  submitting: "current",
  submission_uncertain: "action-needed",
  awaiting_verification: "current",
  partially_registered: "current",
  registered: "done",
  duplicate: "done",
  not_improved: "done",
  misregistered: "failed",
  failed_retryable: "action-needed",
  failed_permanent: "failed",
  blocked: "upcoming",
  cancelled: "upcoming",
} as const satisfies Record<CreditRegistrationState, RegistrationStatusState>

/**
 * A `pending` row waiting on the student or on the course code is the admin's problem; one waiting on
 * a completion is not.
 */
const PENDING_REASON_TONES = {
  completion: "upcoming",
  student_number: "action-needed",
  course_code: "action-needed",
} as const satisfies Record<CreditRegistrationPendingReason, RegistrationStatusState>

export const stateTone = (
  state: CreditRegistrationState,
  pendingReason?: CreditRegistrationPendingReason | null,
): RegistrationStatusState =>
  (pendingReason ? widenedLookup(PENDING_REASON_TONES, pendingReason) : undefined) ??
  widenedLookup(STATE_TONES, state) ??
  "upcoming"

/** Each sentence: what Sisu said, what it usually means, what fixes it. */
const ADMIN_ERROR_CODE_KEYS = {
  person_not_found: "credit-registration-admin-error-person-not-found",
  course_code_not_found: "credit-registration-admin-error-course-code-not-found",
  enrolment_not_found: "credit-registration-admin-error-enrolment-not-found",
  enrolment_not_accepted: "credit-registration-admin-error-enrolment-not-accepted",
  invalid_grade_for_grade_scale: "credit-registration-admin-error-invalid-grade-for-grade-scale",
  grade_scale_mismatch: "credit-registration-admin-error-grade-scale-mismatch",
  course_not_allowed: "credit-registration-admin-error-course-not-allowed",
  invalid_credits: "credit-registration-admin-error-invalid-credits",
  study_right_not_valid: "credit-registration-admin-error-study-right-not-valid",
  sisu_validation_failed: "credit-registration-admin-error-sisu-validation-failed",
  sisu_timeout: "credit-registration-admin-error-sisu-timeout",
  service_temporarily_unavailable:
    "credit-registration-admin-error-service-temporarily-unavailable",
  misregistered: "credit-registration-admin-error-misregistered",
  not_registered: "credit-registration-admin-error-not-registered",
  unauthorized: "credit-registration-admin-error-unauthorized",
  malformed_request: "credit-registration-admin-error-malformed-request",
  transport_error: "credit-registration-admin-error-transport-error",
  unexpected_response: "credit-registration-admin-error-unexpected-response",
  no_grade_scale_mapping: "credit-registration-admin-error-no-grade-scale-mapping",
  missing_uh_course_code: "credit-registration-admin-error-missing-uh-course-code",
  missing_ects_credits: "credit-registration-admin-error-missing-ects-credits",
  retry_window_expired: "credit-registration-admin-error-retry-window-expired",
  unknown: "credit-registration-admin-error-unknown",
} as const satisfies Record<CreditRegistrationErrorCode, string>

const ADMIN_ERROR_UNKNOWN_KEY = "credit-registration-admin-error-unknown"

/** Every error code, for a filter that offers them all. */
export const ERROR_CODES = Object.keys(ADMIN_ERROR_CODE_KEYS) as CreditRegistrationErrorCode[]

/**
 * The two codes whose sentence names the value Sisu rejected. Without the value the sentence still
 * has to read, so each has a variant that refers to it rather than quoting it.
 */
const ADMIN_ERROR_KEYS_WITHOUT_VALUE = {
  person_not_found: "credit-registration-admin-error-person-not-found-no-number",
  course_code_not_found: "credit-registration-admin-error-course-code-not-found-no-code",
} as const satisfies Partial<Record<CreditRegistrationErrorCode, string>>

/** What the registration carried, so the sentence can quote the value Sisu rejected. */
export interface AdminErrorSubject {
  studentNumber?: string | null
  courseCode?: string | null
  sisuRejectionReasons?: SisuRejectionReason[]
}

/** Each sentence: what Sisu objected to, and who can fix it. */
const SISU_REJECTION_REASON_KEYS = {
  enrolment_right_required: "credit-registration-admin-sisu-rejection-enrolment-right-required",
  enrolment_right_invalid: "credit-registration-admin-sisu-rejection-enrolment-right-invalid",
  enrolment_right_not_found: "credit-registration-admin-sisu-rejection-enrolment-right-not-found",
  study_right_required: "credit-registration-admin-sisu-rejection-study-right-required",
  study_right_or_term_registration_invalid:
    "credit-registration-admin-sisu-rejection-study-right-or-term-registration-invalid",
  study_right_reference_invalid:
    "credit-registration-admin-sisu-rejection-study-right-reference-invalid",
  attainment_date_in_future: "credit-registration-admin-sisu-rejection-attainment-date-in-future",
  approver_required: "credit-registration-admin-sisu-rejection-approver-required",
  person_not_found: "credit-registration-admin-sisu-rejection-person-not-found",
  organisation_not_found: "credit-registration-admin-sisu-rejection-organisation-not-found",
  grade_scale_not_found: "credit-registration-admin-sisu-rejection-grade-scale-not-found",
  assessment_item_not_found: "credit-registration-admin-sisu-rejection-assessment-item-not-found",
  assessment_item_not_active: "credit-registration-admin-sisu-rejection-assessment-item-not-active",
  course_unit_not_found: "credit-registration-admin-sisu-rejection-course-unit-not-found",
  course_unit_not_active: "credit-registration-admin-sisu-rejection-course-unit-not-active",
  course_unit_realisation_not_found:
    "credit-registration-admin-sisu-rejection-course-unit-realisation-not-found",
} as const satisfies SisuRejectionReasonKeys

const adminErrorKey = (
  errorCode: CreditRegistrationErrorCode,
  subject: AdminErrorSubject | undefined,
): string => {
  const value = errorCode === "person_not_found" ? subject?.studentNumber : subject?.courseCode
  return (
    (value ? undefined : widenedLookup(ADMIN_ERROR_KEYS_WITHOUT_VALUE, errorCode)) ??
    widenedLookup(ADMIN_ERROR_CODE_KEYS, errorCode) ??
    ADMIN_ERROR_UNKNOWN_KEY
  )
}

/**
 * Why the registration failed, for the administrator who has to decide what to do about it.
 *
 * Not `registrationErrorHelp`, which is written to the student and ends by telling them to contact
 * support — the reader here is support. `subject` only matters for `person_not_found` and
 * `course_code_not_found`, whose sentences quote the value Sisu rejected, and for
 * `sisu_validation_failed`, whose sentence lists what Sisu objected to.
 */
export const registrationErrorAdminHelp = (
  t: CreditRegistrationTFunction,
  errorCode: CreditRegistrationErrorCode | null | undefined,
  subject?: AdminErrorSubject,
): string | null => {
  if (!errorCode) {
    return null
  }
  const sisuRejectionReasons = subject?.sisuRejectionReasons ?? []
  if (errorCode === "sisu_validation_failed" && sisuRejectionReasons.length > 0) {
    return t("credit-registration-admin-error-sisu-validation-failed-with-reasons", {
      reasons: sisuRejectionSentences(
        t,
        SISU_REJECTION_REASON_KEYS,
        "credit-registration-admin-sisu-rejection-unrecognized",
        sisuRejectionReasons,
      ),
    })
  }
  return translateKey(t, adminErrorKey(errorCode, subject), {
    studentNumber: subject?.studentNumber ?? "",
    courseCode: subject?.courseCode ?? "",
  })
}

const EVENT_KIND_KEYS = {
  created: "credit-registration-admin-event-created",
  state_changed: "credit-registration-admin-event-state-changed",
  suotar_response: "credit-registration-admin-event-suotar-response",
  retry_scheduled: "credit-registration-admin-event-retry-scheduled",
  admin_action: "credit-registration-admin-event-admin-action",
  student_action: "credit-registration-admin-event-student-action",
  cancelled: "credit-registration-admin-event-cancelled",
} as const satisfies Record<CreditRegistrationEventKind, string>

const EVENT_KIND_UNKNOWN_KEY = "credit-registration-admin-event-unknown"

/** What kind of thing the timeline entry records. */
export const eventKindLabel = (
  t: CreditRegistrationTFunction,
  kind: CreditRegistrationEventKind,
): string => labelFrom(t, EVENT_KIND_KEYS, kind, EVENT_KIND_UNKNOWN_KEY)

const SUOTAR_ENDPOINT_KEYS = {
  resolve_persons: "credit-registration-admin-endpoint-resolve-persons",
  resolve_enrolments: "credit-registration-admin-endpoint-resolve-enrolments",
  import_attainments: "credit-registration-admin-endpoint-import-attainments",
  verify_attainments: "credit-registration-admin-endpoint-verify-attainments",
  list_by_course: "credit-registration-admin-endpoint-list-by-course",
  validate_course_codes: "credit-registration-admin-endpoint-validate-course-codes",
} as const satisfies Record<SuotarEndpoint, string>

/** What a Suotar endpoint does, in plain words; the wire name for one we have no wording for. */
export const suotarEndpointLabel = (
  t: CreditRegistrationTFunction,
  endpoint: SuotarEndpoint,
): string => {
  const key = widenedLookup(SUOTAR_ENDPOINT_KEYS, endpoint)
  return key ? translateKey(t, key) : endpoint
}

export const COURSE_TEACHER_ROLE = "course_teacher"
export const GLOBAL_ADMIN_ROLE = "global_admin"

/** Whose permission authorised the action. The backend types the role as a bare string. */
export const actorRoleLabel = (t: CreditRegistrationTFunction, actorRole: string): string =>
  actorRole === COURSE_TEACHER_ROLE
    ? t("credit-registration-admin-actor-course-teacher")
    : t("credit-registration-admin-actor-global-admin")

const ALERT_KEYS = {
  credentials_rejected: "credit-registration-alert-credentials-rejected",
  study_registry_unreachable: "credit-registration-alert-study-registry-unreachable",
  service_unavailable: "credit-registration-alert-service-unavailable",
  stuck_registrations: "credit-registration-alert-stuck-registrations",
  linking_mail_send_failed: "credit-registration-alert-linking-mail-send-failed",
  linking_mail_rate_cap_exceeded: "credit-registration-alert-linking-mail-rate-cap-exceeded",
  phase_heartbeat_stale: "credit-registration-alert-phase-heartbeat-stale",
  phase_failing: "credit-registration-alert-phase-failing",
  permanent_failures_accumulating: "credit-registration-alert-permanent-failures-accumulating",
  misregistrations_detected: "credit-registration-alert-misregistrations-detected",
  course_configuration_broken: "credit-registration-alert-course-configuration-broken",
  pipeline_idle: "credit-registration-alert-pipeline-idle",
  completions_never_entered: "credit-registration-alert-completions-never-entered",
  confirmation_latency_regressed: "credit-registration-alert-confirmation-latency-regressed",
  pipeline_paused_globally: "credit-registration-alert-pipeline-paused-globally",
  study_registry_student_number_conflicts:
    "credit-registration-alert-study-registry-student-number-conflicts",
  roster_course_code_failing: "credit-registration-alert-roster-course-code-failing",
  sisu_catalog_daily_cap_reached: "credit-registration-alert-sisu-catalog-daily-cap-reached",
} as const satisfies Record<CreditRegistrationAlertId, string>

const GENERIC_ALERT_KEY = "credit-registration-alert-generic"

const MINUTE_SECS = 60
const HOUR_SECS = 3600
const DAY_SECS = 86_400

/** A rule's window in words, to slot into a sentence after "in the last". */
const windowInWords = (t: CreditRegistrationTFunction, seconds: number): string => {
  if (seconds >= DAY_SECS) {
    return t("credit-registration-window-days", { count: Math.round(seconds / DAY_SECS) })
  }
  if (seconds >= HOUR_SECS) {
    return t("credit-registration-window-hours", { count: Math.round(seconds / HOUR_SECS) })
  }
  return t("credit-registration-window-minutes", {
    count: Math.max(1, Math.round(seconds / MINUTE_SECS)),
  })
}

/**
 * One alert as the sentence the banner shows, the window it was measured over included.
 *
 * `subject` is whatever the backend named as the commonest cause: a state, a mail domain, a phase.
 * A state is translated on the way in, so the banner never shows a wire name; anything else is
 * passed through as the backend wrote it.
 */
export const alertSentence = (
  t: CreditRegistrationTFunction,
  alert: CreditRegistrationAlert,
  locale: string,
): string =>
  labelFrom(t, ALERT_KEYS, alert.id, GENERIC_ALERT_KEY, {
    count: alert.count,
    subject:
      alert.subject && isLedgerState(alert.subject)
        ? adminLedgerStateLabel(t, alert.subject)
        : (alert.subject ?? ""),
    total: alert.total ?? 0,
    percent: alert.total ? formatSharePercent(alert.count, alert.total, locale) : "",
    window: alert.window_secs ? windowInWords(t, alert.window_secs) : "",
  })

const ATTENTION_REASON_KEYS = {
  stuck_in_state: "credit-registration-admin-reason-stuck-in-state",
  permanent_error: "credit-registration-admin-reason-permanent-error",
  retry_window_expired: "credit-registration-admin-reason-retry-window-expired",
  misregistered: "credit-registration-admin-reason-misregistered",
  too_many_attempts: "credit-registration-admin-reason-too-many-attempts",
  outcome_uncertain: "credit-registration-admin-reason-outcome-uncertain",
  partly_registered_overdue: "credit-registration-admin-reason-partly-registered-overdue",
  verification_gave_up: "credit-registration-admin-reason-verification-gave-up",
  repeatedly_not_registered: "credit-registration-admin-reason-repeatedly-not-registered",
  student_number_stuck: "credit-registration-admin-reason-student-number-stuck",
  flagged_by_pipeline: "credit-registration-admin-reason-flagged-by-pipeline",
  report_back_overdue: "credit-registration-admin-reason-report-back-overdue",
} as const satisfies Record<CreditRegistrationAttentionReason, string>

const ATTENTION_REASON_UNKNOWN_KEY = "credit-registration-admin-reason-unknown"

// Derived from the copy table so a new reason can't reach the filter without a label.
const ATTENTION_REASONS = Object.keys(ATTENTION_REASON_KEYS) as CreditRegistrationAttentionReason[]

export const isAttentionReason = (
  value: string | undefined,
): value is CreditRegistrationAttentionReason =>
  value !== undefined && (ATTENTION_REASONS as string[]).includes(value)

/** Which detector put a row on the attention table. */
export const attentionReasonLabel = (
  t: CreditRegistrationTFunction,
  reason: CreditRegistrationAttentionReason,
): string => labelFrom(t, ATTENTION_REASON_KEYS, reason, ATTENTION_REASON_UNKNOWN_KEY)

/**
 * Why a course code's roster listing fails. On the listing, `course_code_not_found` means only that
 * no realisation of the code is current, not that the code is wrong.
 */
export const listingErrorLabel = (
  t: CreditRegistrationTFunction,
  errorCode: CreditRegistrationErrorCode,
): string =>
  errorCode === "course_code_not_found"
    ? t("credit-registration-admin-listing-no-current-realisations")
    : (adminErrorShortLabel(t, errorCode) ?? errorCode)

const RETRYABILITY_KEYS = {
  retryable_transient: "credit-registration-admin-retryability-transient",
  verify_only: "credit-registration-admin-retryability-verify-only",
  permanent_needs_student: "credit-registration-admin-retryability-needs-student",
  permanent_needs_admin: "credit-registration-admin-retryability-needs-admin",
  permanent_needs_config: "credit-registration-admin-retryability-needs-config",
} as const satisfies Record<Retryability, string>

const RETRYABILITY_UNKNOWN_KEY = "credit-registration-admin-retryability-unknown"

/** What can be done about an error code, which is the difference between waiting and fixing. */
export const retryabilityLabel = (
  t: CreditRegistrationTFunction,
  retryability: Retryability,
): string => labelFrom(t, RETRYABILITY_KEYS, retryability, RETRYABILITY_UNKNOWN_KEY)

const RETRYABILITY_TONES = {
  retryable_transient: TONE.NEUTRAL,
  verify_only: TONE.NEUTRAL,
  permanent_needs_student: TONE.WARNING,
  permanent_needs_admin: TONE.DANGER,
  permanent_needs_config: TONE.DANGER,
} as const satisfies Record<Retryability, BadgeTone>

/** The badge tone beside `retryabilityLabel`. */
export const retryabilityTone = (retryability: Retryability): BadgeTone =>
  widenedLookup(RETRYABILITY_TONES, retryability) ?? TONE.NEUTRAL

export const ADMIN_ACTION_KEYS = {
  retry_item: "credit-registration-admin-action-retry-item",
  retry_failed_for_course: "credit-registration-admin-action-retry-failed-for-course",
  force_recheck: "credit-registration-admin-action-force-recheck",
  mark_resolved: "credit-registration-admin-action-mark-resolved",
  requeue_batch: "credit-registration-admin-action-requeue-batch",
  transition_item: "credit-registration-admin-action-transition-item",
  cancel_registration: "credit-registration-admin-action-cancel-registration",
  pause_course_module: "credit-registration-admin-action-pause-course-module",
  resume_course_module: "credit-registration-admin-action-resume-course-module",
  pause_phase: "credit-registration-admin-action-pause-phase",
  resume_phase: "credit-registration-admin-action-resume-phase",
  run_phase_now: "credit-registration-admin-action-run-phase-now",
  resend_link_email: "credit-registration-admin-action-resend-link-email",
  unlink_student_number: "credit-registration-admin-action-unlink-student-number",
  manual_link_student_number: "credit-registration-admin-action-manual-link-student-number",
  override_rate_cap: "credit-registration-admin-action-override-rate-cap",
  request_enrolment_list_fetch: "credit-registration-admin-action-request-enrolment-list-fetch",
  dismiss_study_registry_conflict:
    "credit-registration-admin-action-dismiss-study-registry-conflict",
  dismiss_attention: "credit-registration-admin-action-dismiss-attention",
  add_note: "credit-registration-admin-action-add-note",
  configure_external_credit_target:
    "credit-registration-admin-action-configure-external-credit-target",
  pause_external_credit_target: "credit-registration-admin-action-pause-external-credit-target",
  resume_external_credit_target: "credit-registration-admin-action-resume-external-credit-target",
  mark_not_enrolled: "credit-registration-admin-action-mark-not-enrolled",
  mark_wrong_course: "credit-registration-admin-action-mark-wrong-course",
  mark_likely_ignoring_linking_emails:
    "credit-registration-admin-action-mark-likely-ignoring-linking-emails",
  withdraw_enrolment_verdict: "credit-registration-admin-action-withdraw-enrolment-verdict",
  cancel_handled_another_way: "credit-registration-admin-action-cancel-handled-another-way",
  send_old_account_instructions: "credit-registration-admin-action-send-old-account-instructions",
  set_course_module_partial_attainment:
    "credit-registration-admin-action-set-course-module-partial-attainment",
} as const satisfies Record<CreditRegistrationAdminAction, string>

const ADMIN_ACTION_UNKNOWN_KEY = "credit-registration-admin-action-unknown"

export const adminActionLabel = (
  t: CreditRegistrationTFunction,
  action: CreditRegistrationAdminAction,
): string => labelFrom(t, ADMIN_ACTION_KEYS, action, ADMIN_ACTION_UNKNOWN_KEY)

export const ADMIN_TARGET_KEYS = {
  credit_registration: "credit-registration-admin-action-target-registration",
  course_module: "credit-registration-admin-action-target-course-module",
  course: "credit-registration-admin-action-target-course",
  phase: "credit-registration-admin-action-target-phase",
  verified_student_number: "credit-registration-admin-action-target-verified-student-number",
  student_number_verification_token: "credit-registration-admin-action-target-token",
  roster_schedule: "credit-registration-admin-action-target-roster-schedule",
  study_registry_student_number_conflict:
    "credit-registration-admin-action-target-study-registry-conflict",
  external_credit_target: "credit-registration-admin-action-target-external-credit-target",
} as const satisfies Record<CreditRegistrationAdminActionTarget, string>

const ADMIN_TARGET_UNKNOWN_KEY = "credit-registration-admin-action-target-unknown"

export const adminActionTargetLabel = (
  t: CreditRegistrationTFunction,
  target: CreditRegistrationAdminActionTarget,
): string => labelFrom(t, ADMIN_TARGET_KEYS, target, ADMIN_TARGET_UNKNOWN_KEY)

const SEND_STATUS_KEYS = {
  queued: "credit-registration-admin-send-status-queued",
  retrying: "credit-registration-admin-send-status-retrying",
  sent: "credit-registration-admin-send-status-sent",
  send_failed: "credit-registration-admin-send-status-send-failed",
} as const satisfies Record<EmailSendStatus, string>

const SEND_STATUS_UNKNOWN_KEY = "credit-registration-admin-send-status-unknown"

/** Our send status only, never a delivery; an unknown status must not read as `queued`. */
export const sendStatusLabel = (t: CreditRegistrationTFunction, status: EmailSendStatus): string =>
  labelFrom(t, SEND_STATUS_KEYS, status, SEND_STATUS_UNKNOWN_KEY)

/** `Partial`: `no_student_number_known` is the teacher endpoint's, whose target may never have held one. */
const RESEND_OUTCOME_KEYS = {
  queued: "credit-registration-admin-resend-queued",
  already_mailed_to_every_known_address: "credit-registration-admin-resend-already-mailed",
  refused_by_rate_cap: "credit-registration-admin-resend-refused-by-rate-cap",
  just_sent: "credit-registration-admin-resend-just-sent",
  no_address_in_study_registry: "credit-registration-admin-resend-no-address",
  not_on_the_course_roster: "credit-registration-admin-resend-not-on-roster",
  already_linked: "credit-registration-admin-resend-already-linked",
  study_registry_unavailable: "credit-registration-admin-resend-registry-unavailable",
} as const satisfies Partial<Record<ResendOutcome, string>>

const RESEND_OUTCOME_UNKNOWN_KEY = "credit-registration-admin-resend-unknown-outcome"

/** An unrecognised outcome must not fall back to `queued`: that reads as the resend having worked. */
export const resendOutcomeLabel = (
  t: CreditRegistrationTFunction,
  outcome: ResendOutcome,
): string => labelFrom(t, RESEND_OUTCOME_KEYS, outcome, RESEND_OUTCOME_UNKNOWN_KEY)

const LINKING_SIMILARITY_KEYS = {
  email: "credit-registration-admin-linking-similarity-email",
  email_username: "credit-registration-admin-linking-similarity-email-username",
  last_name: "credit-registration-admin-linking-similarity-last-name",
  first_name: "credit-registration-admin-linking-similarity-first-name",
} as const satisfies Record<LinkingCandidateSimilarity, string>

const LINKING_SIMILARITY_UNKNOWN_KEY = "credit-registration-admin-linking-similarity-unknown"

export const linkingSimilarityLabel = (
  t: CreditRegistrationTFunction,
  similarity: LinkingCandidateSimilarity,
): string => labelFrom(t, LINKING_SIMILARITY_KEYS, similarity, LINKING_SIMILARITY_UNKNOWN_KEY)

const MANUAL_LINK_OUTCOME_KEYS = {
  linked: "credit-registration-admin-manual-link-linked",
  student_number_not_found: "credit-registration-admin-manual-link-not-found",
  preview_mismatch: "credit-registration-admin-manual-link-preview-mismatch",
  already_linked_to_another_account: "credit-registration-admin-manual-link-other-account",
  already_linked_to_this_account: "credit-registration-admin-manual-link-this-account",
  study_registry_unavailable: "credit-registration-admin-manual-link-registry-unavailable",
  unexpected_study_registry_answer: "credit-registration-admin-manual-link-unexpected-answer",
} as const satisfies Record<AdminManualLinkOutcome, string>

const MANUAL_LINK_OUTCOME_UNKNOWN_KEY = "credit-registration-admin-manual-link-unknown-outcome"

/** An unrecognised outcome must not fall back to `linked`: that reads as the link having been made. */
export const manualLinkOutcomeLabel = (
  t: CreditRegistrationTFunction,
  outcome: AdminManualLinkOutcome,
): string => labelFrom(t, MANUAL_LINK_OUTCOME_KEYS, outcome, MANUAL_LINK_OUTCOME_UNKNOWN_KEY)

const ENROLMENT_CHECK_GROUP_KEYS = {
  completed: "credit-registration-admin-enrolment-check-group-completed",
  visited: "credit-registration-admin-enrolment-check-group-visited",
  check_requested: "credit-registration-admin-enrolment-check-group-check-requested",
} as const satisfies Record<EnrolmentCheckGroup, string>

const ENROLMENT_CHECK_GROUP_UNKNOWN_KEY = "credit-registration-admin-enrolment-check-group-unknown"

/** Which ladder a row's checks follow, ordered the same way a row can only move up it. */
export const enrolmentCheckGroupLabel = (
  t: CreditRegistrationTFunction,
  group: EnrolmentCheckGroup,
): string => labelFrom(t, ENROLMENT_CHECK_GROUP_KEYS, group, ENROLMENT_CHECK_GROUP_UNKNOWN_KEY)

const ENROLMENT_CHECK_SOURCE_KEYS = {
  schedule: "credit-registration-admin-enrolment-check-source-schedule",
  student_request: "credit-registration-admin-enrolment-check-source-student-request",
  teacher_request: "credit-registration-admin-enrolment-check-source-teacher-request",
  admin_request: "credit-registration-admin-enrolment-check-source-admin-request",
  roster_listing: "credit-registration-admin-enrolment-check-source-roster-listing",
  account_link: "credit-registration-admin-enrolment-check-source-account-link",
} as const satisfies Record<EnrolmentCheckSource, string>

const ENROLMENT_CHECK_SOURCE_UNKNOWN_KEY =
  "credit-registration-admin-enrolment-check-source-unknown"

/** What made a check run when it did. */
export const enrolmentCheckSourceLabel = (
  t: CreditRegistrationTFunction,
  source: EnrolmentCheckSource,
): string => labelFrom(t, ENROLMENT_CHECK_SOURCE_KEYS, source, ENROLMENT_CHECK_SOURCE_UNKNOWN_KEY)

/** A rung as "3rd check" (rungs count from 0), or "Stopped" once the ladder ran out. */
export const enrolmentCheckStepLabel = (
  t: CreditRegistrationTFunction,
  step: number | null | undefined,
): string =>
  step === null || step === undefined
    ? t("credit-registration-admin-enrolment-check-stopped")
    : t("credit-registration-admin-enrolment-check-nth", { count: step + 1, ordinal: true })

/** How the student said they enrolled in Sisu, or `null` when they have not said. */
export const enrolmentRouteLabel = (
  t: CreditRegistrationTFunction,
  route: CreditRegistrationEnrolmentRoute | null | undefined,
): string | null => {
  switch (route) {
    case "open_university":
      return t("credit-registration-admin-enrolment-route-open-university")
    case "university_of_helsinki":
      return t("credit-registration-admin-enrolment-route-university-of-helsinki")
    default:
      return null
  }
}
