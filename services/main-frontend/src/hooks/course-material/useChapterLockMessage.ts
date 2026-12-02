"use client"

import { useAtomValue } from "jotai"
import { useTranslation } from "react-i18next"

import { describeChapterOpening } from "@/components/course-progress/chapterOpeningText"
import { courseMaterialAtom } from "@/state/course-material"

import { useUserChapterLocks } from "./useUserChapterLocks"
import { chapterStandingsById, useUserCourseProgress } from "./useUserCourseProgress"

/** Why the student can't answer in a chapter, worded for how the course opens chapters. */
export interface ChapterLockMessage {
  reason: "closed_by_teacher" | "not_open"
  text: string
}

/**
 * The message for a chapter the student can't answer in yet, or one a teacher has closed; `null`
 * when the chapter is open, or done and locked by the student.
 */
export const useChapterLockMessage = (chapterId: string): ChapterLockMessage | null => {
  const { t, i18n } = useTranslation()
  const courseMaterialState = useAtomValue(courseMaterialAtom)
  const course = courseMaterialState.course
  const courseId = courseMaterialState.status === "ready" ? (course?.id ?? null) : null
  const getUserLocks = useUserChapterLocks(courseId)
  const getUserCourseProgress = useUserCourseProgress(courseMaterialState.instance?.id)

  if (!course?.chapter_locking_enabled) {
    return null
  }
  const lockStatus = getUserLocks.data?.find((status) => status.chapter_id === chapterId)
  if (lockStatus?.status === "completed_and_locked" && lockStatus.locked_by_teacher) {
    return { reason: "closed_by_teacher", text: t("chapter-closed-by-teacher") }
  }
  if (lockStatus?.status !== "not_unlocked_yet") {
    return null
  }
  if (course.chapter_unlock_rule !== "points_in_previous") {
    return { reason: "not_open", text: t("chapter-locked-complete-previous") }
  }
  const standings = chapterStandingsById(getUserCourseProgress.data)
  const gatingId = standings.get(chapterId)?.chapter.opens_after_chapter_id ?? null
  const gating = gatingId === null ? undefined : standings.get(gatingId)?.chapter
  if (!gating || (gating.unlock_points_required ?? null) === null) {
    return { reason: "not_open", text: t("chapter-not-open-yet-get-points") }
  }
  const pendingReviews =
    gating.pending_review_count > 0
      ? [t("chapter-pending-reviews", { count: gating.pending_review_count })]
      : []
  return {
    reason: "not_open",
    text: [describeChapterOpening(gating, t, i18n.language), ...pendingReviews].join(" "),
  }
}
