"use client"

import { css, cx } from "@emotion/css"
import React from "react"

import { includeIf } from "../lib/utils/nullability"

export type BadgeTone = "neutral" | "info" | "success" | "warning" | "danger"

/** `compact` is for a badge that is the content of a dense table cell rather than a chip in a row. */
export type BadgeSize = "default" | "compact"

export interface BadgeProps {
  /** Semantic tone. Color alone never carries meaning — pair with text (ideally an icon). */
  tone?: BadgeTone
  /** Defaults to `default`. */
  size?: BadgeSize
  /** A decorative glyph before the text; hidden from assistive tech. */
  icon?: React.ReactNode
  /** The status text. */
  children: React.ReactNode
  className?: string
  /** Optional hover-only text. Not reachable on touch and not announced — use `description` for anything the reader needs rather than a nicety. */
  title?: string
  /**
   * Visible explanation rendered under the badge and linked to it via `aria-describedby`, e.g. a
   * pause reason or what a count means. Prefer this over `title` for anything load-bearing.
   */
  description?: React.ReactNode
  "data-testid"?: string | undefined
}

// Tinted chips: pale ground, darker border, dark text. Warning carries its hue in the ground and
// border only, because the yellow ramp is not contrast-safe as text.
const toneCss: Record<BadgeTone, string> = {
  neutral: css`
    background: var(--badge-neutral-surface);
    border-color: var(--badge-neutral-border);
    color: var(--badge-neutral-fg);
  `,
  info: css`
    background: var(--badge-info-surface);
    border-color: var(--badge-info-border);
    color: var(--badge-info-fg);
  `,
  success: css`
    background: var(--badge-success-surface);
    border-color: var(--badge-success-border);
    color: var(--badge-success-fg);
  `,
  warning: css`
    background: var(--badge-warning-surface);
    border-color: var(--badge-warning-border);
    color: var(--badge-warning-fg);
  `,
  danger: css`
    background: var(--badge-danger-surface);
    border-color: var(--badge-danger-border);
    color: var(--badge-danger-fg);
  `,
}

const rootCss = css`
  display: inline-flex;
  align-items: flex-start;
  /* Grid defaults an item to justify-self: stretch, pulling a pill out to the whole column. */
  justify-self: start;
  gap: var(--space-2);
  padding: var(--space-1) var(--space-3);
  border: 1px solid transparent;
  border-radius: var(--radius-full);
  font-size: var(--font-size-1);
  font-weight: 600;
  line-height: 1.2;
  /* A pill that wraps inside its own outline reads as broken; let the row it sits in wrap instead. */
  white-space: nowrap;
`

const compactCss = css`
  gap: var(--space-1);
  padding: 0 var(--space-2);
`

const iconCss = css`
  display: inline-flex;
  align-items: center;
  font-size: 0.9em;
`

const wrapCss = css`
  display: inline-flex;
  flex-direction: column;
  align-items: flex-start;
  justify-self: start;
  gap: var(--space-1);
`

const descriptionCss = css`
  font-size: var(--font-size-1);
  font-weight: 400;
  color: var(--badge-description-fg);
`

/**
 * Status pill. Statuses only: a count or a plain fact reads better as text than as a chip.
 *
 * @example
 * <Badge tone="warning" size="compact">1 problem</Badge>
 */
export const Badge: React.FC<BadgeProps> = ({
  tone = "neutral",
  size = "default",
  icon,
  children,
  className,
  title,
  description,
  "data-testid": dataTestId,
}) => {
  const descriptionId = React.useId()

  const pill = (
    <span
      className={cx(
        rootCss,
        toneCss[tone],
        size === "compact" && compactCss,
        !description && className,
      )}
      title={title}
      data-testid={dataTestId}
      {...includeIf(description, { "aria-describedby": descriptionId })}
    >
      {icon ? (
        <span className={iconCss} aria-hidden="true">
          {icon}
        </span>
      ) : null}
      {children}
    </span>
  )

  if (!description) {
    return pill
  }

  return (
    <span className={cx(wrapCss, className)}>
      {pill}
      <span id={descriptionId} className={descriptionCss}>
        {description}
      </span>
    </span>
  )
}
