import { useQueries, useQuery } from "@tanstack/react-query"

import {
  getCourseSisuSetupProblemsOptions,
  getSisuCatalogChecksOptions,
  getSisuCatalogSystemOptions,
  getSisuCodeDocumentsOptions,
  getSisuCodeSetupOptions,
} from "@/generated/api/@tanstack/react-query.generated"

// The background worker refreshes the stored results at most daily, so a view never needs to poll.
const STORED_RESULT_STALE_MS = 5 * 60_000

/** Every check with its spec. Fixed per build of the backend. */
export const useSisuCatalogChecks = () =>
  useQuery({ ...getSisuCatalogChecksOptions(), staleTime: Infinity })

/** One course code's stored Sisu setup. */
export const useSisuCodeSetup = (courseCode: string, isEnabled = true) =>
  useQuery({
    ...getSisuCodeSetupOptions({ path: { course_code: courseCode } }),
    enabled: isEnabled,
    staleTime: STORED_RESULT_STALE_MS,
  })

/** Several course codes' stored Sisu setups, one query each, in the order of `courseCodes`. */
export const useSisuCodeSetups = (courseCodes: readonly string[]) =>
  useQueries({
    queries: courseCodes.map((courseCode) => ({
      ...getSisuCodeSetupOptions({ path: { course_code: courseCode } }),
      staleTime: STORED_RESULT_STALE_MS,
    })),
  })

/** The stored documents behind a code's last check; loaded only once asked for. */
export const useSisuCodeDocuments = (courseCode: string, isEnabled: boolean) =>
  useQuery({
    ...getSisuCodeDocumentsOptions({ path: { course_code: courseCode } }),
    enabled: isEnabled,
    staleTime: STORED_RESULT_STALE_MS,
  })

/** Call counts over `days` Helsinki days and how the codes' last checks went. */
export const useSisuCatalogSystem = (days: number) =>
  useQuery({
    ...getSisuCatalogSystemOptions({ query: { days } }),
    staleTime: STORED_RESULT_STALE_MS,
  })

/**
 * A course's confirmed Sisu setup problems per module; empty unless the user administrates credit
 * registrations.
 */
export const useCourseSisuSetupProblems = (courseId: string) =>
  useQuery({
    ...getCourseSisuSetupProblemsOptions({ path: { course_id: courseId } }),
    staleTime: STORED_RESULT_STALE_MS,
  })
