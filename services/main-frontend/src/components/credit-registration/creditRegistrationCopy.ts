import type { RegistrationStatusState } from "@/components/credit-registration/registrationStatus/registrationStatusState"
import type {
  CreditRegistrationEnrolmentRoute,
  CreditRegistrationErrorCode,
  MyCreditRegistration,
  CreditRegistrationPendingReason,
  CreditRegistrationState,
  MoocfiCompletionStatus,
  SisuRejectionReason,
  StudentFacingCreditRegistrationStatus,
} from "@/generated/api/types.generated"

import type { CreditRegistrationTFunction } from "./constants"
import { labelFrom, translateKey, widenedLookup } from "./labelFrom"
import type { SisuRejectionReasonKeys } from "./sisuRejectionCopy"
import { sisuRejectionSentences } from "./sisuRejectionCopy"

/**
 * Whether credit registration copy names the course rather than a module: only for a course with
 * nothing but its default module. Pass the names of all the course's modules, registering or not.
 */
export const hasOnlyDefaultModule = (
  moduleNames: readonly (string | null | undefined)[],
): boolean => moduleNames.length === 1 && !moduleNames[0]

const STATUS_STATES = {
  waiting_for_completion: "upcoming",
  needs_student_number: "action-needed",
  looking_for_enrolment: "current",
  waiting_for_prerequisite: "current",
  sending: "current",
  needs_enrolment: "action-needed",
  waiting_for_course_setup: "upcoming",
  waiting_for_sisu: "current",
  registered: "done",
  failed: "failed",
  not_registering: "upcoming",
} as const satisfies Record<StudentFacingCreditRegistrationStatus, RegistrationStatusState>

const STATUS_LABEL_KEYS = {
  waiting_for_completion: "credit-registration-status-waiting-for-completion",
  needs_student_number: "credit-registration-status-needs-student-number",
  looking_for_enrolment: "credit-registration-status-looking-for-enrolment",
  waiting_for_prerequisite: "credit-registration-status-waiting-for-prerequisite",
  sending: "credit-registration-status-sending",
  needs_enrolment: "credit-registration-status-needs-enrolment",
  waiting_for_course_setup: "credit-registration-status-waiting-for-course-setup",
  waiting_for_sisu: "credit-registration-status-waiting-for-sisu",
  registered: "credit-registration-status-registered",
  failed: "credit-registration-status-failed",
  not_registering: "credit-registration-status-not-registering",
} as const satisfies Record<StudentFacingCreditRegistrationStatus, string>

const STATUS_LABEL_UNKNOWN_KEY = "credit-registration-status-unknown"

/** The same states named for someone reading about another person, and short enough for a column. */
const TEACHER_STATUS_LABEL_KEYS = {
  waiting_for_completion: "credit-registration-teacher-status-waiting-for-completion",
  needs_student_number: "credit-registration-teacher-status-needs-student-number",
  looking_for_enrolment: "credit-registration-teacher-status-looking-for-enrolment",
  waiting_for_prerequisite: "credit-registration-teacher-status-waiting-for-prerequisite",
  sending: "credit-registration-teacher-status-sending",
  needs_enrolment: "credit-registration-teacher-status-needs-enrolment",
  waiting_for_course_setup: "credit-registration-teacher-status-waiting-for-course-setup",
  waiting_for_sisu: "credit-registration-teacher-status-waiting-for-sisu",
  registered: "credit-registration-teacher-status-registered",
  failed: "credit-registration-teacher-status-failed",
  not_registering: "credit-registration-teacher-status-not-registering",
} as const satisfies Record<StudentFacingCreditRegistrationStatus, string>

const TEACHER_STATUS_LABEL_UNKNOWN_KEY = "credit-registration-teacher-status-unknown"

