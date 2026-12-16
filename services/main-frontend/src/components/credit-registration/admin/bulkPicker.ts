import { chunk, omit } from "lodash"

import {
  getCreditRegistrationsForAdminByIds,
  listCreditRegistrationIdsForAdmin,
} from "@/generated/api/sdk.generated"
import type {
  AdminCreditRegistrationRow,
  CreditRegistrationErrorCode,
  CreditRegistrationState,
  CreditRegistrationVerdictKind,
  ListCreditRegistrationsForAdminData,
  SisuCatalogCheck,
  TimelinePhase,
} from "@/generated/api/types.generated"
import { zSisuCatalogCheck, zTimelinePhase } from "@/generated/api/zod.generated"
import { includeIf, omitUndefined } from "@/shared-module/common/utils/nullability"
import { creditRegistrationSystemRoute } from "@/shared-module/common/utils/routes"

import type { CreditRegistrationTFunction } from "../constants"
import { BULK_BATCH_SIZE } from "./bulkRun"

/**
 * The System tab's query parameters for the bulk picker. Prefixed, so they never collide with
 * the tab's other sections' parameters.
 */
export const BULK_PARAM = {
  state: "bulk_state",
  errorCode: "bulk_error_code",
  courseId: "bulk_course_id",
  phase: "bulk_phase",
  needsAttention: "bulk_needs_attention",
  sisuCheck: "bulk_sisu_check",
  sisuCourseCode: "bulk_sisu_course_code",
  verdict: "bulk_verdict",
  reacted: "bulk_reacted",
} as const

/** The id of the bulk changes section on the System tab. */
export const BULK_CHANGES_ANCHOR = "bulk-changes"

const TRUE = "true"
const FALSE = "false"

/** The standing verdicts the picker can narrow to; handled-another-way rows are canceled. */
export const PICKABLE_VERDICTS = [
  "not_enrolled",
  "wrong_course",
] as const satisfies readonly CreditRegistrationVerdictKind[]
export type PickableVerdict = (typeof PICKABLE_VERDICTS)[number]

/** What the bulk picker is narrowed to. */
export interface BulkPickerFilter {
  state?: CreditRegistrationState
  errorCode?: CreditRegistrationErrorCode
  courseId?: string
  phase?: TimelinePhase
  needsAttention?: boolean
  sisuCheck?: SisuCatalogCheck
  sisuCourseCode?: string
  verdict?: PickableVerdict
  /** With a Needs attention section: only its rows someone has, or has not, reacted to. */
  reacted?: boolean
}

/** The System tab's bulk picker, opened and narrowed to `filter`. */
export const bulkPickerHref = (filter: BulkPickerFilter): string => {
  const params = new URLSearchParams()
  const set = (name: string, value: string | undefined) => {
    if (value) {
      params.set(name, value)
    }
  }
  set(BULK_PARAM.state, filter.state)
  set(BULK_PARAM.errorCode, filter.errorCode)
  set(BULK_PARAM.courseId, filter.courseId)
  set(BULK_PARAM.phase, filter.phase)
  set(BULK_PARAM.needsAttention, filter.needsAttention ? TRUE : undefined)
  set(BULK_PARAM.sisuCheck, filter.sisuCheck)
  set(BULK_PARAM.sisuCourseCode, filter.sisuCourseCode)
  set(BULK_PARAM.verdict, filter.verdict)
  set(BULK_PARAM.reacted, filter.reacted?.toString())
  return `${creditRegistrationSystemRoute()}?${params.toString()}#${BULK_CHANGES_ANCHOR}`
}

/** A `true`/`false` URL parameter; anything else, including none, is `undefined`. */
export const booleanParam = (value: string | undefined): boolean | undefined =>
  value === TRUE ? true : value === FALSE ? false : undefined

const isTimelinePhase = (value: string | undefined): value is TimelinePhase =>
  zTimelinePhase.safeParse(value).success

const isSisuCheck = (value: string | undefined): value is SisuCatalogCheck =>
  zSisuCatalogCheck.safeParse(value).success

/** Narrows a URL parameter to a verdict the picker can filter by. */
export const isPickableVerdict = (value: string | undefined): value is PickableVerdict =>
  PICKABLE_VERDICTS.some((verdict) => verdict === value)

const VERDICT_FILTER_KEYS = {
  not_enrolled: "credit-registration-admin-filter-verdict-not-enrolled",
  wrong_course: "credit-registration-admin-filter-verdict-wrong-course",
} as const satisfies Record<PickableVerdict, string>

/** A standing verdict as a filter option names it. */
export const verdictFilterLabel = (t: CreditRegistrationTFunction, verdict: PickableVerdict) =>
  t(VERDICT_FILTER_KEYS[verdict])

