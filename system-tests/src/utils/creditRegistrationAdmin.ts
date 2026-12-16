/**
 * Reader for the admin credit-registration API (`/api/v0/main-frontend/credit-registration-admin`).
 *
 * Every typed function here fails on anything but a 2xx, so a spec proving a refusal uses one of the
 * exported URLs itself. The interfaces carry only the subset of each DTO these specs read.
 */

import type { APIRequestContext, APIResponse } from "@playwright/test"

import { getJson, MAIN_FRONTEND_API, queryString } from "./creditRegistration"
import type { CreditRegistrationPhase } from "./suotarControl"

export const CREDIT_REGISTRATION_ADMIN_API = `${MAIN_FRONTEND_API}/credit-registration-admin`
export const ADMIN_REGISTRATIONS_URL = `${CREDIT_REGISTRATION_ADMIN_API}/registrations`

export const adminRegistrationUrl = (registrationId: string): string =>
  `${ADMIN_REGISTRATIONS_URL}/${registrationId}`

export const adminRegistrationTransitionUrl = (registrationId: string): string =>
  `${adminRegistrationUrl(registrationId)}/transition`

export const ADMIN_MANUAL_LINK_URL = `${CREDIT_REGISTRATION_ADMIN_API}/account-linking/manual-link`

export interface AdminPhaseStatus {
  phase: string
  process_name: string
  last_heartbeat_at: string | null
  paused_at: string | null
  pause_reason: string | null
  is_known_phase: boolean
}

export interface AdminRegistrationRow {
  id: string
  email: string | null
  state: string
  /** What a `pending` row waits on, derived per request; null in every other state. */
  pending_reason: "completion" | "student_number" | "course_code" | null
  error_code: string | null
  needs_admin_attention: boolean
  submit_retry_count: number
  /** Frozen on the row before it was sent, so not always the number the account is linked to now. */
  student_number: string | null
  selected_enrolment_id: string | null
}

export interface AdminRegistrationsPage {
  data: AdminRegistrationRow[]
  total_count: number
}

export interface AdminRegistrationAction {
  action: string
  actor_role: string
  reason: string | null
  before_state: string | null
  after_state: string | null
}

/** One of the two student terminal-state mails, as the admin detail view reports it. */
export interface AdminNotificationEmail {
  kind: "action_needed" | "registered"
  /** Stable for the life of the row: a change here means a second mail of this kind went out. */
  email_delivery_id: string
  send_status: { email_send_status: string; sent_at: string | null }
}

/** One attempt as the admin detail view reports it. */
export interface AdminRegistrationAttempt {
  id: string
  state: string
  /** What a `pending` row waits on; `null` in every other state. */
  pending_reason: "completion" | "student_number" | "course_code" | null
  attempt_number: number
  superseded: boolean
  superseded_by_id: string | null
  course_module_id: string
  terminal_at: string | null
  needs_admin_attention: boolean
  /** Frozen before the attempt was sent, so it is the grade this attempt actually carried. */
  grade_id: string | null
  grade_scale_id: string | null
  /** The `hy-kur-…` id import answered with, if it answered. */
  submitted_attainment_id: string | null
  /** The attainment the study registry holds for this row, which may not be one we submitted. */
  sisu_attainment_id: string | null
  sisu_person_id: string | null
  next_attempt_at: string
  /** Suotar's `retryAfter` for a pending submission. */
  resubmit_not_before: string | null
  /** What the single-row hand transition would allow on this row. */
  hand_actions: {
    resubmission:
      | { kind: "allowed"; risk: string }
      | { kind: "refused"; refusal: string; available_at: string | null }
    cancel_refusal: string | null
    check_now: string | null
  }
}

export interface AdminRegistrationDetails {
  registration: AdminRegistrationAttempt
  /** Every attempt for the same completion, this one included. */
  attempts: AdminRegistrationAttempt[]
  events: { kind: string; details: unknown; request_item_id: string | null }[]
  suotar_api_calls: { id: string }[]
  actions: AdminRegistrationAction[]
  notification_emails: AdminNotificationEmail[]
  /** Only on a row the study registry declined as no improvement. */
  not_improved_attainment: { grade_id: string | null; grade_scale_id: string | null } | null
  /** Only on a mooc.fi row. */
  moocfi_completion: AdminMoocfiCompletion | null
}

export interface AdminMoocfiCompletion {
  moocfi_completion_id: string
  raw_grade: string | null
  upstream_checked_at: string
  /** Reporting this attempt's registration. */
  registration_report: {
    is_skipped: boolean
    reported_at: string | null
    attempt_count: number
  }
}

