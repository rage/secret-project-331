import { keepPreviousData, useQuery, useQueryClient } from "@tanstack/react-query"

import {
  getAccountLinkingCourseEnroleesOptions,
  getAccountLinkingCoursesOptions,
  getAccountLinkingStatsOptions,
  getAccountLinkingUnlinkedEnroleesOptions,
  getAccountLinkingStatsQueryKey,
  getCreditRegistrationAttentionItemsOptions,
  getCreditRegistrationAttentionItemsQueryKey,
  getCreditRegistrationEnrolmentChecksOptions,
  getCreditRegistrationErrorsByCodeOptions,
  getCreditRegistrationForAdminOptions,
  getCreditRegistrationForAdminQueryKey,
  getCreditRegistrationLinkingCandidatesOptions,
  getCreditRegistrationOverviewOptions,
  getCreditRegistrationOverviewQueryKey,
  getCreditRegistrationPipelineHistoryOptions,
  getCreditRegistrationReconciliationOptions,
  getCreditRegistrationReconciliationQueryKey,
  getCreditRegistrationCourseSummaryOptions,
  getCreditRegistrationStatsByCourseOptions,
  getCreditRegistrationStatsByCourseQueryKey,
  getSuotarHealthOptions,
  listAccountLinkingEmailsOptions,
  listCreditRegistrationAdminActionsOptions,
  listCreditRegistrationAdminActionsQueryKey,
  listCreditRegistrationPhasesOptions,
  listCreditRegistrationsForAdminOptions,
  listCreditRegistrationsForAdminQueryKey,
  listSuotarApiCallsOptions,
  listVerifiedStudentNumbersForAdminOptions,
  listVerifiedStudentNumbersForAdminQueryKey,
} from "@/generated/api/@tanstack/react-query.generated"
import type {
  CreditRegistrationAlertId,
  CreditRegistrationOverview,
  CreditRegistrationStatsByCourse,
  GetCreditRegistrationAttentionItemsData,
  ListAccountLinkingEmailsData,
  ListCreditRegistrationAdminActionsData,
  ListCreditRegistrationsForAdminData,
  ListSuotarApiCallsData,
  ListVerifiedStudentNumbersForAdminData,
} from "@/generated/api/types.generated"
import { STUDENT_NUMBERS_QUERY_KEY } from "@/hooks/useStudentNumbers"
import { useIsDocumentHidden } from "@/shared-module/common/hooks/useIsDocumentHidden"
import { includeIf } from "@/shared-module/common/utils/nullability"
import { isRecord } from "@/shared-module/common/utils/objects"

import { REGISTRATIONS_BY_USER_IDS_QUERY_KEY } from "../teacherCreditRegistrations"

/** Group-bys over the ledger, so not a cheap read. */
const OVERVIEW_REFETCH_INTERVAL_MS = 30_000
const LIST_REFETCH_INTERVAL_MS = 60_000
const LIVE_ITEM_REFETCH_INTERVAL_MS = 5_000
const HIDDEN_ITEM_REFETCH_INTERVAL_MS = 60_000
/** Matches the other pod views in the repo: a wedged phase should show within seconds. */
const PHASE_REFETCH_INTERVAL_MS = 10_000
const ATTENTION_REFETCH_INTERVAL_MS = 20_000
/** The tab an operator sits on during an incident. */
const CALL_LOG_REFETCH_INTERVAL_MS = 15_000
const RECONCILIATION_REFETCH_INTERVAL_MS = 120_000
const HISTORY_REFETCH_INTERVAL_MS = 300_000
/** The shortest window the health endpoint reports. */
export const HOUR_SECS = 3600

/** The window the Linking page reads its linking email counts over. */
export const LINKING_STATS_WINDOW_DAYS = 30

const GC_TIME_MS = 5 * 60_000

// The global QueryClient sets gcTime/staleTime near zero, so without an opt-in every tab switch
// refetches everything. A polled query is fresh until its own interval is due anyway.
const polled = (intervalMs: number) => ({
  refetchInterval: intervalMs,
  staleTime: intervalMs,
  gcTime: GC_TIME_MS,
})

/** The alert banner and every tab badge share this key with the Overview tiles, so none can disagree. */
export const useCreditRegistrationOverview = () =>
  useQuery({
    ...getCreditRegistrationOverviewOptions(),
    ...polled(OVERVIEW_REFETCH_INTERVAL_MS),
    refetchOnWindowFocus: true,
  })

export const useSuotarHealth = () =>
  useQuery({
    ...getSuotarHealthOptions(),
    ...polled(OVERVIEW_REFETCH_INTERVAL_MS),
  })

/**
 * The call log for the filters currently in the URL. The caller-filter options come off this
 * response, so the previous page is kept while a new filter key loads rather than blanking both.
 */