const STATUS_EXPLANATION_KEYS = {
  waiting_for_completion: "credit-registration-explanation-waiting-for-completion",
  needs_student_number: "credit-registration-explanation-needs-student-number",
  looking_for_enrolment: "credit-registration-explanation-looking-for-enrolment",
  waiting_for_prerequisite: "credit-registration-explanation-waiting-for-prerequisite",
  sending: "credit-registration-explanation-sending",
  needs_enrolment: "credit-registration-explanation-needs-enrolment",
  waiting_for_course_setup: "credit-registration-explanation-waiting-for-course-setup",
  waiting_for_sisu: "credit-registration-explanation-waiting-for-sisu",
  registered: "credit-registration-explanation-registered",
  failed: "credit-registration-explanation-failed",
  not_registering: "credit-registration-explanation-not-registering",
} as const satisfies Record<StudentFacingCreditRegistrationStatus, string>

const TEACHER_STATUS_EXPLANATION_KEYS = {
  waiting_for_completion: "credit-registration-teacher-explanation-waiting-for-completion",
  needs_student_number: "credit-registration-teacher-explanation-needs-student-number",
  looking_for_enrolment: "credit-registration-teacher-explanation-looking-for-enrolment",
  waiting_for_prerequisite: "credit-registration-teacher-explanation-waiting-for-prerequisite",
  sending: "credit-registration-teacher-explanation-sending",
  needs_enrolment: "credit-registration-teacher-explanation-needs-enrolment",
  waiting_for_course_setup: "credit-registration-teacher-explanation-waiting-for-course-setup",
  waiting_for_sisu: "credit-registration-teacher-explanation-waiting-for-sisu",
  registered: "credit-registration-teacher-explanation-registered",
  failed: "credit-registration-teacher-explanation-failed",
  not_registering: "credit-registration-teacher-explanation-not-registering",
} as const satisfies Record<StudentFacingCreditRegistrationStatus, string>

const TEACHER_STATUS_EXPLANATION_UNKNOWN_KEY = "credit-registration-teacher-explanation-unknown"

/** "This module" sentences reworded for a course whose only module is its default one. */
const TEACHER_STATUS_EXPLANATION_COURSE_KEYS: Partial<
  Record<StudentFacingCreditRegistrationStatus, string>
> = {
  waiting_for_completion: "credit-registration-teacher-explanation-waiting-for-completion-course",
  waiting_for_course_setup:
    "credit-registration-teacher-explanation-waiting-for-course-setup-course",
}

/** The study registry's own message is never shown: it is untranslated and may name a person. */
const ERROR_CODE_KEYS = {
  person_not_found: "credit-registration-error-person-not-found",
  course_code_not_found: "credit-registration-error-course-code-not-found",
  enrolment_not_found: "credit-registration-error-enrolment-not-found",
  enrolment_not_accepted: "credit-registration-error-enrolment-not-accepted",
  invalid_grade_for_grade_scale: "credit-registration-error-invalid-grade-for-grade-scale",
  grade_scale_mismatch: "credit-registration-error-grade-scale-mismatch",
  course_not_allowed: "credit-registration-error-course-not-allowed",
  invalid_credits: "credit-registration-error-invalid-credits",
  study_right_not_valid: "credit-registration-error-study-right-not-valid",
  sisu_validation_failed: "credit-registration-error-sisu-validation-failed",
  sisu_timeout: "credit-registration-error-sisu-timeout",
  service_temporarily_unavailable: "credit-registration-error-service-temporarily-unavailable",
  misregistered: "credit-registration-error-misregistered",
  not_registered: "credit-registration-error-not-registered",
  unauthorized: "credit-registration-error-unauthorized",
  malformed_request: "credit-registration-error-malformed-request",
  transport_error: "credit-registration-error-transport-error",
  unexpected_response: "credit-registration-error-unexpected-response",
  no_grade_scale_mapping: "credit-registration-error-no-grade-scale-mapping",
  missing_uh_course_code: "credit-registration-error-missing-uh-course-code",
  missing_ects_credits: "credit-registration-error-missing-ects-credits",
  retry_window_expired: "credit-registration-error-retry-window-expired",
  unknown: "credit-registration-error-generic",
} as const satisfies Record<CreditRegistrationErrorCode, string>

