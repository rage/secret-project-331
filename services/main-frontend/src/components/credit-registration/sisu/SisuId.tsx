"use client"

import { css } from "@emotion/css"
import React from "react"

import { CopyButton } from "@/shared-module/components"

const idCss = css`
  display: inline-flex;
  align-items: center;
  gap: var(--space-1);
  min-width: 0;
  overflow-wrap: anywhere;
`

/** Ids longer than this show their start and end only; the full id is copied and in `title`. */
const MAX_SHOWN_LENGTH = 15
const SHOWN_START = 8
const SHOWN_END = 6
const ELLIPSIS = "…"

/** A Sisu id in body text with a copy button. `isShortened` middle-truncates a long one. */
const SisuId: React.FC<{ id: string; copyLabel: string; isShortened?: boolean }> = ({
  id,
  copyLabel,
  isShortened = false,
}) => {
  const isCut = isShortened && id.length > MAX_SHOWN_LENGTH
  return (
    <span className={idCss}>
      <span title={isCut ? id : undefined}>
        {isCut ? `${id.slice(0, SHOWN_START)}${ELLIPSIS}${id.slice(-SHOWN_END)}` : id}
      </span>
      <CopyButton value={id} label={copyLabel} />
    </span>
  )
}

export default SisuId
