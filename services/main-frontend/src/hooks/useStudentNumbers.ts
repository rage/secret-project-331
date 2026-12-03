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

/** Module scope keeps the reference stable, so `select` runs only when the data changes. */
const byUserId = (links: UserStudentNumber[]): Map<string, UserStudentNumber> =>
  new Map(links.map((link) => [link.user_id, link]))

/** Whether the viewer holds the global permission to see student numbers. False while loading. */
export const useCanSeeStudentNumbers = (): boolean =>
  useAuthorizeMultiple(VIEW_STUDENT_NUMBERS).data?.[0] === true

/**
 * The live verified student numbers of the given accounts, keyed by user id; an account without one
 * is absent from the map.
 *
 * Null while loading, and for a viewer without the global permission to see student numbers, who
 * must be shown nothing about them.
 */
const useStudentNumbers = (userIds: string[]): Map<string, UserStudentNumber> | null => {
  const canSeeStudentNumbers = useCanSeeStudentNumbers()
  // Sorted so the same accounts in another order hit the same cache entry.
  const sortedUserIds = [...new Set(userIds)].toSorted()

  const query = useQuery({
    queryKey: ["user-student-numbers", sortedUserIds],
    queryFn: ({ signal }) => getUserStudentNumbers({ body: { user_ids: sortedUserIds }, signal }),
    enabled: canSeeStudentNumbers && sortedUserIds.length > 0,
    select: byUserId,
  })

  return canSeeStudentNumbers ? (query.data ?? null) : null
}

export default useStudentNumbers
