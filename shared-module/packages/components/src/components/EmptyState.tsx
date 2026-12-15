"use client"

import { css, cx } from "@emotion/css"
import React from "react"

/**
 * `block` centers an optional icon, a title and a hint in the space the content would fill.
 * `inline` is one start-aligned line of secondary text, for an empty part of a panel or table.
 */
export type EmptyStateLayout = "block" | "inline"

const rootCss = css`
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: var(--space-3);
  padding: var(--space-6) var(--space-4);
  text-align: center;
  color: var(--empty-state-fg);
`

const rootInlineCss = css`
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: var(--space-1) var(--space-3);
  padding: var(--space-2) 0;
  color: var(--empty-state-fg);
  font-size: var(--font-size-1);
`

const iconCss = css`
  font-size: var(--font-size-5);
  color: var(--empty-state-icon-fg);
  line-height: 1;
`

const titleCss = css`
  margin: 0;
  font-size: var(--font-size-3);
  font-weight: 600;
  color: var(--empty-state-title-fg);
`

const hintCss = css`
  margin: 0;
  max-width: 48ch;
`

const inlineTextCss = css`
  margin: 0;
`

export interface EmptyStateProps {
  /** What is missing, e.g. "No checks with this status." */
  title: React.ReactNode
  /** What the reader can do about it, or why it is empty. */
  hint?: React.ReactNode
  /** e.g. a `Button` or `Link` that resolves the empty state — "Clear filters", "Add a link". */
  action?: React.ReactNode
  /** A decorative glyph above the title; not shown in the `inline` layout. */
  icon?: React.ReactNode
  /** Defaults to `block`. */
  layout?: EmptyStateLayout
  className?: string
  "data-testid"?: string
}

/**
 * Placeholder for a table, list, or section with nothing to show.
 *
 * @example
 * <EmptyState layout="inline" title="No open problems on AYTKT21018." />
 */
export const EmptyState: React.FC<EmptyStateProps> = ({
  title,
  hint,
  action,
  icon,
  layout = "block",
  className,
  "data-testid": dataTestId,
}) => {
  if (layout === "inline") {
    return (
      <div className={cx(rootInlineCss, className)} data-testid={dataTestId}>
        <p className={inlineTextCss}>{title}</p>
        {hint ? <p className={inlineTextCss}>{hint}</p> : null}
        {action ? <div>{action}</div> : null}
      </div>
    )
  }
  return (
    <div className={cx(rootCss, className)} data-testid={dataTestId}>
      {icon ? (
        <span className={iconCss} aria-hidden="true">
          {icon}
        </span>
      ) : null}
      <p className={titleCss}>{title}</p>
      {hint ? <p className={hintCss}>{hint}</p> : null}
      {action ? <div>{action}</div> : null}
    </div>
  )
}