export const useSuotarApiCalls = (query: NonNullable<ListSuotarApiCallsData["query"]>) =>
  useQuery({
    ...listSuotarApiCallsOptions({ query }),
    ...polled(CALL_LOG_REFETCH_INTERVAL_MS),
    placeholderData: keepPreviousData,
  })

export const useAdminCreditRegistrations = (
  query: NonNullable<ListCreditRegistrationsForAdminData["query"]>,
  { paused, enabled = true }: { paused: boolean; enabled?: boolean },
) =>
  useQuery({
    ...listCreditRegistrationsForAdminOptions({ query }),
    enabled,
    // A table that reshuffles under a click is worse than a stale one.
    refetchInterval: paused ? false : LIST_REFETCH_INTERVAL_MS,
    staleTime: LIST_REFETCH_INTERVAL_MS,
    gcTime: GC_TIME_MS,
  })

/**
 * One registration, polled until it is terminal: often while the tab is in view, now and then
 * while it is hidden, and at once when it is shown again.
 */
export const useAdminCreditRegistration = (creditRegistrationId: string) => {
  const isHidden = useIsDocumentHidden()
  return useQuery({
    ...getCreditRegistrationForAdminOptions({
      path: { credit_registration_id: creditRegistrationId },
    }),
    refetchInterval: (observed) => {
      if (observed.state.data?.registration.terminal_at) {
        return false
      }
      return isHidden ? HIDDEN_ITEM_REFETCH_INTERVAL_MS : LIVE_ITEM_REFETCH_INTERVAL_MS
    },
    // The detail page marks its title when the registration changes in a hidden tab.
    refetchIntervalInBackground: true,
    refetchOnWindowFocus: true,
    staleTime: LIVE_ITEM_REFETCH_INTERVAL_MS,
    gcTime: GC_TIME_MS,
  })
}

/**
 * The linking-candidates request. `isGuessableOnly` asks for only the people a linking email can
 * still help: not linked, and enrolled before account linking began.
 */
export const linkingCandidatesRequest = (
  creditRegistrationId: string,
  isGuessableOnly: boolean,
) => ({
  path: { credit_registration_id: creditRegistrationId },
  ...includeIf(isGuessableOnly, { query: { guessable: true } }),
})

/**
 * Fetches the code's enrolment list live from Sisu on every open; nothing is cached past the dialog.
 */
export const useLinkingCandidates = (
  creditRegistrationId: string,
  isEnabled: boolean,
  isGuessableOnly = false,
) =>
  useQuery({
    ...getCreditRegistrationLinkingCandidatesOptions(
      linkingCandidatesRequest(creditRegistrationId, isGuessableOnly),
    ),
    enabled: isEnabled,
    staleTime: 0,
    gcTime: 0,
    refetchOnWindowFocus: false,
  })

/** The courses a linking email can be sent for by hand, loaded once the dialog opens. */
export const useAccountLinkingCourses = (isEnabled: boolean) =>
  useQuery({ ...getAccountLinkingCoursesOptions(), enabled: isEnabled })

/**
 * Fetches the course's enrolment lists live from Sisu once a course is picked; nothing is cached
 * past the dialog.
 */
export const useUnlinkedEnrolees = (courseId: string | null, isEnabled: boolean) =>
  useQuery({
    ...getAccountLinkingUnlinkedEnroleesOptions({ path: { course_id: courseId ?? "" } }),
    enabled: isEnabled && courseId !== null,
    staleTime: 0,
    gcTime: 0,
    refetchOnWindowFocus: false,
  })

/**
 * Fetches everyone on the course's or mooc.fi target's enrolment lists live from Sisu while the
 * dialog is open; nothing is cached past it.
 */
export const useCourseEnrolees = (courseOrTargetId: string, isEnabled: boolean) =>
  useQuery({
    ...getAccountLinkingCourseEnroleesOptions({
      path: { course_or_target_id: courseOrTargetId },
    }),
    enabled: isEnabled,
    staleTime: 0,
    gcTime: 0,
    refetchOnWindowFocus: false,
  })

export const useAccountLinkingStats = (windowDays: number) =>
  useQuery({
    ...getAccountLinkingStatsOptions({ query: { window_days: windowDays } }),
    ...polled(LIST_REFETCH_INTERVAL_MS),
  })

/** One page of every linking email; `status` is ignored when `address` is set. */
export const useAccountLinkingEmails = (
  query: NonNullable<ListAccountLinkingEmailsData["query"]>,
) =>
  useQuery({
    ...listAccountLinkingEmailsOptions({ query }),
    ...polled(LIST_REFETCH_INTERVAL_MS),
  })

export const useAdminVerifiedStudentNumbers = (
  query: NonNullable<ListVerifiedStudentNumbersForAdminData["query"]>,
) =>
  useQuery({
    ...listVerifiedStudentNumbersForAdminOptions({ query }),
    ...polled(LIST_REFETCH_INTERVAL_MS),
  })

