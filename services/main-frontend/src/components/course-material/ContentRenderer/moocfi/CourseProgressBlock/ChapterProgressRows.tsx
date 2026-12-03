"use client"

import { css, cx } from "@emotion/css"
import { BlockProhibited, Clock, Padlock } from "@vectopus/atlas-icons-react"
import React, { useId } from "react"
import { VisuallyHidden } from "react-aria"
import { useTranslation } from "react-i18next"

import {
  CHAPTER_AVAILABILITY,
  chapterAvailability,
  type ChapterAvailability,
  type ChapterBarPart,
  type ChapterMeasure,
  type ChapterRowNote,
  describeChapterRow,
} from "@/components/course-progress/chapterRowText"
import { hasChapterRequirement } from "@/components/course-progress/progressText"
import { helpButtonCss, INLINE_ELEMENT } from "@/components/course-progress/progressTheme"
import type { UserCourseProgress } from "@/generated/course-material-api/types.generated"
import useTime from "@/hooks/course-material/useTime"
import {
  type ChapterStanding,
  gatingChapterOf,
} from "@/hooks/course-material/useUserCourseProgress"
import { baseTheme } from "@/shared-module/common/styles"
import { Toggletip } from "@/shared-module/components"

const HELP_SYMBOL = "?"
const PARAGRAPH = "p"
const ICON_SIZE = 16
const BAR_HEIGHT = "var(--chapter-bar-height, 16px)"
const NARROW = "@container (max-width: 619px)"
const OPENING_CHECK_INTERVAL_MS = 60_000

export interface ChapterProgressRowsProps {
  courseModuleProgress: UserCourseProgress
  availabilityByChapterId: ReadonlyMap<string, ChapterAvailability>
  /** For chapters missing from `availabilityByChapterId`. */
  missingAvailability: ChapterAvailability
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
  availabilityByChapterId,
  missingAvailability,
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
            availability={chapterAvailability(
              chapter,
              availabilityByChapterId.get(chapter.chapter_id) ?? missingAvailability,
              now,
            )}
            standings={standings}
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
  standings: ReadonlyMap<string, ChapterStanding>
}

