"use client"

import { css } from "@emotion/css"
import { ExclamationTriangle } from "@vectopus/atlas-icons-react"
import React from "react"

const ICON_SIZE_PX = 16

const iconCss = css`
  display: inline-flex;
  color: var(--status-danger-fg);
`

/**
 * The one mark for a problem row, beside text that already says so; hidden from assistive tech.
 * `StatusText tone="problem"` draws the same glyph where the state is the text itself.
 */
const ProblemIcon: React.FC = () => (
  <span className={iconCss} aria-hidden="true">
    <ExclamationTriangle size={ICON_SIZE_PX} />
  </span>
)

export default ProblemIcon