const GENERIC_ERROR_KEY = "credit-registration-error-generic"

/** Third person, and every sentence ends with who acts — see `registrationFailures` for the owner. */
const TEACHER_ERROR_CODE_KEYS = {
  person_not_found: "credit-registration-teacher-error-person-not-found",
  course_code_not_found: "credit-registration-teacher-error-course-code-not-found",
  enrolment_not_found: "credit-registration-teacher-error-enrolment-not-found",
  enrolment_not_accepted: "credit-registration-teacher-error-enrolment-not-accepted",
  invalid_grade_for_grade_scale: "credit-registration-teacher-error-invalid-grade-for-grade-scale",
  grade_scale_mismatch: "credit-registration-teacher-error-grade-scale-mismatch",
  course_not_allowed: "credit-registration-teacher-error-course-not-allowed",
  invalid_credits: "credit-registration-teacher-error-invalid-credits",
  study_right_not_valid: "credit-registration-teacher-error-study-right-not-valid",
  sisu_validation_failed: "credit-registration-teacher-error-sisu-validation-failed",
  sisu_timeout: "credit-registration-teacher-error-sisu-timeout",
  service_temporarily_unavailable:
    "credit-registration-teacher-error-service-temporarily-unavailable",
  misregistered: "credit-registration-teacher-error-misregistered",
  not_registered: "credit-registration-teacher-error-not-registered",
  unauthorized: "credit-registration-teacher-error-unauthorized",
  malformed_request: "credit-registration-teacher-error-malformed-request",
  transport_error: "credit-registration-teacher-error-transport-error",
  unexpected_response: "credit-registration-teacher-error-unexpected-response",
  no_grade_scale_mapping: "credit-registration-teacher-error-no-grade-scale-mapping",
  missing_uh_course_code: "credit-registration-teacher-error-missing-uh-course-code",
  missing_ects_credits: "credit-registration-teacher-error-missing-ects-credits",
  retry_window_expired: "credit-registration-teacher-error-retry-window-expired",
  unknown: "credit-registration-teacher-error-unknown",
} as const satisfies Record<CreditRegistrationErrorCode, string>

/** See `TEACHER_STATUS_EXPLANATION_COURSE_KEYS`. */
const TEACHER_ERROR_COURSE_KEYS: Partial<Record<CreditRegistrationErrorCode, string>> = {
  course_code_not_found: "credit-registration-teacher-error-course-code-not-found-course",
  invalid_credits: "credit-registration-teacher-error-invalid-credits-course",
  no_grade_scale_mapping: "credit-registration-teacher-error-no-grade-scale-mapping-course",
  missing_uh_course_code: "credit-registration-teacher-error-missing-uh-course-code-course",
  missing_ects_credits: "credit-registration-teacher-error-missing-ects-credits-course",
}

const TEACHER_ERROR_UNKNOWN_KEY = "credit-registration-teacher-error-unknown"

