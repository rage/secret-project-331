"use client"

import { css, cx } from "@emotion/css"
import { ExclamationTriangle } from "@vectopus/atlas-icons-react"
import React from "react"

/** `neutral` is a plain state such as "OK" or "Not started"; `problem` is one someone has to act on. */
export type StatusTextTone = "neutral" | "problem"

export interface StatusTextProps {
  /** Defaults to `neutral`. */
  tone?: StatusTextTone
  /** The status in words; the text alone carries the meaning, the icon only marks it. */
  children: React.ReactNode
  className?: string
  "data-testid"?: string | undefined
}

const ICON_SIZE_PX = 16

const rootCss = css`
  display: inline-flex;
  align-items: flex-start;
  gap: var(--space-2);
`

const toneCss: Record<StatusTextTone, string> = {
  neutral: css`
    color: var(--status-text-neutral-fg);
  `,
  problem: css`
    color: var(--status-text-problem-fg);
  `,
}

const iconCss = css`
  display: inline-flex;
  flex: none;
  /* Centers the glyph on the first line of text, whatever font size the context sets. */
  margin-block-start: calc((1lh - ${ICON_SIZE_PX}px) / 2);
  color: var(--status-text-problem-icon);
`

/**
 * A state in a table cell or a fact line, set as text rather than as a badge. Takes the font size
 * of its context.
 *
 * @example
 * <StatusText tone="problem">Could not connect</StatusText>
 */
export const StatusText: React.FC<StatusTextProps> = ({
  tone = "neutral",
  children,
  className,
  "data-testid": dataTestId,
}) => (
  <span className={cx(rootCss, toneCss[tone], className)} data-testid={dataTestId}>
    {tone === "problem" ? (
      <span className={iconCss} aria-hidden="true">
        <ExclamationTriangle size={ICON_SIZE_PX} />
      </span>
    ) : null}
    <span>{children}</span>
  </span>
)
