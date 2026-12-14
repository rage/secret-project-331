"use client"

import { css, cx } from "@emotion/css"
import React, { useId } from "react"
import { VisuallyHidden } from "react-aria"
import { useTranslation } from "react-i18next"

import type { UserCourseProgress } from "@/generated/course-material-api/types.generated"
import type { ChapterLockResolver } from "@/hooks/course-material/useChapterAvailability"
import { type ChapterStanding, gatingChapterOf } from "@/hooks/course-material/useOwnCourseProgress"
import useTime from "@/hooks/course-material/useTime"
import {
  Legend,
  LEGEND_TONE,
  type LegendTone,
  Meter,
  METER_KIND,
  METER_TRACK_TONE,
  type MeterSize,
  Toggletip,
  TONE,
} from "@/shared-module/components"

import ChapterNoteIcon from "./ChapterNoteIcon"
import {
  CHAPTER_AVAILABILITY,
  chapterAvailability,
  type ChapterAvailability,
  type ChapterBarPart,
  type ChapterMeasure,
  type ChapterRowNote,
  chapterMeasureValueLabel,
  describeChapterRow,
} from "./chapterRowText"
import { hasChapterRequirement } from "./progressText"
import { helpButtonCss, INLINE_ELEMENT } from "./progressTheme"

const HELP_SYMBOL = "?"
const PARAGRAPH = "p"
const NARROW = "@container (max-width: 619px)"
const OPENING_CHECK_INTERVAL_MS = 60_000
const ROW_METER_SIZE: MeterSize = "large"
const COMPACT_ROW_METER_SIZE: MeterSize = "default"

const KEY_TONE: Record<ChapterBarPart, LegendTone> = {
  given: LEGEND_TONE.PROGRESS,
  missing: LEGEND_TONE.MISSING,
  rest: LEGEND_TONE.TRACK_TINTED,
  grayGiven: LEGEND_TONE.DISABLED,
  grayRest: LEGEND_TONE.MUTED,
}

export interface ChapterProgressRowsProps {
  courseModuleProgress: UserCourseProgress
  lockAvailabilityOf: ChapterLockResolver["lockAvailabilityOf"]
  /** Every chapter in the course, to find the chapter whose points open another. */
  standings: ReadonlyMap<string, ChapterStanding>
  /** Smaller type and bars for a card, such as My Studies; the rows say the same. */
  isCompact?: boolean
}

/**
 * A per-chapter module's chapters, one row each with a points bar and an exercises bar. The module
 * needs a chapter with a requirement, which `hasChapterRequirement` tells.
 */
const ChapterProgressRows: React.FC<ChapterProgressRowsProps> = ({
  courseModuleProgress,
  lockAvailabilityOf,
  standings,
  isCompact = false,
}) => {
  const { t } = useTranslation()
  const now = useTime(OPENING_CHECK_INTERVAL_MS)
  const chapters = courseModuleProgress.chapters.filter(hasChapterRequirement)
  const counts = courseModuleProgress.chapter_requirement_counts
  return (
    <div className={cx(blockCss, isCompact && compactCss)}>
      <div className={cx(columnsCss, headerCss)} aria-hidden="true">
        <span />
        <span>{t("label-points")}</span>
        <span>{t("exercises-attempted")}</span>
      </div>
      <VisuallyHidden elementType={PARAGRAPH}>
        {t("chapter-requirement-summary", { met: counts.met, count: counts.total })}
      </VisuallyHidden>
      <ol className={listCss}>
        {chapters.map((chapter) => (
          <ChapterProgressRow
            key={chapter.chapter_id}
            courseModuleProgress={courseModuleProgress}
            chapter={chapter}
            availability={chapterAvailability(chapter, lockAvailabilityOf(chapter.chapter_id), now)}
            isGatedByLock={lockAvailabilityOf(chapter.chapter_id) === CHAPTER_AVAILABILITY.NOT_OPEN}
            standings={standings}
            meterSize={isCompact ? COMPACT_ROW_METER_SIZE : ROW_METER_SIZE}
          />
        ))}
      </ol>
    </div>
  )
}

export default ChapterProgressRows

interface ChapterProgressRowProps {
  courseModuleProgress: UserCourseProgress
  chapter: UserCourseProgress["chapters"][number]
  availability: ChapterAvailability
  isGatedByLock: boolean
  standings: ReadonlyMap<string, ChapterStanding>
  meterSize: MeterSize
}