/** What Sisu objected to, with no step to take: the teacher sentence ends with who acts. */
const TEACHER_SISU_REJECTION_REASON_KEYS = {
  enrolment_right_required: "credit-registration-teacher-sisu-rejection-enrolment-right-required",
  enrolment_right_invalid: "credit-registration-teacher-sisu-rejection-enrolment-right-invalid",
  enrolment_right_not_found: "credit-registration-teacher-sisu-rejection-enrolment-right-not-found",
  study_right_required: "credit-registration-teacher-sisu-rejection-study-right-required",
  study_right_or_term_registration_invalid:
    "credit-registration-teacher-sisu-rejection-study-right-or-term-registration-invalid",
  study_right_reference_invalid:
    "credit-registration-teacher-sisu-rejection-study-right-reference-invalid",
  attainment_date_in_future: "credit-registration-teacher-sisu-rejection-attainment-date-in-future",
  approver_required: "credit-registration-teacher-sisu-rejection-approver-required",
  person_not_found: "credit-registration-teacher-sisu-rejection-person-not-found",
  organisation_not_found: "credit-registration-teacher-sisu-rejection-organisation-not-found",
  grade_scale_not_found: "credit-registration-teacher-sisu-rejection-grade-scale-not-found",
  assessment_item_not_found: "credit-registration-teacher-sisu-rejection-assessment-item-not-found",
  assessment_item_not_active:
    "credit-registration-teacher-sisu-rejection-assessment-item-not-active",
  course_unit_not_found: "credit-registration-teacher-sisu-rejection-course-unit-not-found",
  course_unit_not_active: "credit-registration-teacher-sisu-rejection-course-unit-not-active",
  course_unit_realisation_not_found:
    "credit-registration-teacher-sisu-rejection-course-unit-realisation-not-found",
} as const satisfies SisuRejectionReasonKeys

/** The same failures named in two or three words, short enough for a table cell or a chip. */
const ERROR_CODE_SHORT_KEYS = {
  person_not_found: "credit-registration-reason-person-not-found",
  course_code_not_found: "credit-registration-reason-course-code-not-found",
  enrolment_not_found: "credit-registration-reason-enrolment-not-found",
  enrolment_not_accepted: "credit-registration-reason-enrolment-not-accepted",
  invalid_grade_for_grade_scale: "credit-registration-reason-invalid-grade-for-grade-scale",
  grade_scale_mismatch: "credit-registration-reason-grade-scale-mismatch",
  course_not_allowed: "credit-registration-reason-course-not-allowed",
  invalid_credits: "credit-registration-reason-invalid-credits",
  study_right_not_valid: "credit-registration-reason-study-right-not-valid",
  sisu_validation_failed: "credit-registration-reason-sisu-validation-failed",
  sisu_timeout: "credit-registration-reason-sisu-timeout",
  service_temporarily_unavailable: "credit-registration-reason-service-temporarily-unavailable",
  misregistered: "credit-registration-reason-misregistered",
  not_registered: "credit-registration-reason-not-registered",
  unauthorized: "credit-registration-reason-unauthorized",
  malformed_request: "credit-registration-reason-malformed-request",
  transport_error: "credit-registration-reason-transport-error",
  unexpected_response: "credit-registration-reason-unexpected-response",
  no_grade_scale_mapping: "credit-registration-reason-no-grade-scale-mapping",
  missing_uh_course_code: "credit-registration-reason-missing-uh-course-code",
  missing_ects_credits: "credit-registration-reason-missing-ects-credits",
  retry_window_expired: "credit-registration-reason-retry-window-expired",
  unknown: "credit-registration-reason-unknown",
} as const satisfies Record<CreditRegistrationErrorCode, string>

const SHORT_REASON_UNKNOWN_KEY = "credit-registration-reason-unknown"

export const registrationStatusLabel = (
  t: CreditRegistrationTFunction,
  status: StudentFacingCreditRegistrationStatus,
): string => labelFrom(t, STATUS_LABEL_KEYS, status, STATUS_LABEL_UNKNOWN_KEY)

/**
 * `registrationStatusLabel` for the student's own registration, which can say more than its status:
 * Sisu may have received the completion without having turned it into credits yet.
 */
export const myRegistrationStatusLabel = (
  t: CreditRegistrationTFunction,
  registration: MyCreditRegistration,
): string => {
  if (registration.is_processing_in_sisu) {
    return t("credit-registration-status-processing-in-sisu")
  }
  if (registration.is_partial_attainment) {
    return t("credit-registration-status-registered-as-partial-attainment")
  }
  return registrationStatusLabel(t, registration.student_facing_status)
}

/** What the teacher-facing status copy reads from a registration. */
type TeacherStatusFacts = Pick<
  MyCreditRegistration,
  "student_facing_status" | "is_partial_attainment"
>

