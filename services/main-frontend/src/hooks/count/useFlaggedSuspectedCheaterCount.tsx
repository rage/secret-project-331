"use client"

import { useQuery } from "@tanstack/react-query"

import { getCourseFlaggedSuspectedCheatersCountOptions } from "@/generated/api/@tanstack/react-query.generated"
import useAuthorizeMultiple from "@/shared-module/common/hooks/useAuthorizeMultiple"

/**
 * Whether this user may review the course's suspected cheaters. Assistants may not, as they are
 * often other students on the course.
 */
export const useCanReviewSuspectedCheaters = (courseId: string): boolean =>
  useAuthorizeMultiple([
    {
      action: { type: "review_integrity" },
      resource: { type: "course", id: courseId },
    },
  ]).data?.[0] === true

/** Pass `enabled: false` for a user without {@link useCanReviewSuspectedCheaters}, who would get a 403. */
const createFlaggedSuspectedCheaterCountHook = (courseId: string, enabled: boolean) => {
  const useFlaggedSuspectedCheaterCount = () => {
    return useQuery({
      ...getCourseFlaggedSuspectedCheatersCountOptions({
        path: {
          course_id: courseId,
        },
      }),
      enabled,
    })
  }
  return useFlaggedSuspectedCheaterCount
}

export default createFlaggedSuspectedCheaterCountHook