export const useCreditRegistrationPhases = () =>
  useQuery({
    ...listCreditRegistrationPhasesOptions(),
    ...polled(PHASE_REFETCH_INTERVAL_MS),
  })

/** The Needs attention tab's sections. Each lists its oldest rows; every count covers all of them. */
export const useCreditRegistrationAttentionItems = (
  query: NonNullable<GetCreditRegistrationAttentionItemsData["query"]>,
) =>
  useQuery({
    ...getCreditRegistrationAttentionItemsOptions({ query }),
    ...polled(ATTENTION_REFETCH_INTERVAL_MS),
    // A filter change keeps the old rows up until the new ones arrive, instead of blanking the tab.
    placeholderData: keepPreviousData,
  })

/**
 * Refetches the views an action on registrations changes: Needs attention, the ledger and the
 * overview, plus one row's details when `registrationId` is given and the action log when
 * `shouldRefreshActionLog` is set.
 */
export const useInvalidateAttentionItems = ({
  registrationId,
  shouldRefreshActionLog = false,
}: { registrationId?: string; shouldRefreshActionLog?: boolean } = {}) => {
  const queryClient = useQueryClient()
  return () =>
    Promise.all([
      queryClient.invalidateQueries({ queryKey: getCreditRegistrationAttentionItemsQueryKey() }),
      queryClient.invalidateQueries({ queryKey: listCreditRegistrationsForAdminQueryKey() }),
      queryClient.invalidateQueries({ queryKey: getCreditRegistrationOverviewQueryKey() }),
      ...(registrationId
        ? [
            queryClient.invalidateQueries({
              queryKey: getCreditRegistrationForAdminQueryKey({
                path: { credit_registration_id: registrationId },
              }),
            }),
          ]
        : []),
      ...(shouldRefreshActionLog
        ? [
            queryClient.invalidateQueries({
              queryKey: listCreditRegistrationAdminActionsQueryKey(),
            }),
          ]
        : []),
    ])
}

const alertTotal = (
  overview: CreditRegistrationOverview,
  ids: readonly CreditRegistrationAlertId[],
): number =>
  overview.health.alerts
    .filter((alert) => ids.includes(alert.id))
    .reduce((sum, alert) => sum + alert.count, 0)

// Both counts are phase counts, so their sum is still a number of phases.
const SYSTEM_ALERT_IDS: readonly CreditRegistrationAlertId[] = [
  "phase_failing",
  "phase_heartbeat_stale",
]

const selectNeedsAttention = (overview: CreditRegistrationOverview) =>
  overview.needs_attention_count

const selectUnhealthyPhases = (overview: CreditRegistrationOverview) =>
  alertTotal(overview, SYSTEM_ALERT_IDS)

const useOverviewCount = (select: (overview: CreditRegistrationOverview) => number) =>
  useQuery({
    ...getCreditRegistrationOverviewOptions(),
    ...polled(OVERVIEW_REFETCH_INTERVAL_MS),
    select,
  })

/** Registrations the detectors say need a human. */
export const useCreditRegistrationAttentionCount = () => useOverviewCount(selectNeedsAttention)

/**
 * Course modules and mooc.fi courses whose current facts fail the configuration check.
 *
 * The same field the Courses page leads with, not the alert rule's count: a badge that disagrees
 * with the page it opens costs the reader more than it tells them.
 */
export const useCreditRegistrationMisconfiguredCourseCount = () =>
  useQuery({
    ...getCreditRegistrationStatsByCourseOptions(),
    ...polled(LIST_REFETCH_INTERVAL_MS),
    select: (stats: CreditRegistrationStatsByCourse) => stats.misconfigured_count,
  })

const BLOCKING_ALERT_IDS: readonly CreditRegistrationAlertId[] = [
  "phase_failing",
  "phase_heartbeat_stale",
  "pipeline_paused_globally",
  "roster_course_code_failing",
]

const selectHasBlockingAlert = (overview: CreditRegistrationOverview) =>
  alertTotal(overview, BLOCKING_ALERT_IDS) > 0

/**
 * Whether a processing phase is paused or late or a course code is failing: problems that hold up
 * many registrations, which the Needs attention count leaves out.
 */
export const useHasBlockingProblem = (): boolean => {
  const hasBlockingAlert = useQuery({
    ...getCreditRegistrationOverviewOptions(),
    ...polled(OVERVIEW_REFETCH_INTERVAL_MS),
    select: selectHasBlockingAlert,
  }).data
  const hasPausedPhase = useCreditRegistrationPhases().data?.phases.some(
    (phase) => phase.paused_at !== null && phase.paused_at !== undefined,
  )
  return Boolean(hasBlockingAlert || hasPausedPhase)
}

