"use client"

import { css, cx } from "@emotion/css"
import { BlockProhibited, CheckCircle, Clock, Padlock } from "@vectopus/atlas-icons-react"
import React from "react"
import { VisuallyHidden } from "react-aria"

import type { ChapterCardText } from "@/components/course-progress/chapterCardText"
import type { ChapterRowNote } from "@/components/course-progress/chapterRowText"
import { INLINE_ELEMENT } from "@/components/course-progress/progressTheme"
import { Toggletip } from "@/shared-module/components"

const ICON_SIZE = 16
const POINTS_SEPARATOR = " / "
const TIP_GAP_PX = 10
const ARROW_SIZE_PX = 12
const DARK = "#0A0F17"

export interface ChapterCardBadgesProps {
  text: ChapterCardText
  /** Sets the badges' inset to the card's frame, such as the illustrated card's padding. */
  className?: string
}

/**
 * A chapter card's badges, each a toggletip: access, then a pending review, then the points pill,
 * which is always last so it sits in the same corner on every card. Renders nothing when empty.
 */
const ChapterCardBadges: React.FC<ChapterCardBadgesProps> = ({ text, className }) => {
  if (text.notes.length === 0 && text.points === null) {
    return null
  }
  const points = text.points
  const pointsFigure = points && (
    <>
      {points.givenText}
      {POINTS_SEPARATOR}
      {points.maxText}
    </>
  )
  return (
    <div className={cx(badgesCss, className)}>
      {text.notes.map((note) => (
        <Toggletip
          key={note.kind}
          aria-label={note.label}
          trigger={
            <span className={badgeContentCss}>
              <NoteIcon kind={note.kind} />
              {note.kind !== "pendingReview" && note.label}
            </span>
          }
          triggerClassName={cx(badgeCss, note.kind === "pendingReview" && roundBadgeCss)}
          contentClassName={tipCss}
        >
          {note.text}
        </Toggletip>
      ))}
      {points?.requirement ? (
        <Toggletip
          aria-label={points.label}
          trigger={
            <span className={badgeContentCss}>
              {points.requirement.isMet && <CheckCircle size={ICON_SIZE} aria-hidden="true" />}
              {pointsFigure}
            </span>
          }
          triggerClassName={badgeCss}
          contentClassName={tipCss}
        >
          <strong>{points.requirement.countSentence}</strong>{" "}
          {points.requirement.sentences.join(" ")}
        </Toggletip>
      ) : (
        points && (
          <span className={cx(badgeCss, plainBadgeCss)}>
            <span aria-hidden="true">{pointsFigure}</span>
            <VisuallyHidden elementType={INLINE_ELEMENT}>{points.label}</VisuallyHidden>
          </span>
        )
      )}
    </div>
  )
}

export default ChapterCardBadges

const NoteIcon: React.FC<{ kind: ChapterRowNote["kind"] }> = ({ kind }) => {
  const Icon = {
    pendingReview: Clock,
    notOpen: Padlock,
    closed: BlockProhibited,
    locked: Padlock,
  }[kind]
  return <Icon size={ICON_SIZE} aria-hidden="true" />
}

const badgesCss = css`
  position: absolute;
  top: 1rem;
  right: 1rem;
  /* Above the title link's covering ::after (100) so the badges stay pressable. */
  z-index: 102;
  display: flex;
  flex-wrap: wrap;
  justify-content: flex-end;
  align-items: center;
  gap: 6px;
  max-width: calc(100% - 2rem);
`

const badgeCss = css`
  --btn-icon-bg: rgb(10 15 23 / 82%);
  --btn-icon-bg-hover: ${DARK};
  --btn-icon-bg-pressed: ${DARK};
  --btn-icon-fg: #fff;
  --btn-icon-fg-hover: #fff;
  --btn-icon-fg-pressed: #fff;
  --btn-icon-border: rgb(255 255 255 / 60%);
  --btn-icon-border-hover: rgb(255 255 255 / 60%);

  display: inline-flex;
  align-items: center;
  gap: 6px;
  height: auto;
  min-height: 32px;
  padding: 0.35rem 0.55rem;
  border: 1px solid var(--btn-icon-border);
  border-radius: 0.5rem;
  background: var(--btn-icon-bg);
  color: var(--btn-icon-fg);
  font-size: 0.875rem;
  font-weight: 600;
  line-height: 1.3;
  white-space: nowrap;

  &[aria-expanded="true"] {
    background: ${DARK};
  }

  /* The tip's arrow, drawn by the badge so it points at this badge's center. */
  &[aria-expanded="true"]::after {
    content: "";
    position: absolute;
    top: calc(100% + ${TIP_GAP_PX - ARROW_SIZE_PX / 2}px);
    left: calc(50% - ${ARROW_SIZE_PX / 2}px);
    z-index: 31;
    width: ${ARROW_SIZE_PX}px;
    height: ${ARROW_SIZE_PX}px;
    background: var(--color-white, #fff);
    border-top: 1px solid var(--color-gray-400);
    border-left: 1px solid var(--color-gray-400);
    transform: rotate(45deg);
  }

  &:focus-visible:not(:disabled) {
    outline: 2px solid #fff;
    outline-offset: 2px;
    box-shadow:
      0 0 0 2px ${DARK},
      0 0 0 6px ${DARK};
  }

  @media (forced-colors: active) {
    border-color: CanvasText;

    &:focus-visible:not(:disabled) {
      outline-color: Highlight;
    }

    &[aria-expanded="true"]::after {
      border-color: CanvasText;
    }
  }
`

const badgeContentCss = css`
  display: inline-flex;
  align-items: center;
  gap: 6px;
`

const roundBadgeCss = css`
  width: 34px;
  height: 34px;
  min-height: 0;
  padding: 0;
  justify-content: center;
  border-radius: 50%;
`

const plainBadgeCss = css`
  position: relative;
`

const tipCss = css`
  position: absolute;
  top: calc(100% + ${TIP_GAP_PX}px);
  right: 0;
  width: max-content;
  max-width: min(250px, calc(100vw - 4rem));
  font-weight: 400;
  white-space: normal;

  strong {
    font-weight: 700;
  }
`
