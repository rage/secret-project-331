"use client"

import { useMemo } from "react"

import {
  CHAPTER_AVAILABILITY,
  type ChapterAvailability,
} from "@/components/course-progress/chapterRowText"

import { chapterAvailabilityById, useUserChapterLocks } from "./useUserChapterLocks"

/** What the student's chapter locks say about each chapter, before opening times. */
export interface ChapterLockResolver {
  /** True while the locks load, when no one can say whether a chapter is open. */
  isPending: boolean
  lockAvailabilityOf: (chapterId: string) => ChapterAvailability
  /** Whether another chapter's points have to open this one. */
  isGatedByPoints: (chapterId: string) => boolean
}

/**
 * The student's chapter locks as a resolver. A chapter missing from the locks is not open once they
 * have loaded with locking enabled, and open otherwise. `locksQuery` is for surfacing errors.
 */
export const useChapterAvailability = (
  courseId: string | null | undefined,
  isLockingEnabled: boolean,
): ChapterLockResolver & { locksQuery: ReturnType<typeof useUserChapterLocks> } => {
  const locksQuery = useUserChapterLocks(isLockingEnabled ? courseId : null)
  const locks = locksQuery.data
  const isPending = isLockingEnabled && locksQuery.isPending
  const resolver = useMemo((): ChapterLockResolver => {
    const byChapterId = chapterAvailabilityById(locks)
    const missing =
      isLockingEnabled && locks ? CHAPTER_AVAILABILITY.NOT_OPEN : CHAPTER_AVAILABILITY.OPEN
    return {
      isPending,
      lockAvailabilityOf: (chapterId) => byChapterId.get(chapterId) ?? missing,
      isGatedByPoints: (chapterId) => byChapterId.get(chapterId) === CHAPTER_AVAILABILITY.NOT_OPEN,
    }
  }, [locks, isPending, isLockingEnabled])
  return { ...resolver, locksQuery }
}
