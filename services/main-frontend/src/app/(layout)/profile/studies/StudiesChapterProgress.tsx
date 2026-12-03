"use client"

import { css } from "@emotion/css"
import React from "react"
import { useTranslation } from "react-i18next"

import ChapterProgressRows from "@/components/course-material/ContentRenderer/moocfi/CourseProgressBlock/ChapterProgressRows"
import {
  CHAPTER_AVAILABILITY,
  type ChapterAvailability,
} from "@/components/course-progress/chapterRowText"
import { CREDIT_REGISTRATION_NS } from "@/components/credit-registration/constants"
import type { CreditRegistrationTFunction } from "@/components/credit-registration/constants"
import { noteCss } from "@/components/credit-registration/styles"
import type { MyStudiesCourse, MyStudiesCourseModule } from "@/generated/api/types.generated"
import {
  chapterAvailabilityById,
  useUserChapterLocks,
} from "@/hooks/course-material/useUserChapterLocks"
import {
  chapterStandingsById,
  useUserCourseProgress,
} from "@/hooks/course-material/useUserCourseProgress"
import { formatPercent } from "@/utils/percent"

const NO_AVAILABILITY: ReadonlyMap<string, ChapterAvailability> = new Map()

const progressCss = css`
  display: grid;
  gap: var(--space-3);
`

/** The module's per-chapter requirement as one sentence, for the foot of the rows. */
const requirementsLine = (
  t: CreditRegistrationTFunction,
  module: MyStudiesCourseModule,
  language: string,
): string | null => {
  const pointsPercentage = module.per_chapter?.points_percentage ?? null
  const exercisesPercentage = module.per_chapter?.exercises_attempted_percentage ?? null
  const isExam = module.completion_method === "by_exam"
  const points = pointsPercentage === null ? null : formatPercent(pointsPercentage, language)
  const exercises =
    exercisesPercentage === null ? null : formatPercent(exercisesPercentage, language)
  if (points !== null && exercises !== null) {
    return isExam
      ? t("chapter-requirements-line-both-exam", { points, exercises })
      : t("chapter-requirements-line-both", { points, exercises })
  }
  if (points !== null) {
    return isExam
      ? t("chapter-requirements-line-points-exam", { points })
      : t("chapter-requirements-line-points", { points })
  }
  if (exercises !== null) {
    return isExam
      ? t("chapter-requirements-line-exercises-exam", { exercises })
      : t("chapter-requirements-line-exercises", { exercises })
  }
  return null
}

/**
 * A per-chapter module's chapters on a My Studies card: the course progress block's rows in their
 * compact size, then the requirements in one line. Shows `fallback` until the course material's
 * progress has loaded, or if it can't be.
 */
const StudiesChapterProgress: React.FC<{
  course: MyStudiesCourse
  module: MyStudiesCourseModule
  fallback: React.ReactNode
}> = ({ course, module, fallback }) => {
  const { t, i18n } = useTranslation(CREDIT_REGISTRATION_NS)
  const progressQuery = useUserCourseProgress(course.current_course_instance_id)
  const locksQuery = useUserChapterLocks(course.chapter_locking_enabled ? course.course_id : null)

  const courseModuleProgress = progressQuery.data?.find(
    (candidate) => candidate.course_module_id === module.course_module_id,
  )
  if (!courseModuleProgress || (course.chapter_locking_enabled && !locksQuery.data)) {
    return fallback
  }

  const line = requirementsLine(t, module, i18n.language)
  return (
    <div className={progressCss}>
      <ChapterProgressRows
        courseModuleProgress={courseModuleProgress}
        availabilityByChapterId={
          course.chapter_locking_enabled
            ? chapterAvailabilityById(locksQuery.data)
            : NO_AVAILABILITY
        }
        missingAvailability={
          course.chapter_locking_enabled ? CHAPTER_AVAILABILITY.NOT_OPEN : CHAPTER_AVAILABILITY.OPEN
        }
        standings={chapterStandingsById(progressQuery.data)}
        isCompact
      />
      {line !== null && <p className={noteCss}>{line}</p>}
    </div>
  )
}

export default StudiesChapterProgress
