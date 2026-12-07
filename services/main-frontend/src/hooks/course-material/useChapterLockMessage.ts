"use client"

import { useAtomValue } from "jotai"
import { useMemo } from "react"
import { useTranslation } from "react-i18next"

import {
  describeChapterOpening,
  describeGatingPendingReviews,
} from "@/components/course-progress/chapterOpeningText"
import { CHAPTER_AVAILABILITY } from "@/components/course-progress/chapterRowText"
import { courseMaterialAtom } from "@/state/course-material"

import { useChapterAvailability } from "./useChapterAvailability"
import { chapterStandingsById, gatingChapterOf, useOwnCourseProgress } from "./useOwnCourseProgress"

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
  const isLockingEnabled = course?.chapter_locking_enabled === true
  const { lockAvailabilityOf } = useChapterAvailability(courseId, isLockingEnabled)
  const opensByPoints = course?.chapters_open_by_points === true
  const getUserCourseProgress = useOwnCourseProgress(
    courseMaterialState.instance?.id,
    opensByPoints,
  )
  const standings = useMemo(
    () => chapterStandingsById(getUserCourseProgress.data),
    [getUserCourseProgress.data],
  )

  if (!isLockingEnabled) {
    return null
  }
  const availability = lockAvailabilityOf(chapterId)
  if (availability === CHAPTER_AVAILABILITY.CLOSED) {
    return { reason: "closed_by_teacher", text: t("chapter-closed-by-teacher") }
  }
  if (availability !== CHAPTER_AVAILABILITY.NOT_OPEN) {
    return null
  }
  if (!opensByPoints) {
    return { reason: "not_open", text: t("chapter-locked-complete-previous") }
  }
  const gating = gatingChapterOf(standings, chapterId)
  if (!gating) {
    return { reason: "not_open", text: t("chapter-not-open-yet-get-points") }
  }
  return {
    reason: "not_open",
    text: [
      describeChapterOpening(gating, t, i18n.language),
      ...describeGatingPendingReviews(gating, t, "chapter-pending-reviews"),
    ].join(" "),
  }
}
