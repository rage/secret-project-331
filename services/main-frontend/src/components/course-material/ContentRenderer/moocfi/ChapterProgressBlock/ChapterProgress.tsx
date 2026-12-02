"use client"

import { css } from "@emotion/css"
import React from "react"
import { useTranslation } from "react-i18next"

import CircularProgress from "@/components/course-progress/CircularProgress"
import ProgressBar from "@/components/course-progress/ProgressBar"
import {
  describeProgress,
  PROGRESS_UNIT,
  withoutEmptyThreshold,
} from "@/components/course-progress/progressText"
import { useChapterProgress } from "@/hooks/course-material/useChapterProgress"
import {
  chapterStandingsById,
  useUserCourseProgress,
} from "@/hooks/course-material/useUserCourseProgress"
import { baseTheme } from "@/shared-module/common/styles"
import { respondToOrLarger } from "@/shared-module/common/styles/respond"
import { omitUndefined } from "@/shared-module/common/utils/nullability"
import { QueryResult } from "@/shared-module/components"

interface ChapterProgressProps {
  chapterId: string
  courseInstanceId: string
}

const ChapterProgress: React.FC<React.PropsWithChildren<ChapterProgressProps>> = ({
  chapterId,
  courseInstanceId,
}) => {
  const { t, i18n } = useTranslation()
  const getUserChapterProgress = useChapterProgress(courseInstanceId, chapterId)
  // Requirements live in the course-wide progress, which other blocks on the page share.
  const getUserCourseProgress = useUserCourseProgress(courseInstanceId)
  const standing = chapterStandingsById(getUserCourseProgress.data).get(chapterId)
  const requiresExam = standing?.completionMethod === "by_exam"

  return (
    <div>
      <QueryResult query={getUserChapterProgress}>
        {(data) => {
          const points = withoutEmptyThreshold({
            given: data.score_given,
            max: data.score_maximum,
            required: standing?.isPerChapterModule
              ? (standing.chapter.score_required ?? null)
              : null,
          })
          const exercises = withoutEmptyThreshold({
            given: data.attempted_exercises ?? null,
            max: data.total_exercises ?? null,
            required: standing?.isPerChapterModule
              ? (standing.chapter.attempted_required ?? null)
              : null,
          })
          const pointsText = describeProgress(
            PROGRESS_UNIT.POINTS,
            points,
            t,
            i18n.language,
            requiresExam,
          )
          const exercisesText = describeProgress(
            PROGRESS_UNIT.EXERCISES,
            exercises,
            t,
            i18n.language,
            requiresExam,
          )
          return (
            <div
              className={css`
                width: 100%;
                text-align: center;
                padding: 1em 0 2em 0;
                margin: 5em auto;
                background: ${baseTheme.colors.blue[50]}CC;
              `}
            >
              <CircularProgress
                max={data.score_maximum}
                {...omitUndefined({ required: points.required ?? undefined })}
                given={data.score_given}
                label={t("chapter-progress")}
                valueText={pointsText.valueText}
                explanations={pointsText.explanations}
              />
              <div
                className={css`
                  padding: 0 2rem;
                  ${respondToOrLarger.md} {
                    padding: 0 6rem;
                  }
                `}
              >
                <ProgressBar
                  exercisesAttempted={exercises.given}
                  exercisesTotal={exercises.max}
                  {...omitUndefined({ required: exercises.required ?? undefined })}
                  label={t("exercises-attempted")}
                  valueText={exercisesText.valueText}
                  explanations={exercisesText.explanations}
                />
              </div>
            </div>
          )
        }}
      </QueryResult>
    </div>
  )
}

export default ChapterProgress
