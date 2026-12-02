"use client"

import { css } from "@emotion/css"
import { useAtomValue } from "jotai"
import React from "react"
import { useTranslation } from "react-i18next"

import { describeUnlockHint } from "@/components/course-progress/chapterOpeningText"
import { useChapterLockMessage } from "@/hooks/course-material/useChapterLockMessage"
import {
  chapterOpenedBy,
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
 * Stands in for the lock button when chapters open by points: what this chapter's points mean for
 * the next chapter. Renders nothing for a chapter that opens nothing by points.
 */
const ChapterUnlockHint: React.FC<{ chapterId: string }> = ({ chapterId }) => {
  const { t, i18n } = useTranslation()
  const courseMaterialState = useAtomValue(courseMaterialAtom)
  const getUserCourseProgress = useUserCourseProgress(courseMaterialState.instance?.id)
  const lockMessage = useChapterLockMessage(chapterId)

  const standings = chapterStandingsById(getUserCourseProgress.data)
  const chapter = standings.get(chapterId)?.chapter
  const hint = lockMessage
    ? lockMessage.text
    : chapter
      ? describeUnlockHint(chapter, chapterOpenedBy(standings, chapterId), t, i18n.language)
      : null
  if (hint === null) {
    return null
  }
  const pendingReviews =
    !lockMessage && chapter && !chapter.meets_unlock_requirement && chapter.pending_review_count > 0
      ? t("chapter-pending-reviews", { count: chapter.pending_review_count })
      : null

  return (
    <div
      className={css`
        margin: 2rem 0;
        padding: 1.5rem;
        border: 1px solid ${baseTheme.colors.gray[300]};
        border-radius: 8px;
        background: ${baseTheme.colors.clear[100]};
        display: grid;
        gap: 0.5rem;
      `}
    >
      <p className={textCss}>{hint}</p>
      {pendingReviews && <p className={textCss}>{pendingReviews}</p>}
    </div>
  )
}

export default ChapterUnlockHint