export interface AccountLinkingCourseCode {
  course_code: string
  modules: { course_id: string | null; last_listed_at: string | null }[]
  linking: { listed_person_count: number } | null
}

export interface AccountLinkingStats {
  course_codes: AccountLinkingCourseCode[]
}

/** When an enrolment list last fed account linking for one of the course's modules. */
export const linkingListedAt = (stats: AccountLinkingStats, courseId: string): string | null =>
  stats.course_codes.flatMap((code) => code.modules).find((module) => module.course_id === courseId)
    ?.last_listed_at ?? null

export interface AdminRegistrationFilter {
  student_number?: string
  /** A course or a mooc.fi target. */
  course_id?: string
  user_id?: string
  state?: string
  needs_admin_attention?: boolean
  include_superseded?: boolean
  /** Defaults to true here, unlike in the API: a spec looking up its own row never wants it hidden. */
  include_not_started?: boolean
  limit?: number
}

/** A page of the ledger, including rows waiting on a student who has not started. */
export const listAdminRegistrations = (
  request: APIRequestContext,
  filter: AdminRegistrationFilter = {},
): Promise<AdminRegistrationsPage> =>
  getJson<AdminRegistrationsPage>(
    request,
    `${ADMIN_REGISTRATIONS_URL}${queryString({ include_not_started: true, ...filter })}`,
  )

export const adminRegistrationDetails = (
  request: APIRequestContext,
  registrationId: string,
): Promise<AdminRegistrationDetails> =>
  getJson<AdminRegistrationDetails>(request, adminRegistrationUrl(registrationId))

export const accountLinkingStats = (request: APIRequestContext): Promise<AccountLinkingStats> =>
  getJson<AccountLinkingStats>(request, `${CREDIT_REGISTRATION_ADMIN_API}/account-linking`)

export interface AdminAuditRow {
  action: string
  target_kind: string
  target_id: string | null
  target_phase: string | null
  actor_role: string
  reason: string | null
}

export interface AdminAuditPage {
  data: AdminAuditRow[]
  total_count: number
}

export interface AdminAuditFilter {
  action?: string
  actor_role?: string
  target_kind?: string
  target_id?: string
  target_phase?: string
  course_id?: string
  limit?: number
}

/** The global action log, covering both actor kinds and every target kind. */
export const adminAuditLog = (
  request: APIRequestContext,
  filter: AdminAuditFilter = {},
): Promise<AdminAuditPage> =>
  // Spread: an interface has no index signature, so it does not satisfy `queryString`'s parameter.
  getJson<AdminAuditPage>(
    request,
    `${CREDIT_REGISTRATION_ADMIN_API}/audit${queryString({ ...filter })}`,
  )

export interface AdminErrorCodeWindow {
  error_code: string
  retryability: string
  current_count: number
  previous_count: number
}

export interface AdminErrorsByCode {
  window_secs: number
  codes: AdminErrorCodeWindow[]
  verdicts: { registered_count: number; failed_permanent_count: number; total_count: number }
}

/** Error events grouped by code over one window, and the same window before it. */
export const errorsByCode = (
  request: APIRequestContext,
  windowSecs?: number,
): Promise<AdminErrorsByCode> =>
  getJson<AdminErrorsByCode>(
    request,
    `${CREDIT_REGISTRATION_ADMIN_API}/errors/by-code${queryString({ window_secs: windowSecs })}`,
  )

export interface AdminAttentionItem {
  credit_registration_id: string
  email: string | null
  state: string
  error_code: string | null
  attempt_count: number
  reasons: string[]
}

export interface AdminAttentionItems {
  /** The counted rows, one entry per timeline phase that has any. */
  phases: { phase: string; items: AdminAttentionItem[] }[]
  running_late: AdminAttentionItem[]
  /** Rows a blocking problem accounts for, under that problem. */
  explained_by_problem: { items: AdminAttentionItem[] }[]
  total_count: number
  counts_by_reason: { reason: string; count: number }[]
}

/** Every row the tab lists outside the dismissed ones, whichever section it is in. */
export const listedAttentionItems = (attention: AdminAttentionItems): AdminAttentionItem[] => [
  ...attention.phases.flatMap((phase) => phase.items),
  ...attention.running_late,
  ...attention.explained_by_problem.flatMap((group) => group.items),
]

