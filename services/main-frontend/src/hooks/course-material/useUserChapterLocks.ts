"use client"

import type { QueryClient } from "@tanstack/react-query"
import { useQuery } from "@tanstack/react-query"
import { useContext } from "react"

import {
  CHAPTER_AVAILABILITY,
  type ChapterAvailability,
} from "@/components/course-progress/chapterRowText"
import {
  getCourseMaterialUserChapterLocksOptions,
  getCourseMaterialUserChapterLocksQueryKey,
} from "@/generated/course-material-api/@tanstack/react-query.generated"
import type { UserChapterLockingStatus } from "@/generated/course-material-api/types.generated"
import LoginStateContext from "@/shared-module/common/contexts/LoginStateContext"
import { optionalGeneratedQueryOptions } from "@/utils/optionalGeneratedQueryOptions"

/**
 * Hook to fetch user chapter locking statuses for a course.
 * Returns the locking statuses for all chapters in the course for the current user.
 * @param courseId - The course ID to fetch chapter locks for. If null/undefined, or the visitor is not signed in, the query is disabled.
 * @returns React Query result containing the user's chapter locking statuses.
 */
export const useUserChapterLocks = (courseId: string | null | undefined) => {
  const loginStateContext = useContext(LoginStateContext)
  return useQuery(
    optionalGeneratedQueryOptions({
      value: courseId,
      enabled: loginStateContext.signedIn === true,
      isReady: (id): id is string => Boolean(id),
      build: (id) =>
        getCourseMaterialUserChapterLocksOptions({
          path: {
            course_id: id,
          },
        }),
    }),
  )
}

/** Whether a teacher closed the chapter for the student, whether or not it had opened. */
export const isClosedByTeacher = (status: UserChapterLockingStatus | undefined): boolean =>
  status !== undefined && status.status !== "unlocked" && status.locked_by_teacher

const availabilityOf = (status: UserChapterLockingStatus): ChapterAvailability => {
  if (isClosedByTeacher(status)) {
    return CHAPTER_AVAILABILITY.CLOSED
  }
  if (status.status === "completed_and_locked") {
    return CHAPTER_AVAILABILITY.LOCKED
  }
  if (status.status === "not_unlocked_yet") {
    return CHAPTER_AVAILABILITY.NOT_OPEN
  }
  return CHAPTER_AVAILABILITY.OPEN
}

/** Each chapter's availability to the student by chapter id. */
export const chapterAvailabilityById = (
  statuses: readonly UserChapterLockingStatus[] | undefined,
): Map<string, ChapterAvailability> =>
  new Map((statuses ?? []).map((status) => [status.chapter_id, availabilityOf(status)]))

/**
 * Refetches user chapter locking statuses for a course.
 * This function can be called after operations that might change chapter locking statuses,
 * such as enrolling in a course instance.
 * @param queryClient - The React Query client instance.
 * @param courseId - The course ID to refetch chapter locks for. If null/undefined, no refetch occurs.
 */
export const refetchUserChapterLocks = async (
  queryClient: QueryClient,
  courseId: string | null | undefined,
) => {
  if (!courseId) {
    return
  }
  await queryClient.refetchQueries({
    queryKey: getCourseMaterialUserChapterLocksQueryKey({
      path: {
        course_id: courseId,
      },
    }),
  })
}
