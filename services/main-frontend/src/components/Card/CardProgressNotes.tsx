"use client"

import { css } from "@emotion/css"
import React from "react"

import RequirementBar from "@/components/course-progress/RequirementBar"
import { baseTheme } from "@/shared-module/common/styles"

import type { CardExtraProps } from "."

interface CardProgressNotesProps {
  notes: string[]
  requirementBar: NonNullable<CardExtraProps["requirementBar"]> | null
  /** True on the coloured simple card, false on the white illustration card. */
  isOnColour: boolean
}

const TRANSLUCENT_WHITE = "rgba(255, 255, 255, 0.35)"

const ON_COLOUR = {
  text: baseTheme.colors.clear[50],
  track: TRANSLUCENT_WHITE,
  fill: baseTheme.colors.clear[50],
}

const ON_WHITE = {
  text: baseTheme.colors.gray[700],
  track: baseTheme.colors.gray[100],
  fill: baseTheme.colors.green[600],
}

/** The student's standing under a chapter card's title. */
const CardProgressNotes: React.FC<CardProgressNotesProps> = ({
  notes,
  requirementBar,
  isOnColour,
}) => {
  if (notes.length === 0 && !requirementBar) {
    return null
  }
  const colors = isOnColour ? ON_COLOUR : ON_WHITE

  return (
    <div
      className={css`
        position: relative;
        z-index: 20;
        display: grid;
        gap: 0.5rem;
        margin-top: 0.75rem;
        color: ${colors.text};
        font-size: 0.875rem;
        line-height: 1.4;
      `}
    >
      {requirementBar && (
        <RequirementBar {...requirementBar} trackColor={colors.track} fillColor={colors.fill} />
      )}
      {notes.map((note) => (
        <p
          key={note}
          className={css`
            margin: 0;
          `}
        >
          {note}
        </p>
      ))}
    </div>
  )
}

export default CardProgressNotes
