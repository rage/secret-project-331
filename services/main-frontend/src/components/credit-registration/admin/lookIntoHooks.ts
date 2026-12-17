import type { QueryFunction } from "@tanstack/react-query"
import { keepPreviousData, useQuery } from "@tanstack/react-query"

import {
  adminSearchAccountsForLookIntoQueryKey,
  getCreditRegistrationEarlierEntriesOptions,
  getCreditRegistrationEarlierReasonsOptions,
} from "@/generated/api/@tanstack/react-query.generated"
import {
  adminCheckSamePersonForLookInto,
  adminLookIntoCreditRegistration,
  adminSearchAccountsForLookInto,
  listAccountLinkingEmailHistory,
} from "@/generated/api/sdk.generated"
import type {
  AdminLookIntoOutcome,
  AdminStudentNumberChoice,
  CreditRegistrationAdminAction,
  EarlierEntrySource,
} from "@/generated/api/types.generated"

import { previewKeyOf } from "./lookIntoFlow"

// Both read Sisu live; a result is only good while the dialog that asked for it is open.
const LIVE_LOOKUP = { staleTime: 0, gcTime: 0, refetchOnWindowFocus: false, retry: false } as const

/** Where an earlier-entries picker draws from: audit reasons of one action, or other free text. */
export type EarlierEntriesSource =
  | { auditAction: CreditRegistrationAdminAction }
  | { entrySource: EarlierEntrySource }

/** Earlier verdict messages to students. */
export const EARLIER_MESSAGES: EarlierEntriesSource = { entrySource: "verdict_messages" }
/** Earlier wrong courses written in verdicts. */
export const EARLIER_WRONG_COURSES: EarlierEntriesSource = { entrySource: "wrong_courses" }

/** Text written before for `source`, most recently used first, to pick from instead of retyping. */
export const useEarlierEntries = (source: EarlierEntriesSource) => {
  const options =
    "auditAction" in source
      ? getCreditRegistrationEarlierReasonsOptions({ query: { action: source.auditAction } })
      : getCreditRegistrationEarlierEntriesOptions({ query: { source: source.entrySource } })
  // The two endpoints answer alike; only their generated key types differ.
  return useQuery({
    queryKey: options.queryKey as readonly unknown[],
    queryFn: options.queryFn as QueryFunction<string[]>,
  })
}

/**
 * Accounts matching a student number, an email address or a name, with the query they answer; idle
 * while `query` is empty. A new search keeps the last results up while it runs, and their own
 * query names them meanwhile.
 */
export const useLookIntoAccountSearch = (registrationId: string, query: string) =>
  useQuery({
    queryKey: adminSearchAccountsForLookIntoQueryKey({
      path: { credit_registration_id: registrationId },
      query: { query },
    }),
    queryFn: async ({ signal }) => ({
      query,
      results: await adminSearchAccountsForLookInto({
        path: { credit_registration_id: registrationId },
        query: { query },
        signal,
        throwOnError: true,
      }),
    }),
    enabled: query !== "",
    placeholderData: keepPreviousData,
    ...LIVE_LOOKUP,
  })

/** Who holds `choice`'s number and whether they are the registration's student; idle without one. */
export const useSamePersonCheck = (
  registrationId: string,
  choice: AdminStudentNumberChoice | null,
) =>
  useQuery({
    queryKey: ["credit-registration-look-into-same-person", registrationId, choice],
    queryFn: () =>
      adminCheckSamePersonForLookInto({
        path: { credit_registration_id: registrationId },
        body: { student_number: choice as AdminStudentNumberChoice },
      }),
    enabled: choice !== null,
    ...LIVE_LOOKUP,
  })

/** What `outcome` would do and send, from a dry run; idle while `outcome` is `null`. */
export const useLookIntoPreview = (registrationId: string, outcome: AdminLookIntoOutcome | null) =>
  useQuery({
    // oxlint-disable-next-line @tanstack/query/exhaustive-deps -- typing free text must not refetch
    queryKey: [
      "credit-registration-look-into-preview",
      registrationId,
      outcome && previewKeyOf(outcome),
    ],
    queryFn: () =>
      adminLookIntoCreditRegistration({
        path: { credit_registration_id: registrationId },
        body: { outcome: outcome as AdminLookIntoOutcome, dry_run: true },
      }),
    enabled: outcome !== null,
    ...LIVE_LOOKUP,
  })

export const LINKING_EMAIL_HISTORY_KEY = "credit-registration-linking-email-history"

/** Whose history to list: one address, or one student number whose address is not known yet. */
export type LinkingEmailHistoryKey = { address: string } | { studentNumber: string }

/** Linking emails sent to an address or about a student number, newest first. */
export const useLinkingEmailHistory = (of: LinkingEmailHistoryKey) =>
  useQuery({
    queryKey: [LINKING_EMAIL_HISTORY_KEY, of],
    queryFn: ({ signal }) =>
      listAccountLinkingEmailHistory({
        body: "address" in of ? { address: of.address } : { student_number: of.studentNumber },
        signal,
        throwOnError: true,
      }),
    ...LIVE_LOOKUP,
  })