const ChapterProgressRow: React.FC<ChapterProgressRowProps> = ({
  courseModuleProgress,
  chapter,
  availability,
  isGatedByLock,
  standings,
  meterSize,
}) => {
  const { t, i18n } = useTranslation()
  const sentencesId = useId()
  const notesId = useId()
  const isGray = availability !== CHAPTER_AVAILABILITY.OPEN
  const row = describeChapterRow(
    chapter,
    availability,
    isGatedByLock ? gatingChapterOf(standings, chapter.chapter_id) : null,
    courseModuleProgress.completion_method === "by_exam",
    t,
    i18n.language,
  )

  return (
    <li className={cx(columnsCss, rowCss)}>
      <div className={nameCellCss}>
        <span className={numberCss}>{chapter.chapter_number}</span>
        <div className={nameCss}>
          {chapter.chapter_name}
          <VisuallyHidden elementType={INLINE_ELEMENT}>
            {t("chapter-row-name-state", { state: row.stateText })}
          </VisuallyHidden>
          {row.notes.map((note) => (
            <Toggletip
              key={note.kind}
              aria-label={note.label}
              trigger={<ChapterNoteIcon kind={note.kind} />}
              triggerClassName={cx(noteTriggerCss, noteColorCss[note.kind])}
              contentClassName={noteTipCss}
            >
              {note.text}
            </Toggletip>
          ))}
        </div>
      </div>
      <MeasureCell
        label={t("label-points")}
        measure={row.points}
        isGray={isGray}
        meterSize={meterSize}
      />
      <MeasureCell
        label={t("exercises-attempted")}
        measure={row.exercises}
        isGray={isGray}
        meterSize={meterSize}
      />
      <Toggletip
        aria-label={t("label-about-chapter-progress", {
          number: chapter.chapter_number,
          name: chapter.chapter_name,
        })}
        trigger={HELP_SYMBOL}
        describedBy={row.notes.length > 0 ? `${sentencesId} ${notesId}` : sentencesId}
        triggerClassName={cx(helpButtonCss, rowHelpCss)}
        contentClassName={rowTipCss}
      >
        <div id={sentencesId} className={tipSectionCss}>
          {[row.points, row.exercises].map((measure) => (
            <p key={measure.countSentence}>
              <strong>{measure.countSentence}</strong> {measure.requirementSentence}
            </p>
          ))}
        </div>
        {/* The sentences above say what the colors show. */}
        <div aria-hidden="true">
          <Legend
            items={row.key.map(({ part, text }) => ({
              key: part,
              label: text,
              tone: KEY_TONE[part],
            }))}
          />
        </div>
        {row.notes.length > 0 && (
          <ul id={notesId} className={notesCss}>
            {row.notes.map((note) => (
              <li key={note.kind}>
                <span className={noteColorCss[note.kind]}>
                  <ChapterNoteIcon kind={note.kind} />
                </span>
                {note.text}
              </li>
            ))}
          </ul>
        )}
      </Toggletip>
    </li>
  )
}

/**
 * One measure of a row: the count as text over its bar. The bar is the progressbar that assistive
 * tech reads, so the visible count is hidden from it.
 */
const MeasureCell: React.FC<{
  label: string
  measure: ChapterMeasure
  isGray: boolean
  meterSize: MeterSize
}> = ({ label, measure, isGray, meterSize }) => {
  const { t } = useTranslation()
  return (
    <div className={measureCss}>
      <span className={measureLabelCss} aria-hidden="true">
        {label}
      </span>
      <span className={cx(countCss, isGray && mutedCountCss)} aria-hidden="true">
        <strong>{measure.givenText}</strong> {t("progress-out-of-max", { max: measure.maxText })}
      </span>
      <Meter
        kind={METER_KIND.PROGRESS}
        tone={TONE.SUCCESS}
        trackTone={METER_TRACK_TONE.TINTED}
        size={meterSize}
        showLabel={false}
        label={label}
        value={measure.given}
        // A chapter without points still needs a range for the role.
        maxValue={Math.max(measure.max, 1)}
        valueLabel={chapterMeasureValueLabel(measure)}
        missingUntil={measure.missingUntil}
        isDisabled={isGray}
      />
    </div>
  )
}

const blockCss = css`
  container-type: inline-size;
  text-align: start;
  max-width: 48rem;
  margin: 0 auto 2rem;
  color: var(--text-default);
`

const columnsCss = css`
  display: grid;
  grid-template-columns: minmax(0, 1.15fr) minmax(0, 1fr) minmax(0, 1fr) 1.5rem;
  gap: var(--space-2) var(--space-4-5);
  align-items: end;

  ${NARROW} {
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
    gap: var(--space-3) var(--space-4);
  }
`

const headerCss = css`
  padding: 0 var(--space-3) var(--space-3);
  font-weight: 500;
  color: var(--text-muted);

  ${NARROW} {
    display: none;
  }
`