const ChapterProgressRow: React.FC<ChapterProgressRowProps> = ({
  courseModuleProgress,
  chapter,
  availability,
  standings,
}) => {
  const { t, i18n } = useTranslation()
  const sentencesId = useId()
  const notesId = useId()
  const isGray = availability !== CHAPTER_AVAILABILITY.OPEN
  const row = describeChapterRow(
    chapter,
    availability,
    gatingChapterOf(standings, chapter.chapter_id),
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
              trigger={<NoteIcon kind={note.kind} />}
              triggerClassName={cx(noteTriggerCss, noteColorCss[note.kind])}
              contentClassName={noteTipCss}
            >
              {note.text}
            </Toggletip>
          ))}
        </div>
      </div>
      <MeasureCell label={t("label-points")} measure={row.points} isGray={isGray} />
      <MeasureCell label={t("exercises-attempted")} measure={row.exercises} isGray={isGray} />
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
            <p key={measure.srText}>
              <strong>{measure.countSentence}</strong> {measure.requirementSentence}
            </p>
          ))}
        </div>
        <ul className={keyCss} aria-hidden="true">
          {row.key.map(({ part, text }) => (
            <li key={part}>
              <span className={cx(swatchCss, swatchColorCss[part])} />
              {text}
            </li>
          ))}
        </ul>
        {row.notes.length > 0 && (
          <ul id={notesId} className={notesCss}>
            {row.notes.map((note) => (
              <li key={note.kind}>
                <span className={noteColorCss[note.kind]}>
                  <NoteIcon kind={note.kind} />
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

const NoteIcon: React.FC<{ kind: ChapterRowNote["kind"] }> = ({ kind }) => {
  const Icon = {
    pendingReview: Clock,
    notOpen: Padlock,
    closed: BlockProhibited,
    locked: Padlock,
  }[kind]
  return <Icon size={ICON_SIZE} aria-hidden="true" />
}

const MeasureCell: React.FC<{ label: string; measure: ChapterMeasure; isGray: boolean }> = ({
  label,
  measure,
  isGray,
}) => {
  const { t } = useTranslation()
  const percentageOf = (value: number) =>
    measure.max > 0 ? Math.min(100, Math.max(0, (value / measure.max) * 100)) : 0
  return (
    <div className={measureCss}>
      <span className={measureLabelCss} aria-hidden="true">
        {label}
      </span>
      <span className={cx(countCss, isGray && mutedCountCss)} aria-hidden="true">
        <strong>{measure.givenText}</strong> {t("progress-out-of-max", { max: measure.maxText })}
      </span>
      <span className={cx(barCss, isGray && grayBarCss)} aria-hidden="true">
        {measure.missingUntil !== null && (
          <span
            className={cx(
              missingZoneCss,
              css`
                width: ${percentageOf(measure.missingUntil)}%;
              `,
            )}
          />
        )}
        <span
          className={cx(
            fillCss,
            css`
              width: ${percentageOf(measure.given)}%;
            `,
          )}
        />
      </span>
      <VisuallyHidden elementType={INLINE_ELEMENT}>{measure.srText}</VisuallyHidden>
    </div>
  )
}

const colors = {
  fill: baseTheme.colors.green[600],
  track: baseTheme.colors.green[100],
  trackEdge: baseTheme.colors.green[300],
  missing: baseTheme.colors.yellow[300],
  missingEdge: baseTheme.colors.yellow[900],
  grayFill: baseTheme.colors.gray[300],
  grayTrack: baseTheme.colors.gray[100],
  text: baseTheme.colors.gray[700],
  mutedText: baseTheme.colors.gray[500],
  rule: "#e4eaee",
}

const blockCss = css`
  container-type: inline-size;
  text-align: start;
  max-width: 48rem;
  margin: 0 auto 2rem;
  color: ${colors.text};
`

const columnsCss = css`
  display: grid;
  grid-template-columns: minmax(0, 1.15fr) minmax(0, 1fr) minmax(0, 1fr) 1.5rem;
  gap: 6px 28px;
  align-items: end;

  ${NARROW} {
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
    gap: 10px 16px;
  }
`

const headerCss = css`
  padding: 0 10px 8px;
  font-weight: 500;
  color: ${colors.text};
  opacity: 0.8;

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
  padding: 13px 10px 16px;
  border-top: 2px solid ${colors.rule};

  &:last-child {
    border-bottom: 2px solid ${colors.rule};
  }

  ${NARROW} {
    padding: 13px 2px 16px;
  }
`

const compactCss = css`
  --chapter-bar-height: 10px;
  --chapter-count-size: 0.8125rem;
  max-width: none;
  margin: 0;
  font-size: 0.9375rem;

  .${headerCss} {
    padding-inline: 4px;
    font-size: 0.8125rem;
  }

  .${rowCss} {
    padding: 9px 4px 11px;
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
  color: ${baseTheme.colors.green[700]};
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
    --btn-icon-fg: ${baseTheme.colors.gray[600]};
    color: ${baseTheme.colors.gray[600]};
  `,
  notOpen: css`
    --btn-icon-fg: ${baseTheme.colors.blue[700]};
    color: ${baseTheme.colors.blue[700]};
  `,
  closed: css`
    --btn-icon-fg: ${baseTheme.colors.crimson[700]};
    color: ${baseTheme.colors.crimson[700]};
  `,
  locked: css`
    --btn-icon-fg: ${baseTheme.colors.gray[700]};
    color: ${baseTheme.colors.gray[700]};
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
  row-gap: 5px;
  min-width: 0;
`

const measureLabelCss = css`
  display: none;
  font-size: 0.8125rem;
  font-weight: 500;
  opacity: 0.8;

  ${NARROW} {
    display: block;
  }
`

const countCss = css`
  font-size: var(--chapter-count-size, 0.875rem);
  line-height: 1.2;
  font-variant-numeric: tabular-nums;
  white-space: nowrap;

  strong {
    font-weight: 600;
  }
`

const mutedCountCss = css`
  color: ${colors.mutedText};
`

const barCss = css`
  position: relative;
  display: block;
  height: ${BAR_HEIGHT};
  border-radius: ${BAR_HEIGHT};
  background: ${colors.track};
  overflow: hidden;

  @media (forced-colors: active) {
    border: 1px solid CanvasText;
    background: Canvas;
  }
`

const grayBarCss = css`
  background: ${colors.grayTrack};

  & > span {
    background: ${colors.grayFill};
  }

  @media (forced-colors: active) {
    & > span {
      background: GrayText;
    }
  }
`

const fillCss = css`
  position: absolute;
  inset-block: 0;
  inset-inline-start: 0;
  border-radius: ${BAR_HEIGHT};
  background: ${colors.fill};

  @media (forced-colors: active) {
    forced-color-adjust: none;
    background: Highlight;
  }
`

const missingZoneCss = css`
  position: absolute;
  inset-block: 0;
  inset-inline-start: 0;
  background: ${colors.missing};
  border-inline-end: 2px solid ${colors.missingEdge};

  @media (forced-colors: active) {
    forced-color-adjust: none;
    background: Canvas;
    border: 1px dashed CanvasText;
  }
`

const rowHelpCss = css`
  justify-self: end;
  align-self: center;

  ${NARROW} {
    position: absolute;
    inset-inline-end: 0;
    top: 11px;
  }
`

const ARROW_SIZE_PX = 12

const rowTipCss = css`
  position: absolute;
  inset-inline-end: 0;
  top: calc(100% - 4px);
  width: min(340px, 100%);
  display: grid;
  gap: 10px;
  font-weight: 500;

  &::before {
    content: "";
    position: absolute;
    top: -${ARROW_SIZE_PX / 2 + 1}px;
    /* Under the center of the 1.5rem "?" at the row's end. */
    inset-inline-end: calc(10px + 0.75rem - ${ARROW_SIZE_PX / 2}px);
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
  gap: 6px;
`

const keyCss = css`
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-wrap: wrap;
  gap: 3px 14px;
  font-size: 0.8125rem;

  li {
    display: flex;
    gap: 7px;
    align-items: center;
  }
`

const swatchCss = css`
  flex: none;
  display: inline-block;
  width: 16px;
  height: 10px;
  border-radius: 10px;

  @media (forced-colors: active) {
    forced-color-adjust: none;
    border: 1px solid CanvasText;
  }
`

const swatchColorCss: Record<ChapterBarPart, string> = {
  given: css`
    background: ${colors.fill};
    @media (forced-colors: active) {
      background: Highlight;
    }
  `,
  missing: css`
    background: ${colors.missing};
    box-shadow: inset 0 0 0 1.5px ${colors.missingEdge};
    @media (forced-colors: active) {
      background: Canvas;
      border-style: dashed;
      box-shadow: none;
    }
  `,
  rest: css`
    background: ${colors.track};
    box-shadow: inset 0 0 0 1px ${colors.trackEdge};
    @media (forced-colors: active) {
      background: Canvas;
      box-shadow: none;
    }
  `,
  grayGiven: css`
    background: ${colors.grayFill};
    @media (forced-colors: active) {
      background: GrayText;
    }
  `,
  grayRest: css`
    background: ${colors.grayTrack};
    box-shadow: inset 0 0 0 1px ${colors.grayFill};
    @media (forced-colors: active) {
      background: Canvas;
      box-shadow: none;
    }
  `,
}

const notesCss = css`
  list-style: none;
  margin: 0;
  padding: 0;
  display: grid;
  gap: 6px;

  li {
    display: flex;
    gap: 8px;
    align-items: flex-start;
  }

  svg {
    flex: none;
    margin-top: 2px;
  }
`
