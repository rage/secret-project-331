"use client"

import { css } from "@emotion/css"
import React from "react"

import type { ChapterCardText } from "@/components/course-progress/chapterCardText"

import CardDeadlineOverlay, { cardTopBandStyle } from "./CardDeadlineOverlay"
import CardOpensText from "./CardOpensText"
import ChapterCardBadges from "./ChapterCardBadges"

interface CardTopOverlayProps {
  open: boolean | undefined
  date: string | undefined
  time: string | undefined
  formattedDeadline: string | null
  formattedExerciseDeadline: string | null
  exerciseDeadlinesMultiple: boolean
  badges: ChapterCardText | null | undefined
  /** Distance from the card's top, left and right edges, such as the illustrated card's frame. */
  insetPx?: number
  /** Overrides the badges' margin. */
  badgesClassName?: string
}

/**
 * The opening and deadline bands over a chapter card's top, with the badges in the flow after
 * them so they never cover a band. It follows the card's content in the DOM so the title link
 * comes first in focus order, and lets clicks through to the link except on badges.
 */
const CardTopOverlay: React.FC<CardTopOverlayProps> = ({
  open,
  date,
  time,
  formattedDeadline,
  formattedExerciseDeadline,
  exerciseDeadlinesMultiple,
  badges,
  insetPx = 0,
  badgesClassName,
}) => {
  const hasBands = !open || formattedDeadline !== null || formattedExerciseDeadline !== null
  if (!hasBands && !badges) {
    return null
  }
  return (
    <div
      className={css`
        position: absolute;
        top: ${insetPx}px;
        left: ${insetPx}px;
        right: ${insetPx}px;
        /* Above the title link's covering ::after (100) so the badges stay pressable. */
        z-index: 102;
        display: flex;
        flex-direction: column;
        pointer-events: none;
      `}
    >
      {!open && (
        <div className={cardTopBandStyle}>
          <CardOpensText open={open} date={date} time={time} />
        </div>
      )}
      <CardDeadlineOverlay
        formattedDeadline={formattedDeadline}
        formattedExerciseDeadline={formattedExerciseDeadline}
        exerciseDeadlinesMultiple={exerciseDeadlinesMultiple}
      />
      {badges && <ChapterCardBadges text={badges} className={badgesClassName} />}
    </div>
  )
}

export default CardTopOverlay
