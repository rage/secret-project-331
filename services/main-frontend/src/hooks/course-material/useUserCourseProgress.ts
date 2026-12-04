"use client"

import type { QueryClient } from "@tanstack/react-query"
import { useQuery } from "@tanstack/react-query"
import { useContext } from "react"

import { getCourseMaterialUserCourseProgressOptions } from "@/generated/course-material-api/@tanstack/react-query.generated"
import type {
  ChapterProgress,
  UserCourseProgress,
} from "@/generated/course-material-api/types.generated"
import LoginStateContext from "@/shared-module/common/contexts/LoginStateContext"
import { generatedQueryId } from "@/utils/generatedQueryId"
import { optionalGeneratedQueryOptions } from "@/utils/optionalGeneratedQueryOptions"

/**
 * The signed-in student's progress in every module of a course instance, with each chapter's
 * standing and requirements. Shared by every block on the page, so one request serves them all.
 * `isNeeded: false` skips the request for callers that only need it in some courses.
 */
export const useUserCourseProgress = (
  courseInstanceId: string | null | undefined,
  isNeeded = true,
) => {
  const loginStateContext = useContext(LoginStateContext)
  return useQuery(
    optionalGeneratedQueryOptions({
      value: courseInstanceId,
      enabled: isNeeded && loginStateContext.signedIn === true,
      isReady: (id): id is string => Boolean(id),
      build: (id) =>
        getCourseMaterialUserCourseProgressOptions({ path: { course_instance_id: id } }),
    }),
  )
}

/** A chapter's standing together with how its module counts requirements. */
export interface ChapterStanding {
  chapter: ChapterProgress
  isPerChapterModule: boolean
  completionMethod: UserCourseProgress["completion_method"]
}

/** Every chapter with exercises by id. */
export const chapterStandingsById = (
  modules: readonly UserCourseProgress[] | undefined,
): Map<string, ChapterStanding> =>
  new Map(
    (modules ?? []).flatMap((module) =>
      module.chapters.map((chapter) => [
        chapter.chapter_id,
        {
          chapter,
          isPerChapterModule: (module.per_chapter ?? null) !== null,
          completionMethod: module.completion_method,
        },
      ]),
    ),
  )

/**
 * The chapter whose points requirement keeps `chapterId` closed; `null` when no requirement does,
 * or the chapter has no exercises and so no standing.
 */
export const gatingChapterOf = (
  standings: ReadonlyMap<string, ChapterStanding>,
  chapterId: string,
): ChapterProgress | null => {
  const gatingId = standings.get(chapterId)?.chapter.opens_after_chapter_id ?? null
  const gating = gatingId === null ? undefined : standings.get(gatingId)?.chapter
  return gating && (gating.unlock_points_required ?? null) !== null ? gating : null
}

const STANDING_QUERY_IDS: ReadonlySet<string> = new Set([
  "getCourseMaterialUserCourseProgress",
  "getCourseMaterialChapterProgress",
  "getCourseMaterialChapterLockPreview",
])

const CHAPTER_LOCKS_QUERY_ID = "getCourseMaterialUserChapterLocks"

/**
 * Refetches what a graded answer can change: points, chapter requirements and, when the course
 * opens chapters by points, which chapters are open.
 */
export const invalidateChapterStandings = (queryClient: QueryClient, opensByPoints: boolean) =>
  queryClient.invalidateQueries({
    predicate: (query) => {
      const id = generatedQueryId(query)
      return (
        typeof id === "string" &&
        (STANDING_QUERY_IDS.has(id) || (opensByPoints && id === CHAPTER_LOCKS_QUERY_ID))
      )
    },
  })