/** The filter a URL names. Unknown values are dropped rather than sent to the server. */
export const bulkPickerFilterFrom = (param: (name: string) => string | undefined) => {
  const phase = param(BULK_PARAM.phase)
  const sisuCheck = param(BULK_PARAM.sisuCheck)
  const verdict = param(BULK_PARAM.verdict)
  const filter: BulkPickerFilter = {
    needsAttention: param(BULK_PARAM.needsAttention) === TRUE,
  }
  const state = param(BULK_PARAM.state)
  const errorCode = param(BULK_PARAM.errorCode)
  const courseId = param(BULK_PARAM.courseId)
  const sisuCourseCode = param(BULK_PARAM.sisuCourseCode)?.trim()
  if (state) {
    filter.state = state as CreditRegistrationState
  }
  if (errorCode) {
    filter.errorCode = errorCode as CreditRegistrationErrorCode
  }
  if (courseId) {
    filter.courseId = courseId
  }
  if (isTimelinePhase(phase)) {
    filter.phase = phase
  }
  if (isSisuCheck(sisuCheck)) {
    filter.sisuCheck = sisuCheck
  }
  if (sisuCourseCode) {
    filter.sisuCourseCode = sisuCourseCode
  }
  if (isPickableVerdict(verdict)) {
    filter.verdict = verdict
  }
  const reacted = booleanParam(param(BULK_PARAM.reacted))
  if (reacted !== undefined) {
    filter.reacted = reacted
  }
  return filter
}

/** Whether the filter narrows the list at all; an unnarrowed list is never offered for picking. */
export const isNarrowed = (filter: BulkPickerFilter): boolean =>
  Object.values(filter).some((value) => value !== undefined && value !== false)

type ListQuery = NonNullable<ListCreditRegistrationsForAdminData["query"]>

/**
 * The part of the list query that `needsAttention` with a phase, or with a Sisu problem on a code,
 * turns into one Needs attention section, as the server places rows in it. Replaced attempts with a
 * late mooc.fi report can sit in a section, so they are let in.
 */
const attentionQuery = (filter: BulkPickerFilter): ListQuery => {
  const base: ListQuery = {
    ...includeIf(filter.phase, { phase: filter.phase && [filter.phase] }),
    ...includeIf(filter.needsAttention, { needs_attention: true }),
    ...includeIf(filter.sisuCheck, { sisu_check: filter.sisuCheck }),
    ...includeIf(filter.sisuCourseCode, { sisu_course_code: filter.sisuCourseCode }),
  }
  if (filter.needsAttention && filter.sisuCheck && filter.sisuCourseCode) {
    return {
      ...omit(base, ["needs_attention", "sisu_check", "sisu_course_code"]),
      include_superseded: true,
      attention_sisu_check: filter.sisuCheck,
      attention_sisu_course_code: filter.sisuCourseCode,
    }
  }
  if (filter.needsAttention && filter.phase) {
    return {
      ...omit(base, ["needs_attention", "phase"]),
      include_superseded: true,
      attention_phase: filter.phase,
    }
  }
  return base
}

/** The list query for the picker's rows, without paging. */
const bulkMatchQuery = (filter: BulkPickerFilter): ListQuery => ({
  include_not_started: true,
  // A stable order, so paging through every match for a large run neither skips nor repeats rows.
  sort: "created",
  ...includeIf(filter.state, { state: filter.state && [filter.state] }),
  ...includeIf(filter.errorCode, { error_code: filter.errorCode && [filter.errorCode] }),
  ...includeIf(filter.courseId, { course_id: filter.courseId }),
  ...attentionQuery(filter),
  ...includeIf(filter.verdict, { enrolment_verdict: filter.verdict && [filter.verdict] }),
  ...omitUndefined({ attention_reacted: filter.reacted }),
})

/** The list query for a page of the picker's rows. */
export const bulkListQuery = (filter: BulkPickerFilter, limit: number, page = 1): ListQuery => ({
  page,
  limit,
  ...bulkMatchQuery(filter),
})

/**
 * Every row the filter matches, in the list's stable order. Ids are resolved in one request and the
 * rows loaded by id, so the Needs attention queue is read once, not per page. Rows gone by load
 * time are left out.
 */
export const fetchAllMatchingRows = async (
  filter: BulkPickerFilter,
  onProgress?: (fetchedCount: number, totalCount: number) => void,
): Promise<AdminCreditRegistrationRow[]> => {
  const ids = await listCreditRegistrationIdsForAdmin({ query: bulkMatchQuery(filter) })
  const rows: AdminCreditRegistrationRow[] = []
  for (const batch of chunk(ids, BULK_BATCH_SIZE)) {
    const loaded = await getCreditRegistrationsForAdminByIds({
      body: { credit_registration_ids: batch },
    })
    const byId = new Map(loaded.map((row) => [row.id, row]))
    rows.push(...batch.flatMap((id) => byId.get(id) ?? []))
    onProgress?.(rows.length, ids.length)
  }
  return rows
}
