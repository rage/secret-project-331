"use client"

import { css, cx } from "@emotion/css"
import React from "react"

export interface TagProps {
  icon?: React.ReactNode
  children: React.ReactNode
  className?: string
  "data-testid"?: string | undefined
}

const rootCss = css`
  display: inline-flex;
  align-items: center;
  /* Grid defaults an item to justify-self: stretch, pulling a pill out to the whole column. */
  justify-self: start;
  gap: var(--space-2);
  padding: var(--space-1) var(--space-3);
  border: 1px solid var(--border-raised);
  border-radius: 999px;
  background: var(--surface-card);
  color: var(--color-gray-600);
  font-size: var(--font-size-1);
  font-weight: 500;
  line-height: 1.4;
  white-space: nowrap;
`

const iconCss = css`
  display: inline-flex;
  align-items: center;
  font-size: 0.9em;
`

/**
 * A quiet label for a fact about the thing it sits on, such as "Old version of the platform". It
 * has no tone because a fact is not a state: use `Badge` for a status and `Chip` for a filter
 * value the user can remove.
 */
export const Tag: React.FC<TagProps> = ({
  icon,
  children,
  className,
  "data-testid": dataTestId,
}) => (
  <span className={cx(rootCss, className)} data-testid={dataTestId}>
    {icon ? (
      <span className={iconCss} aria-hidden="true">
        {icon}
      </span>
    ) : null}
    {children}
  </span>
)