const listCss = css`
  list-style: none;
  margin: 0;
  padding: 0;
`

const rowCss = css`
  position: relative;
  padding: var(--space-3-5) var(--space-3) var(--space-4);
  border-top: 2px solid var(--border-divider);

  &:last-child {
    border-bottom: 2px solid var(--border-divider);
  }

  ${NARROW} {
    padding-inline: var(--space-1);
  }
`

const compactCss = css`
  max-width: none;
  margin: 0;
  font-size: var(--font-size-1);

  .${headerCss} {
    padding-inline: var(--space-2);
  }

  .${rowCss} {
    padding: var(--space-3) var(--space-2) var(--space-3-5);
    border-top-width: 1px;

    &:last-child {
      border-bottom-width: 1px;
    }
  }
`

const nameCellCss = css`
  position: relative;
  align-self: center;
  display: flex;
  align-items: baseline;
  gap: 0.6rem;
  min-width: 0;

  ${NARROW} {
    grid-column: 1 / -1;
    padding-inline-end: 2rem;
  }
`

const numberCss = css`
  min-width: 1.3em;
  font-size: 1.25em;
  font-weight: 700;
  color: var(--color-green-700);
  font-variant-numeric: tabular-nums;
`

const nameCss = css`
  font-weight: 500;
  overflow-wrap: anywhere;
`

const noteTriggerCss = css`
  width: 1.5rem;
  height: 1.5rem;
  min-width: 0;
  padding: 0;
  margin-inline-start: 0.25rem;
  vertical-align: middle;
`

const noteColorCss: Record<ChapterRowNote["kind"], string> = {
  pendingReview: css`
    --btn-icon-fg: var(--color-gray-600);
    color: var(--color-gray-600);
  `,
  notOpen: css`
    --btn-icon-fg: var(--color-blue-700);
    color: var(--color-blue-700);
  `,
  closed: css`
    --btn-icon-fg: var(--color-crimson-700);
    color: var(--color-crimson-700);
  `,
  locked: css`
    --btn-icon-fg: var(--color-gray-700);
    color: var(--color-gray-700);
  `,
}

const noteTipCss = css`
  position: absolute;
  inset-inline-start: 0;
  top: calc(100% + 4px);
  width: max-content;
  max-width: 100%;
  font-weight: 400;
`

const measureCss = css`
  display: grid;
  row-gap: var(--space-2);
  min-width: 0;
`

const measureLabelCss = css`
  display: none;
  font-size: var(--font-size-1);
  font-weight: 500;
  color: var(--text-muted);

  ${NARROW} {
    display: block;
  }
`

const countCss = css`
  font-size: var(--font-size-1);
  line-height: 1.2;
  font-variant-numeric: tabular-nums;
  white-space: nowrap;

  strong {
    font-weight: 600;
  }
`

const mutedCountCss = css`
  color: var(--text-muted);
`

const rowHelpCss = css`
  justify-self: end;
  align-self: center;

  ${NARROW} {
    position: absolute;
    inset-inline-end: 0;
    top: var(--space-3);
  }
`

const ARROW_SIZE_PX = 12

const rowTipCss = css`
  position: absolute;
  inset-inline-end: 0;
  top: calc(100% - 4px);
  width: min(340px, 100%);
  display: grid;
  gap: var(--space-3);
  font-weight: 500;

  &::before {
    content: "";
    position: absolute;
    top: -${ARROW_SIZE_PX / 2 + 1}px;
    /* Under the center of the 1.5rem "?" at the row's end. */
    inset-inline-end: calc(var(--space-3) + 0.75rem - ${ARROW_SIZE_PX / 2}px);
    width: ${ARROW_SIZE_PX}px;
    height: ${ARROW_SIZE_PX}px;
    background: inherit;
    border-inline-start: 1px solid var(--color-gray-400);
    border-top: 1px solid var(--color-gray-400);
    transform: rotate(45deg);
  }

  ${NARROW} {
    width: 100%;

    &::before {
      inset-inline-end: calc(0.75rem - ${ARROW_SIZE_PX / 2}px);
    }
  }

  p {
    margin: 0;
  }

  strong {
    font-weight: 700;
  }

  @media (forced-colors: active) {
    &::before {
      border-color: CanvasText;
    }
  }
`

const tipSectionCss = css`
  display: grid;
  gap: var(--space-2);
`

const notesCss = css`
  list-style: none;
  margin: 0;
  padding: 0;
  display: grid;
  gap: var(--space-2);

  li {
    display: flex;
    gap: var(--space-3);
    align-items: flex-start;
  }

  svg {
    flex: none;
    margin-top: 2px;
  }
`