/**
 * The status as a teacher or an administrator reads it: third person, and short enough for a
 * roster column.
 *
 * Not `registrationStatusLabel`, which is written for the student the registration belongs to and
 * says "your" on surfaces where that is somebody else.
 */
export const registrationStatusTeacherLabel = (
  t: CreditRegistrationTFunction,
  registration: TeacherStatusFacts,
): string =>
  registration.is_partial_attainment
    ? t("credit-registration-teacher-status-registered-as-partial-attainment")
    : labelFrom(
        t,
        TEACHER_STATUS_LABEL_KEYS,
        registration.student_facing_status,
        TEACHER_STATUS_LABEL_UNKNOWN_KEY,
      )

/** A status this client does not know reads as not started, never as done. */
const UNKNOWN_STATUS_STATE: RegistrationStatusState = "upcoming"

export const registrationStatusState = (
  status: StudentFacingCreditRegistrationStatus,
): RegistrationStatusState => widenedLookup(STATUS_STATES, status) ?? UNKNOWN_STATUS_STATE

/**
 * Whether the registration is stalled on something the student or the course staff can still do.
 *
 * Derived from the status-to-state map, so a status added there cannot silently drop out of the
 * student's attention list or the teacher's "needs attention" filter.
 */
export const registrationNeedsAttention = (
  status: StudentFacingCreditRegistrationStatus,
): boolean => {
  const state = registrationStatusState(status)
  return state === "action-needed" || state === "failed"
}

/** Every student-facing status, so a caller deriving a set from them cannot miss a new one. */
export const ALL_REGISTRATION_STATUSES = Object.keys(
  STATUS_STATES,
) as StudentFacingCreditRegistrationStatus[]

export const registrationExplanation = (
  t: CreditRegistrationTFunction,
  status: StudentFacingCreditRegistrationStatus,
): string =>
  labelFrom(t, STATUS_EXPLANATION_KEYS, status, STATUS_EXPLANATION_KEYS.waiting_for_completion)

/** `registrationExplanation` for the student's own registration; see `myRegistrationStatusLabel`. */
export const myRegistrationExplanation = (
  t: CreditRegistrationTFunction,
  registration: MyCreditRegistration,
): string =>
  registration.is_processing_in_sisu
    ? t("credit-registration-explanation-processing-in-sisu")
    : registrationExplanation(t, registration.student_facing_status)

/**
 * What the status means, for a teacher or an administrator looking at somebody else's
 * registration.
 *
 * Not `registrationExplanation`, which addresses the student directly.
 */
export const registrationTeacherExplanation = (
  t: CreditRegistrationTFunction,
  registration: TeacherStatusFacts,
  isCourseOnlyModule: boolean,
): string => {
  if (registration.is_partial_attainment) {
    return t("credit-registration-teacher-explanation-registered-as-partial-attainment")
  }
  const status = registration.student_facing_status
  const courseKey = isCourseOnlyModule ? TEACHER_STATUS_EXPLANATION_COURSE_KEYS[status] : undefined
  return courseKey
    ? translateKey(t, courseKey)
    : labelFrom(t, TEACHER_STATUS_EXPLANATION_KEYS, status, TEACHER_STATUS_EXPLANATION_UNKNOWN_KEY)
}

/** Matches `grade_mapping.rs`: both spellings of the pass/fail scale are in circulation. */
const PASS_FAIL_GRADE_SCALE_IDS = ["sis-hyl-hyv", "sis-hyv-hyl"]
const PASS_GRADE_ID = "1"

/**
 * The grade as a student reads it. `grade_id` is the study registry's code, so on the pass/fail
 * scale it is "1" or "0" and showing it raw reads as a one or a zero out of five.
 */
export const registrationGradeLabel = (
  t: CreditRegistrationTFunction,
  gradeId: string | null | undefined,
  gradeScaleId: string | null | undefined,
): string => {
  if (!gradeId) {
    return t("unknown-grade")
  }
  if (gradeScaleId && PASS_FAIL_GRADE_SCALE_IDS.includes(gradeScaleId)) {
    return gradeId === PASS_GRADE_ID ? t("grade-pass") : t("grade-fail")
  }
  return gradeId
}