/** The rows the detectors say need a human, each carrying every detector that picked it. */
export const attentionItems = (request: APIRequestContext): Promise<AdminAttentionItems> =>
  getJson<AdminAttentionItems>(request, `${CREDIT_REGISTRATION_ADMIN_API}/attention`)

export interface AdminPhaseRow {
  phase: string
  process_name: string
  is_known_phase: boolean
  last_heartbeat_at: string | null
  paused_at: string | null
  heartbeat_late: boolean
  failing: boolean
  owned_states: string[]
  queue_depth: number | null
}

export interface AdminPhaseList {
  phases: AdminPhaseRow[]
  paused_globally: boolean
}

/** One row per pipeline phase, pre-sorted by process then pipeline order. */
export const listAdminPhases = (request: APIRequestContext): Promise<AdminPhaseList> =>
  getJson<AdminPhaseList>(request, `${CREDIT_REGISTRATION_ADMIN_API}/phases`)

/** A course module or a mooc.fi target on the Courses tab. */
export interface AdminCreditUnitStats {
  credit_unit_id: string
  /** `null` for a mooc.fi target, as is `course_module_id`. */
  course_id: string | null
  course_module_id: string | null
  course_name: string
  external_credit_target: AdminExternalCreditTarget | null
  /** `null` on a module and on a target with no live codes. */
  external_credit_target_code: AdminExternalCreditTargetCode | null
  paused_at: string | null
  eligible_completion_count: number
  registration_count: number
  config_checked_at: string | null
  check: { course_code_allowed: boolean | null }
}

/** The subset of a mooc.fi target the admin specs read or send back. */
export interface AdminExternalCreditTarget {
  id: string
  moocfi_course_id: string
  moocfi_course_slug: string
  name: string
  language_code: string
  delegated_at: string
  enabled_at: string | null
  paused_at: string | null
}

/** The subset of one Sisu course code of a target the admin specs read. */
export interface AdminExternalCreditTargetCode {
  id: string
  name: string
  uh_course_code: string
  minimum_tier: number | null
  prerequisite_code_id: string | null
  equivalent_course_codes: string[]
}

export const ADMIN_EXTERNAL_CREDIT_TARGETS_URL = `${CREDIT_REGISTRATION_ADMIN_API}/courses/external-targets`

export const adminExternalCreditTargetUrl = (externalCreditTargetId: string): string =>
  `${ADMIN_EXTERNAL_CREDIT_TARGETS_URL}/${externalCreditTargetId}`

/** The form's payload for `target` as it stands, for a spec that changes one field of it. */
export const externalCreditTargetPayload = (target: AdminExternalCreditTarget, reason: string) => ({
  moocfi_course_id: target.moocfi_course_id,
  moocfi_course_slug: target.moocfi_course_slug,
  name: target.name,
  language_code: target.language_code,
  delegated_at: target.delegated_at,
  enabled: target.enabled_at !== null,
  reason,
})

export interface AdminCourseStats {
  credit_units: AdminCreditUnitStats[]
  misconfigured_count: number
}

/**
 * One row per course module with credit registration enabled and per mooc.fi target, with its
 * configuration verdict.
 */
export const creditRegistrationCourseStats = (
  request: APIRequestContext,
): Promise<AdminCourseStats> =>
  getJson<AdminCourseStats>(request, `${CREDIT_REGISTRATION_ADMIN_API}/courses`)

export interface AdminReconciliation {
  finding_count: number
  never_entered_count: number
  outcome_uncertain_count: number
  several_submitted_attainments_count: number
  misregistered_count: number
  legacy_divergence_count: number
}

/** The drift detectors, whose counts add up to `finding_count`. */
export const creditRegistrationReconciliation = (
  request: APIRequestContext,
): Promise<AdminReconciliation> =>
  getJson<AdminReconciliation>(request, `${CREDIT_REGISTRATION_ADMIN_API}/reconciliation`)

export interface SuotarApiCallDetails {
  request_body_sample: unknown
  response_body_sample: unknown
  ledger_references: {
    credit_registration_id: string
    request_item_id: string | null
    student_number: string | null
    first_name: string | null
    last_name: string | null
  }[]
  events: { credit_registration_id: string }[]
}

export const suotarApiCall = (
  request: APIRequestContext,
  suotarApiCallId: string,
): Promise<SuotarApiCallDetails> =>
  getJson<SuotarApiCallDetails>(
    request,
    `${CREDIT_REGISTRATION_ADMIN_API}/suotar-api-calls/${suotarApiCallId}`,
  )

