"use client"

import { css } from "@emotion/css"
import { useAtomValue } from "jotai"
import React from "react"
import { useTranslation } from "react-i18next"

import { useChapterLockMessage } from "@/hooks/course-material/useChapterLockMessage"
import {
  chapterStandingsById,
  useUserCourseProgress,
} from "@/hooks/course-material/useUserCourseProgress"
import { baseTheme, primaryFont } from "@/shared-module/common/styles"
import { courseMaterialAtom } from "@/state/course-material"

const textCss = css`
  margin: 0;
  font-family: ${primaryFont};
  font-size: 0.9375rem;
  line-height: 1.6;
  color: ${baseTheme.colors.gray[700]};
`

/**
 * Stands in for the lock button when chapters open by points: why this chapter is closed, or the
 * answers still waiting for review that keep the next chapter closed.
 */
const ChapterOpeningStatus: React.FC<{ chapterId: string }> = ({ chapterId }) => {
  const { t } = useTranslation()
  const courseMaterialState = useAtomValue(courseMaterialAtom)
  const getUserCourseProgress = useUserCourseProgress(courseMaterialState.instance?.id)
  const lockMessage = useChapterLockMessage(chapterId)

  if (lockMessage) {
    return (
      <div
        className={css`
          margin: 2rem 0;
          padding: 1.5rem;
          border: 1px solid ${baseTheme.colors.gray[300]};
          border-radius: 8px;
          background: ${baseTheme.colors.clear[100]};
        `}
      >
        <p className={textCss}>{lockMessage.text}</p>
      </div>
    )
  }

  const chapter = chapterStandingsById(getUserCourseProgress.data).get(chapterId)?.chapter
  if (
    !chapter ||
    (chapter.unlock_points_required ?? null) === null ||
    chapter.meets_unlock_requirement ||
    chapter.pending_review_count === 0
  ) {
    return null
  }
  return (
    <p
      className={css`
        ${textCss}
        margin: 2rem 0;
      `}
    >
      {t("chapter-pending-reviews", { count: chapter.pending_review_count })}
    </p>
  )
}

export default ChapterOpeningStatus
