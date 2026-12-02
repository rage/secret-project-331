"use client"

import type { QueryClient } from "@tanstack/react-query"
import { useQuery } from "@tanstack/react-query"
import { useContext } from "react"

import { getCourseMaterialUserCourseProgressOptions } from "@/generated/course-material-api/@tanstack/react-query.generated"
import type {
  ChapterProgress,
  CourseMaterialCourse,
  UserCourseProgress,
} from "@/generated/course-material-api/types.generated"
import LoginStateContext from "@/shared-module/common/contexts/LoginStateContext"
import { optionalGeneratedQueryOptions } from "@/utils/optionalGeneratedQueryOptions"

/** Whether the course opens each chapter by the student's points in the one before it. */
export const opensChaptersByPoints = (
  course:
    | Pick<CourseMaterialCourse, "chapter_locking_enabled" | "chapter_unlock_rule">
    | null
    | undefined,
): boolean =>
  course?.chapter_locking_enabled === true && course.chapter_unlock_rule === "points_in_previous"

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
          isPerChapterModule: module.requirement_scope === "per_chapter",
          completionMethod: module.completion_method,
        },
      ]),
    ),
  )

/**
 * The first chapter that `gatingChapterId` opens. Only chapters with exercises have a standing, so
 * `null` can also mean the opened chapter has none.
 */
export const chapterOpenedBy = (
  standings: ReadonlyMap<string, ChapterStanding>,
  gatingChapterId: string,
): ChapterProgress | null =>
  [...standings.values()]
    .map(({ chapter }) => chapter)
    .filter((chapter) => chapter.opens_after_chapter_id === gatingChapterId)
    .toSorted((a, b) => a.chapter_number - b.chapter_number)[0] ?? null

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
  "getCourseMaterialUserChapterLocks",
])

/**
 * Refetches what a graded answer can change: points, chapter requirements, and which chapters
 * are open, since opening by points happens on the server as answers are graded.
 */
export const invalidateChapterStandings = (queryClient: QueryClient) =>
  queryClient.invalidateQueries({
    predicate: (query) => {
      const key: unknown = query.queryKey[0]
      return (
        typeof key === "object" &&
        key !== null &&
        "_id" in key &&
        typeof key._id === "string" &&
        STANDING_QUERY_IDS.has(key._id)
      )
    },
  })