/** Pipeline phases that are failing or overdue. */
export const useCreditRegistrationUnhealthyPhaseCount = () =>
  useOverviewCount(selectUnhealthyPhases)

const ROSTER_ALERT_IDS: readonly CreditRegistrationAlertId[] = ["roster_course_code_failing"]

const selectFailingRosterCodes = (overview: CreditRegistrationOverview) =>
  alertTotal(overview, ROSTER_ALERT_IDS)

/** Course codes whose roster listing is backing off after repeated failures. */
export const useCreditRegistrationFailingRosterCodeCount = () =>
  useOverviewCount(selectFailingRosterCodes)

export const useCreditRegistrationErrorsByCode = (windowSecs: number) =>
  useQuery({
    ...getCreditRegistrationErrorsByCodeOptions({ query: { window_secs: windowSecs } }),
    ...polled(ATTENTION_REFETCH_INTERVAL_MS),
  })

/** A once-a-day series, so there is nothing to gain from polling it briskly. */
export const useCreditRegistrationPipelineHistory = (days: number) =>
  useQuery({
    ...getCreditRegistrationPipelineHistoryOptions({ query: { days } }),
    ...polled(HISTORY_REFETCH_INTERVAL_MS),
  })

export const useCreditRegistrationAdminActions = (
  query: NonNullable<ListCreditRegistrationAdminActionsData["query"]>,
) =>
  useQuery({
    ...listCreditRegistrationAdminActionsOptions({ query }),
    ...polled(LIST_REFETCH_INTERVAL_MS),
  })

/** Heavier queries over absences rather than rows, and slow-moving with it. */
export const useCreditRegistrationReconciliation = () =>
  useQuery({
    ...getCreditRegistrationReconciliationOptions(),
    ...polled(RECONCILIATION_REFETCH_INTERVAL_MS),
  })

/** Materializing creates ledger rows, so the counts the reconciliation panel sits under move too. */
export const useInvalidateAfterMaterialize = () => {
  const queryClient = useQueryClient()
  return () =>
    Promise.all([
      queryClient.invalidateQueries({ queryKey: getCreditRegistrationReconciliationQueryKey() }),
      queryClient.invalidateQueries({ queryKey: getCreditRegistrationOverviewQueryKey() }),
      queryClient.invalidateQueries({ queryKey: listCreditRegistrationsForAdminQueryKey() }),
    ])
}

/** The pacing dashboard: lateness, cost, population and findings for the chosen window. */
export const useCreditRegistrationEnrolmentChecks = (windowSecs: number) =>
  useQuery({
    ...getCreditRegistrationEnrolmentChecksOptions({ query: { window_secs: windowSecs } }),
    ...polled(LIST_REFETCH_INTERVAL_MS),
  })

/** One course's or mooc.fi target's name and course codes, loaded once: they change only on edits. */
export const useCreditRegistrationCourseSummary = (courseOrTargetId: string) =>
  useQuery({
    ...getCreditRegistrationCourseSummaryOptions({
      path: { course_or_target_id: courseOrTargetId },
    }),
    staleTime: Infinity,
  })

export const useCreditRegistrationCourseStats = () =>
  useQuery({
    ...getCreditRegistrationStatsByCourseOptions(),
    ...polled(LIST_REFETCH_INTERVAL_MS),
  })

export const useInvalidateCourseStats = () => {
  const queryClient = useQueryClient()
  return () =>
    queryClient.invalidateQueries({ queryKey: getCreditRegistrationStatsByCourseQueryKey() })
}

/** Both the unlink and manual-link mutations recompute linking preconditions, so they invalidate the same surfaces. */
export const useInvalidateAfterLinkingChange = () => {
  const queryClient = useQueryClient()
  return () => {
    const detailsQueryId = getCreditRegistrationForAdminQueryKey({
      path: { credit_registration_id: "" },
    })[0]._id
    return Promise.all([
      queryClient.invalidateQueries({ queryKey: listVerifiedStudentNumbersForAdminQueryKey() }),
      queryClient.invalidateQueries({ queryKey: getAccountLinkingStatsQueryKey() }),
      queryClient.invalidateQueries({ queryKey: listCreditRegistrationsForAdminQueryKey() }),
      queryClient.invalidateQueries({ queryKey: getCreditRegistrationOverviewQueryKey() }),
      queryClient.invalidateQueries({ queryKey: [STUDENT_NUMBERS_QUERY_KEY] }),
      queryClient.invalidateQueries({ queryKey: [REGISTRATIONS_BY_USER_IDS_QUERY_KEY] }),
      // A linking change concerns a person, not one registration, so any open detail page refreshes.
      queryClient.invalidateQueries({
        predicate: ({ queryKey }) => isRecord(queryKey[0]) && queryKey[0]._id === detailsQueryId,
      }),
    ])
  }
}
