import { useQuery } from "@tanstack/react-query"

import { getUserStudentNumbers } from "@/generated/api/sdk.generated"
import type { UserStudentNumber } from "@/generated/api/types.generated"
import type { ActionOnResource } from "@/shared-module/common/authApiTypes"
import useAuthorizeMultiple from "@/shared-module/common/hooks/useAuthorizeMultiple"

const VIEW_STUDENT_NUMBERS: ActionOnResource[] = [
  {
    action: { type: "view_and_manage_credit_registrations" },
    resource: { type: "global_permissions" },
  },
]

/** Every student number lookup's query key starts with this. */
export const STUDENT_NUMBERS_QUERY_KEY = "user-student-numbers"

/** Module scope keeps the reference stable, so `select` runs only when the data changes. */
const byUserId = (links: UserStudentNumber[]): Map<string, UserStudentNumber> =>
  new Map(links.map((link) => [link.user_id, link]))

/** Whether the viewer holds the global permission to see student numbers. False while loading. */
export const useCanSeeStudentNumbers = (): boolean =>
  useAuthorizeMultiple(VIEW_STUDENT_NUMBERS).data?.[0] === true

/** What `useStudentNumbers` knows about the accounts' student numbers. */
export interface StudentNumbersLookup {
  /**
   * The live verified student numbers keyed by user id; an account without one is absent. Null while
   * loading, after a failure, and for a viewer without the global permission to see student numbers,
   * who must be shown nothing about them.
   */
  studentNumbers: Map<string, UserStudentNumber> | null
  /** The lookup failed, so an account missing from the map may still have a number. */
  hasFailed: boolean
  retry: () => void
}

/** The live verified student numbers of the given accounts. */
const useStudentNumbers = (userIds: string[]): StudentNumbersLookup => {
  const canSeeStudentNumbers = useCanSeeStudentNumbers()
  // Sorted so the same accounts in another order hit the same cache entry.
  const sortedUserIds = [...new Set(userIds)].toSorted()

  const query = useQuery({
    queryKey: [STUDENT_NUMBERS_QUERY_KEY, sortedUserIds],
    queryFn: ({ signal }) => getUserStudentNumbers({ body: { user_ids: sortedUserIds }, signal }),
    enabled: canSeeStudentNumbers && sortedUserIds.length > 0,
    select: byUserId,
  })

  return {
    studentNumbers: canSeeStudentNumbers ? (query.data ?? null) : null,
    hasFailed: canSeeStudentNumbers && query.isError,
    retry: () => void query.refetch(),
  }
}

export default useStudentNumbers
