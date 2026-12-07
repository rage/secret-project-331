"use client"

import { css } from "@emotion/css"
import { useAtomValue } from "jotai"
import React, { useMemo } from "react"
import { useTranslation } from "react-i18next"

import {
  chapterStandingsById,
  useOwnCourseProgress,
} from "@/hooks/course-material/useOwnCourseProgress"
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
 * Stands in for the lock button when chapters open by points: the answers still waiting for
 * review that keep the next chapter closed.
 */
const ChapterOpeningStatus: React.FC<{ chapterId: string }> = ({ chapterId }) => {
  const { t } = useTranslation()
  const courseMaterialState = useAtomValue(courseMaterialAtom)
  const getUserCourseProgress = useOwnCourseProgress(courseMaterialState.instance?.id)

  const standings = useMemo(
    () => chapterStandingsById(getUserCourseProgress.data),
    [getUserCourseProgress.data],
  )
  const chapter = standings.get(chapterId)?.chapter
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