export const registrationErrorHelp = (
  t: CreditRegistrationTFunction,
  errorCode: CreditRegistrationErrorCode | null | undefined,
): string | null => (errorCode ? labelFrom(t, ERROR_CODE_KEYS, errorCode, GENERIC_ERROR_KEY) : null)

/**
 * Why the registration failed and who has to act, for a teacher looking at somebody else's
 * registration.
 *
 * Not `registrationErrorHelp`, which is addressed to the student it happened to and tells them to
 * contact support — the teacher is the support the student was told to contact. Pair it with
 * `failureActions` so the buttons match the sentence.
 */
export const registrationErrorTeacherHelp = (
  t: CreditRegistrationTFunction,
  errorCode: CreditRegistrationErrorCode | null | undefined,
  isCourseOnlyModule: boolean,
  sisuRejectionReasons: readonly SisuRejectionReason[] = [],
): string | null => {
  if (!errorCode) {
    return null
  }
  if (errorCode === "sisu_validation_failed" && sisuRejectionReasons.length > 0) {
    return t("credit-registration-teacher-error-sisu-validation-failed-with-reasons", {
      reasons: sisuRejectionSentences(
        t,
        TEACHER_SISU_REJECTION_REASON_KEYS,
        "credit-registration-teacher-sisu-rejection-unrecognized",
        sisuRejectionReasons,
      ),
    })
  }
  const courseKey = isCourseOnlyModule ? TEACHER_ERROR_COURSE_KEYS[errorCode] : undefined
  return courseKey
    ? translateKey(t, courseKey)
    : labelFrom(t, TEACHER_ERROR_CODE_KEYS, errorCode, TEACHER_ERROR_UNKNOWN_KEY)
}

/**
 * Why the registration failed, in the two or three words a roster cell or a breakdown chip has
 * room for.
 *
 * Not `registrationErrorHelp`, which is the full sentence written for the student it happened to;
 * this one only tells failures apart at a glance, so keep the sentence wherever there is room.
 */
export const registrationErrorShortLabel = (
  t: CreditRegistrationTFunction,
  errorCode: CreditRegistrationErrorCode | null | undefined,
): string | null =>
  errorCode ? labelFrom(t, ERROR_CODE_SHORT_KEYS, errorCode, SHORT_REASON_UNKNOWN_KEY) : null

const LEDGER_STATE_KEYS = {
  pending: "credit-registration-ledger-state-pending",
  likely_ignoring_linking_emails: "credit-registration-ledger-state-likely-ignoring-linking-emails",
  ready_to_submit: "credit-registration-ledger-state-ready-to-submit",
  resolving_enrolment: "credit-registration-ledger-state-resolving-enrolment",
  checking_enrolment: "credit-registration-ledger-state-checking-enrolment",
  no_usable_enrolment: "credit-registration-ledger-state-no-usable-enrolment",
  submitting: "credit-registration-ledger-state-submitting",
  submission_uncertain: "credit-registration-ledger-state-submission-uncertain",
  awaiting_verification: "credit-registration-ledger-state-awaiting-verification",
  partially_registered: "credit-registration-ledger-state-partially-registered",
  registered: "credit-registration-ledger-state-registered",
  duplicate: "credit-registration-ledger-state-duplicate",
  not_improved: "credit-registration-ledger-state-not-improved",
  misregistered: "credit-registration-ledger-state-misregistered",
  failed_retryable: "credit-registration-ledger-state-failed-retryable",
  failed_permanent: "credit-registration-ledger-state-failed-permanent",
  blocked: "credit-registration-ledger-state-blocked",
  cancelled: "credit-registration-ledger-state-cancelled",
} as const satisfies Record<CreditRegistrationState, string>

