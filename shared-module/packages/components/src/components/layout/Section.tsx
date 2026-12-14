"use client"

import { css, cx } from "@emotion/css"
import React from "react"
import { VisuallyHidden } from "react-aria"

import { metaCss, sectionHeadingCss, subheadingCss } from "../../styles/typography"

export type SectionHeadingLevel = 2 | 3 | 4

export interface SectionProps extends Omit<React.HTMLAttributes<HTMLElement>, "title"> {
  title: React.ReactNode
  /** Defaults to 2. Pick the level that continues the page's outline. */
  headingLevel?: SectionHeadingLevel
  /** Id for the heading, for content that names itself by it. Generated when omitted. */
  headingId?: string
  /** How many things the section holds, shown muted beside the title. */
  count?: number | string
  /**
   * What a screen reader hears instead of the bare count, e.g. "3 courses".
   */
  countLabel?: string
  /** Controls at the far end of the heading row. */
  actions?: React.ReactNode
  /** A line under the heading that says what the section is for. */
  description?: React.ReactNode
  children?: React.ReactNode
}

const rootCss = css`
  display: grid;
  gap: var(--section-content-gap);

  > * {
    min-width: 0;
  }
`

const headerCss = css`
  display: grid;
  gap: var(--space-2);
`

const headingRowCss = css`
  display: flex;
  flex-wrap: wrap;
  gap: var(--space-3) var(--space-4);
  align-items: center;
  justify-content: space-between;
`

const headingCss = css`
  display: flex;
  flex-wrap: wrap;
  gap: var(--space-3);
  align-items: baseline;
`

const countCss = css`
  color: var(--text-muted);
  font-size: var(--type-body-size);
  font-weight: var(--type-body-weight);
  font-variant-numeric: tabular-nums;
`

/**
 * A titled part of a page: a region named by its heading, with the section's spacing between the
 * heading and the content.
 *
 * The region's name is the title alone; the count is read with the heading. A bordered section is
 * a `Card`.
 */
export const Section: React.FC<SectionProps> = ({
  title,
  headingLevel = 2,
  headingId,
  count,
  countLabel,
  actions,
  description,
  children,
  className,
  ...rest
}) => {
  const generatedId = React.useId()
  const titleId = headingId ?? generatedId
  const Heading = `h${headingLevel}` as const
  const hasCount = count !== undefined

  return (
    <section {...rest} className={cx(rootCss, className)} aria-labelledby={titleId}>
      <div className={headerCss}>
        <div className={headingRowCss}>
          <Heading
            className={cx(headingCss, headingLevel === 2 ? sectionHeadingCss : subheadingCss)}
          >
            <span id={titleId}>{title}</span>
            {hasCount ? (
              <span className={countCss}>
                <span aria-hidden={countLabel ? true : undefined}>{count}</span>
                {countLabel ? <VisuallyHidden>{countLabel}</VisuallyHidden> : null}
              </span>
            ) : null}
          </Heading>
          {actions}
        </div>
        {description ? <p className={metaCss}>{description}</p> : null}
      </div>
      {children}
    </section>
  )
}
