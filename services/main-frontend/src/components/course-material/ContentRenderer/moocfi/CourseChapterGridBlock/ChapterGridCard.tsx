"use client"

import { useQuery } from "@tanstack/react-query"
import { differenceInSeconds, formatDuration } from "date-fns"
import { useTranslation } from "react-i18next"

import Card from "@/components/Card"
import { describeChapterCard } from "@/components/course-progress/chapterCardText"
import { CHAPTER_AVAILABILITY } from "@/components/course-progress/chapterRowText"
import { renderReadOnlyBlockingError } from "@/components/queryResultErrorRenderers"
import { getCourseMaterialPageUrlPath } from "@/generated/course-material-api/sdk.generated"
import type { ChapterWithStatus } from "@/generated/course-material-api/types.generated"
import type { ChapterLockResolver } from "@/hooks/course-material/useChapterAvailability"
import {
  type ChapterStanding,
  gatingChapterOf,
} from "@/hooks/course-material/useUserCourseProgress"
import Circle from "@/shared-module/common/img/card-defualt-bg/circle.svg"
import Cross from "@/shared-module/common/img/card-defualt-bg/cross.svg"
import DotCircle from "@/shared-module/common/img/card-defualt-bg/dot-circle.svg"
import Equal from "@/shared-module/common/img/card-defualt-bg/equal.svg"
import Intersection from "@/shared-module/common/img/card-defualt-bg/intersection.svg"
import PixelSquare from "@/shared-module/common/img/card-defualt-bg/pixel-square.svg"
import QuadrupleCircle from "@/shared-module/common/img/card-defualt-bg/quadruple-circle.svg"
import Triangle from "@/shared-module/common/img/card-defualt-bg/triangle.svg"
import { omitUndefined } from "@/shared-module/common/utils/nullability"
import { dateToString } from "@/shared-module/common/utils/time"
import { QueryResult } from "@/shared-module/components"
import { coursePageRoute } from "@/utils/course-material/routing"

/** The student's standing that the chapter cards show; empty maps show none. */
export interface ChapterCardStandings {
  byChapterId: ReadonlyMap<string, ChapterStanding>
  availability: ChapterLockResolver
}

interface ChapterProps {
  now: Date
  bg: string
  chapter: ChapterWithStatus
  courseSlug: string
  organizationSlug: string
  previewable: boolean
  backgroundImage?: string | null
  standings: ChapterCardStandings
}

const arr: string[] = [
  Triangle,
  Equal,
  Circle,
  Intersection,
  QuadrupleCircle,
  Cross,
  DotCircle,
  PixelSquare,
  Circle,
  Cross,
]

const ChapterGridCard: React.FC<React.PropsWithChildren<ChapterProps>> = ({
  now,
  bg,
  chapter,
  courseSlug,
  organizationSlug,
  previewable,
  backgroundImage,
  standings,
}) => {
  const { t, i18n } = useTranslation()
  const getChapterPageUrl = useQuery({
    queryKey: [`chapter-grid-chapter`, chapter.id, chapter.front_page_id, chapter.chapter_number],
    queryFn: () => {
      if (chapter.front_page_id) {
        return getCourseMaterialPageUrlPath({
          path: {
            current_page_id: chapter.front_page_id,
          },
        })
      }
      return `/chapter-${chapter.chapter_number}`
    },
  })

  return (
    <QueryResult query={getChapterPageUrl} renderBlockingError={renderReadOnlyBlockingError}>
      {(chapterPageUrl) => {
        let date = undefined
        let time = undefined
        if (chapter.status !== CHAPTER_AVAILABILITY.OPEN && chapter.opens_at) {
          const diffSeconds = differenceInSeconds(chapter.opens_at, now)
          if (diffSeconds <= 0) {
            chapter.status = CHAPTER_AVAILABILITY.OPEN
            // Insert confetti drop here.
          } else if (diffSeconds < 60 * 10) {
            // opens in 10 minutes
            const minutes = Math.floor(diffSeconds / 60)
            const seconds = diffSeconds % 60
            time = formatDuration({
              minutes,
              seconds,
            })
          } else {
            // opens in over 10 minutes
            date = dateToString(chapter.opens_at)
          }
        }
        const open = chapter.status === CHAPTER_AVAILABILITY.OPEN
        const url =
          (open || previewable) && chapterPageUrl
            ? coursePageRoute(organizationSlug, courseSlug, chapterPageUrl)
            : undefined

        const lockAvailability = standings.availability.lockAvailabilityOf(chapter.id)
        const availability =
          lockAvailability === CHAPTER_AVAILABILITY.OPEN && !open && !previewable
            ? CHAPTER_AVAILABILITY.NOT_OPEN
            : lockAvailability
        const badges = standings.availability.isPending
          ? null
          : describeChapterCard(
              {
                chapter,
                standing: standings.byChapterId.get(chapter.id) ?? null,
                availability,
                gating: standings.availability.isGatedByPoints(chapter.id)
                  ? gatingChapterOf(standings.byChapterId, chapter.id)
                  : null,
                showsPoints: open || previewable,
              },
              t,
              i18n.language,
            )

        const cardBg = chapter.color !== null ? chapter.color : bg
        const cardBackgroundImage = backgroundImage
          ? backgroundImage
          : arr[chapter.chapter_number - 1]
        const hasExerciseDeadlineOverrides = chapter.exercise_deadline_override_count > 0
        const exerciseDeadlinesMultiple = chapter.exercise_deadline_override_distinct_count > 1

        return (
          <Card
            variant={backgroundImage ? "illustration" : "simple"}
            title={chapter.name}
            chapterNumber={chapter.chapter_number}
            key={chapter.id}
            open={open}
            {...omitUndefined({ date })}
            {...omitUndefined({ time })}
            {...omitUndefined({ url })}
            {...omitUndefined({ bg: cardBg })}
            {...omitUndefined({ backgroundImage: cardBackgroundImage })}
            badges={badges}
            deadline={chapter.deadline ?? null}
            exerciseDeadline={
              hasExerciseDeadlineOverrides
                ? (chapter.earliest_exercise_deadline_override ?? null)
                : null
            }
            exerciseDeadlinesMultiple={hasExerciseDeadlineOverrides && exerciseDeadlinesMultiple}
          />
        )
      }}
    </QueryResult>
  )
}

export default ChapterGridCard