export const ADMIN_RESOLVE_PERSON_URL = `${CREDIT_REGISTRATION_ADMIN_API}/account-linking/resolve-person`

/** The subset of `adminResolveStudentNumberForLinking` the linking specs read. */
export interface AdminResolvedStudentNumber {
  found: boolean
  /** Set when the registry answered with an error other than `personNotFound`. */
  lookup_error_code: string | null
  already_linked_to_user_id: string | null
  already_linked_via: string | null
  linking_emails: { id: string; emailed_to: string }[]
}

/**
 * Who the registry says a number belongs to, and every linking mail we have claimed for them. The
 * only read that answers "was this person mailed a link".
 */
export const adminResolveStudentNumber = async (
  request: APIRequestContext,
  studentNumber: string,
): Promise<AdminResolvedStudentNumber> => {
  const response = await request.post(ADMIN_RESOLVE_PERSON_URL, {
    data: { student_number: studentNumber },
  })
  if (!response.ok()) {
    throw new Error(
      `Resolving ${studentNumber} answered ${response.status()}: ${await response.text()}`,
    )
  }
  return (await response.json()) as AdminResolvedStudentNumber
}

export type PhaseAction = "pause" | "resume" | "run-now"

/** Raw: for the specs proving an unknown phase name or a missing reason is refused. */
export const postAdminPhaseAction = (
  request: APIRequestContext,
  phase: string,
  action: PhaseAction,
  reason: string | null,
): Promise<APIResponse> =>
  request.post(`${CREDIT_REGISTRATION_ADMIN_API}/phases/${phase}/${action}`, { data: { reason } })

const phaseAction = async (
  request: APIRequestContext,
  phase: CreditRegistrationPhase,
  action: PhaseAction,
  reason: string | null,
): Promise<AdminPhaseStatus> => {
  const response = await postAdminPhaseAction(request, phase, action, reason)
  if (!response.ok()) {
    throw new Error(
      `${action} on the ${phase} phase answered ${response.status()}: ${await response.text()}`,
    )
  }
  return (await response.json()) as AdminPhaseStatus
}

export const pausePhase = (
  request: APIRequestContext,
  phase: CreditRegistrationPhase,
  reason: string,
): Promise<AdminPhaseStatus> => phaseAction(request, phase, "pause", reason)

export const resumePhase = (
  request: APIRequestContext,
  phase: CreditRegistrationPhase,
): Promise<AdminPhaseStatus> => phaseAction(request, phase, "resume", null)

export const runPhaseNow = (
  request: APIRequestContext,
  phase: CreditRegistrationPhase,
): Promise<AdminPhaseStatus> => phaseAction(request, phase, "run-now", null)

/**
 * Un-parks one ledger row so the next tick claims it: the first verify poll is scheduled two minutes
 * after a submission and an uncertain one fifteen, neither of which fits in a test.
 */
export const makeRegistrationDueNow = async (
  request: APIRequestContext,
  registrationId: string,
): Promise<void> => {
  const url = adminRegistrationTransitionUrl(registrationId)
  const response = await request.post(url, {
    data: {
      action: { kind: "check_now" },
      reason: "System test: check without waiting out the backoff.",
    },
  })
  if (!response.ok()) {
    throw new Error(`POST ${url} answered ${response.status()}: ${await response.text()}`)
  }
  const body = await response.json()
  if (body.outcome === "refused") {
    throw new Error(`POST ${url} refused check_now: ${body.refusal}`)
  }
}

/**
 * Presses "Requeue retryable" for one module: makes its `failed_retryable` rows that wait out a
 * backoff due now. Returns how many it requeued.
 */
export const requeueRetryable = async (
  request: APIRequestContext,
  courseModuleId: string,
): Promise<number> => {
  const url = `${ADMIN_REGISTRATIONS_URL}/requeue-retryable`
  const response = await request.post(url, {
    data: {
      course_module_id: courseModuleId,
      reason: "System test: the study registry is answering again.",
    },
  })
  if (!response.ok()) {
    throw new Error(`POST ${url} answered ${response.status()}: ${await response.text()}`)
  }
  const body: { requeued_count: number } = await response.json()
  return body.requeued_count
}

export interface ManualLinkPayload {
  user_id: string
  student_number: string
  sisu_person_id: string
  reason: string
}

/** Raw: every spec that links by hand is either proving a refusal or reading the outcome. */
export const postAdminManualLink = (
  request: APIRequestContext,
  payload: ManualLinkPayload,
): Promise<APIResponse> => request.post(ADMIN_MANUAL_LINK_URL, { data: payload })
