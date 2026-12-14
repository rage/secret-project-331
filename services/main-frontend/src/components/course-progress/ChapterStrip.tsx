"use client"

import { css, cx } from "@emotion/css"
import React from "react"
import { useTranslation } from "react-i18next"

import type {
  ChapterProgress,
  UserCourseProgress,
} from "@/generated/course-material-api/types.generated"
import type { ChapterLockResolver } from "@/hooks/course-material/useChapterAvailability"
import { type ChapterStanding, gatingChapterOf } from "@/hooks/course-material/useOwnCourseProgress"
import useTime from "@/hooks/course-material/useTime"
import { Meter, METER_KIND, METER_TRACK_TONE, metaCss, TONE } from "@/shared-module/components"

import {
  CHAPTER_AVAILABILITY,
  chapterAvailability,
  type ChapterAvailability,
  chapterMeasureValueLabel,
  describeChapterRow,
} from "./chapterRowText"
import { hasChapterRequirement } from "./progressText"

const OPENING_CHECK_INTERVAL_MS = 60_000
const METER_SIZE = "compact" as const

export interface ChapterStripProps {
  courseModuleProgress: UserCourseProgress
  lockAvailabilityOf: ChapterLockResolver["lockAvailabilityOf"]
  /** Every chapter in the course, to find the chapter whose points open another. */
  standings: ReadonlyMap<string, ChapterStanding>
  className?: string
}

/**
 * A per-chapter module at a glance: one small bar per chapter with a requirement, numbered, then
 * how many chapters meet it in a sentence. Each bar shows the measure the requirement is on
 * (points when it is on both) and is grayed while the chapter cannot be worked in.
 * `ChapterProgressRows` is the full version, with both measures and an explanation per chapter.
 */
const ChapterStrip: React.FC<ChapterStripProps> = ({
  courseModuleProgress,
  lockAvailabilityOf,
  standings,
  className,
}) => {
  const { t } = useTranslation()
  const now = useTime(OPENING_CHECK_INTERVAL_MS)
  const chapters = courseModuleProgress.chapters.filter(hasChapterRequirement).map((chapter) => ({
    chapter,
    lockAvailability: lockAvailabilityOf(chapter.chapter_id),
    availability: chapterAvailability(chapter, lockAvailabilityOf(chapter.chapter_id), now),
  }))
  const counts = courseModuleProgress.chapter_requirement_counts
  const notOpenCount = chapters.filter(
    ({ availability }) => availability === CHAPTER_AVAILABILITY.NOT_OPEN,
  ).length

  return (
    <div className={cx(rootCss, className)}>
      <ol className={stripCss} aria-label={t("chapters")}>
        {chapters.map(({ chapter, lockAvailability, availability }) => (
          <ChapterStripSegment
            key={chapter.chapter_id}
            chapter={chapter}
            availability={availability}
            gating={
              lockAvailability === CHAPTER_AVAILABILITY.NOT_OPEN
                ? gatingChapterOf(standings, chapter.chapter_id)
                : null
            }
            requiresExam={courseModuleProgress.completion_method === "by_exam"}
          />
        ))}
      </ol>
      <p className={metaCss}>
        {t("chapter-requirement-summary", { met: counts.met, count: counts.total })}
        {notOpenCount > 0 && <> {t("chapter-strip-open-later", { count: notOpenCount })}</>}
      </p>
    </div>
  )
}

export default ChapterStrip

const ChapterStripSegment: React.FC<{
  chapter: ChapterProgress
  availability: ChapterAvailability
  gating: ChapterProgress | null
  requiresExam: boolean
}> = ({ chapter, availability, gating, requiresExam }) => {
  const { t, i18n } = useTranslation()
  const row = describeChapterRow(chapter, availability, gating, requiresExam, t, i18n.language)
  const measure = (chapter.score_required ?? null) !== null ? row.points : row.exercises
  const isOpen = availability === CHAPTER_AVAILABILITY.OPEN
  const accessNote = row.notes.find((note) => note.kind !== "pendingReview")

  return (
    <li className={segmentCss}>
      <Meter
        kind={METER_KIND.PROGRESS}
        tone={TONE.SUCCESS}
        trackTone={METER_TRACK_TONE.TINTED}
        size={METER_SIZE}
        showLabel={false}
        label={t("chapter-chapter-number-chapter-name", {
          chapterNumber: chapter.chapter_number,
          chapterName: chapter.chapter_name,
        })}
        value={measure.given}
        // A chapter without points still needs a range for the role.
        maxValue={Math.max(measure.max, 1)}
        valueLabel={
          accessNote
            ? `${accessNote.text} ${measure.countSentence}`
            : chapterMeasureValueLabel(measure)
        }
        missingUntil={measure.missingUntil}
        isDisabled={!isOpen}
      />
      <span
        className={cx(numberCss, isOpen && !chapter.meets_requirement && unmetNumberCss)}
        aria-hidden="true"
      >
        {chapter.chapter_number}
      </span>
    </li>
  )
}

const rootCss = css`
  display: grid;
  gap: var(--space-3);
`

const stripCss = css`
  display: grid;
  grid-auto-flow: column;
  grid-auto-columns: minmax(0, 1fr);
  gap: var(--space-2);
  list-style: none;
  margin: 0;
  padding: 0;
`

const segmentCss = css`
  display: grid;
  gap: var(--space-1);
  justify-items: center;
`

const numberCss = css`
  font-size: var(--font-size-0);
  line-height: 1.2;
  color: var(--text-muted);
  font-variant-numeric: tabular-nums;
`

// Weight as well as color, so the chapters that still need work stand out without relying on hue.
const unmetNumberCss = css`
  color: var(--color-gray-800);
  font-weight: 600;
`