const LEDGER_STATE_UNKNOWN_KEY = "credit-registration-ledger-state-unknown"

/** `pending` alone does not say what the row is waiting for, and the waits are unrelated. */
const PENDING_REASON_STATE_KEYS = {
  completion: "credit-registration-ledger-state-pending-completion",
  student_number: "credit-registration-ledger-state-pending-student-number",
  course_code: "credit-registration-ledger-state-pending-course-code",
} as const satisfies Record<CreditRegistrationPendingReason, string>

const LEDGER_STATES = Object.keys(LEDGER_STATE_KEYS) as CreditRegistrationState[]

/** Lets a caller holding an opaque backend string decide whether it names a state. */
export const isLedgerState = (value: string): value is CreditRegistrationState =>
  (LEDGER_STATES as string[]).includes(value)

/**
 * One stored state in words, for every badge, column, chart title and select option that shows
 * one. The wire name stays quotable beside it — an operator reporting a row to support quotes the
 * token, not the label.
 *
 * `pendingReason` only matters for `pending`, which otherwise does not say what the row waits for.
 * Not `registrationStatusLabel`, which names the collapsed stage the student is shown.
 */
export const registrationLedgerStateLabel = (
  t: CreditRegistrationTFunction,
  state: CreditRegistrationState,
  pendingReason?: CreditRegistrationPendingReason | null,
): string =>
  state === "pending" && pendingReason
    ? labelFrom(t, PENDING_REASON_STATE_KEYS, pendingReason, LEDGER_STATE_KEYS.pending)
    : labelFrom(t, LEDGER_STATE_KEYS, state, LEDGER_STATE_UNKNOWN_KEY)

/** Which "you told us you enrolled" sentence a stored answer earns; they name different places. */
export const enrolmentConfirmedSentence = (
  t: CreditRegistrationTFunction,
  route: CreditRegistrationEnrolmentRoute | null | undefined,
  date: string,
): string =>
  translateKey(
    t,
    route === "open_university"
      ? "credit-registration-you-told-us-you-enrolled-open-university"
      : "credit-registration-you-told-us-you-enrolled-sisu",
    { date },
  )

const MOOCFI_COMPLETION_STATUS_KEYS = {
  // Only before the page's own sync has stored the completion, so it reads as under way.
  registering_on_courses: {
    heading: "credit-registration-status-sending",
    body: "credit-registration-explanation-starting",
  },
  registration_paused: {
    heading: "credit-registration-moocfi-paused-heading",
    body: "credit-registration-moocfi-paused",
  },
  before_cutoff: {
    heading: "credit-registration-moocfi-before-cutoff-heading",
    body: "credit-registration-moocfi-before-cutoff",
  },
  not_eligible: {
    heading: "credit-registration-moocfi-not-eligible-heading",
    body: "credit-registration-moocfi-not-eligible",
  },
  registered_on_moocfi: {
    heading: "credit-registration-moocfi-registered-on-moocfi-heading",
    body: "credit-registration-moocfi-registered-on-moocfi",
  },
  equivalent_registered: {
    heading: "credit-registration-moocfi-registered-on-moocfi-heading",
    body: "credit-registration-moocfi-equivalent-registered",
  },
  removed_from_moocfi: {
    heading: "credit-registration-moocfi-removed-heading",
    body: "credit-registration-moocfi-removed",
  },
} as const satisfies Record<MoocfiCompletionStatus, { heading: string; body: string }>

/** The heading and sentence for a mooc.fi completion that has no registration card of its own. */
export const moocfiCompletionStatusCopy = (
  t: CreditRegistrationTFunction,
  status: MoocfiCompletionStatus,
): { heading: string; body: string } => {
  const keys =
    widenedLookup(MOOCFI_COMPLETION_STATUS_KEYS, status) ??
    MOOCFI_COMPLETION_STATUS_KEYS.not_eligible
  return { heading: translateKey(t, keys.heading), body: translateKey(t, keys.body) }
}
