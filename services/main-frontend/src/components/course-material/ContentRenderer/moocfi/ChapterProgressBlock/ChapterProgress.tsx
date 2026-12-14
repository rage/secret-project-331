"use client"

import { css } from "@emotion/css"
import { Clock } from "@vectopus/atlas-icons-react"
import React, { useMemo } from "react"
import { useTranslation } from "react-i18next"

import {
  CHAPTER_AVAILABILITY,
  describeChapterRow,
} from "@/components/course-progress/chapterRowText"
import CircularProgress from "@/components/course-progress/CircularProgress"
import ExercisesMeter from "@/components/course-progress/ExercisesMeter"
import {
  describeProgress,
  PROGRESS_UNIT,
  withoutEmptyThreshold,
} from "@/components/course-progress/progressText"
import type { UserCourseInstanceChapterProgress } from "@/generated/course-material-api/types.generated"
import { useChapterProgress } from "@/hooks/course-material/useChapterProgress"
import {
  chapterStandingsById,
  useOwnCourseProgress,
} from "@/hooks/course-material/useOwnCourseProgress"
import { baseTheme } from "@/shared-module/common/styles"
import { respondToOrLarger } from "@/shared-module/common/styles/respond"
import { omitUndefined } from "@/shared-module/common/utils/nullability"
import { QueryResult } from "@/shared-module/components"
import { roundPoints } from "@/utils/completionThresholds"

const PENDING_ICON_SIZE = 16

const pendingReviewCss = css`
  display: flex;
  justify-content: center;
  align-items: flex-start;
  gap: 0.5rem;
  max-width: 26rem;
  margin: 0.75rem auto 1.5rem;
  padding: 0 1rem;
  font-size: 0.9375rem;
  line-height: 1.5;
  color: ${baseTheme.colors.gray[700]};

  svg {
    flex: none;
    margin-top: 0.2rem;
  }
`

/** "7.5 of 12 points." followed by what the completion requirement still asks, for screen readers. */
const withRequirement = (countSentence: string, requirementSentence: string | null): string =>
  requirementSentence === null ? countSentence : `${countSentence} ${requirementSentence}`

/** The chapter's points and exercises, as either progress endpoint reports them. */
type ChapterFigures = Pick<
  UserCourseInstanceChapterProgress,
  "score_given" | "score_maximum" | "attempted_exercises" | "total_exercises"
>

interface ChapterProgressProps {
  chapterId: string
  courseInstanceId: string
}

const ChapterProgress: React.FC<React.PropsWithChildren<ChapterProgressProps>> = ({
  chapterId,
  courseInstanceId,
}) => {
  const { t, i18n } = useTranslation()
  // The course-wide progress, which other blocks on the page share, has the chapter's figures and
  // requirements. A chapter without exercises has no standing there, so only it is fetched alone.
  const getUserCourseProgress = useOwnCourseProgress(courseInstanceId)
  const standings = useMemo(
    () => chapterStandingsById(getUserCourseProgress.data),
    [getUserCourseProgress.data],
  )
  const standing = standings.get(chapterId)
  const needsOwnFetch =
    getUserCourseProgress.isError || (getUserCourseProgress.isSuccess && standing === undefined)
  const getUserChapterProgress = useChapterProgress(courseInstanceId, chapterId, needsOwnFetch)
  const requiresExam = standing?.completionMethod === "by_exam"
  const row =
    standing?.isPerChapterModule === true
      ? describeChapterRow(
          standing.chapter,
          CHAPTER_AVAILABILITY.OPEN,
          null,
          requiresExam,
          t,
          i18n.language,
        )
      : null
  const pendingReviewCount = standing?.chapter.pending_review_count ?? 0

  const renderChart = (data: ChapterFigures) => {
    const points = withoutEmptyThreshold({
      given: data.score_given,
      max: data.score_maximum,
      required: standing?.isPerChapterModule ? (standing.chapter.score_required ?? null) : null,
    })
    const exercises = withoutEmptyThreshold({
      given: data.attempted_exercises ?? null,
      max: data.total_exercises ?? null,
      required: standing?.isPerChapterModule ? (standing.chapter.attempted_required ?? null) : null,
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
          valueText={
            row
              ? withRequirement(row.points.countSentence, row.points.requirementSentence)
              : pointsText.valueText
          }
          explanations={pointsText.explanations}
        />
        {pendingReviewCount > 0 && (
          <p className={pendingReviewCss}>
            <Clock size={PENDING_ICON_SIZE} aria-hidden="true" />
            {t("chapter-row-pending-reviews", { count: pendingReviewCount })}
          </p>
        )}
        <div
          className={css`
            padding: 0 2rem;
            ${respondToOrLarger.md} {
              padding: 0 6rem;
            }
          `}
        >
          <ExercisesMeter
            exercisesAttempted={exercises.given}
            exercisesTotal={exercises.max}
            {...omitUndefined({ required: exercises.required ?? undefined })}
            label={t("exercises-attempted")}
            valueText={
              row
                ? withRequirement(row.exercises.countSentence, row.exercises.requirementSentence)
                : exercisesText.valueText
            }
            explanations={exercisesText.explanations}
          />
        </div>
      </div>
    )
  }

  return (
    <div>
      {needsOwnFetch ? (
        <QueryResult query={getUserChapterProgress}>{renderChart}</QueryResult>
      ) : (
        <QueryResult query={getUserCourseProgress}>
          {() =>
            standing &&
            renderChart({
              ...standing.chapter,
              score_given: roundPoints(standing.chapter.score_given),
            })
          }
        </QueryResult>
      )}
    </div>
  )
}

export default ChapterProgress
