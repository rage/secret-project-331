"use client"

import { css, cx } from "@emotion/css"
import React from "react"

import { atLeast } from "../styles/breakpoints"

export type FormSectionHeadingLevel = 2 | 3 | 4

export interface FormSectionProps {
  /**
   * Leave unset when the section's first field already asks the question, e.g. a `RadioGroup`
   * whose label is `questionLegendCss`-styled; a second heading would repeat it.
   */
  title?: React.ReactNode
  description?: React.ReactNode
  /**
   * Content at the end of the title row, such as a link to where the section's data comes from.
   * Shown only with a `title`; wraps under it on a narrow row.
   */
  aside?: React.ReactNode
  /** Defaults to 3. Pick the level that continues the page's outline. */
  headingLevel?: FormSectionHeadingLevel
  children: React.ReactNode
  className?: string
  "data-testid"?: string | undefined
}

const rootCss = css`
  padding: var(--space-4-5) 0;
  border-top: 1px solid var(--form-section-rule);

  ${atLeast("sm")} {
    padding: var(--space-5) 0;
  }

  &:last-child {
    padding-bottom: 0;
  }
`

const titleRowCss = css`
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  justify-content: space-between;
  gap: var(--space-2) var(--space-4);
  margin: 0 0 var(--space-3-5);
`

/** The section title's style, for a heading of the same weight nested inside a section. */
export const formSectionTitleCss = css`
  margin: 0 0 var(--space-3-5);
  color: var(--form-section-title-fg);
  font-size: var(--font-size-2);
  font-weight: 600;
  line-height: 1.3;
`

const descriptionCss = css`
  max-width: 68ch;
  margin: calc(var(--space-3-5) * -0.5) 0 var(--space-3-5);
  color: var(--form-section-description-fg);
  font-size: var(--font-size-1);
`

const titleInRowCss = css`
  margin: 0;
`

/**
 * One band of a long form, set off from the previous band by a hairline. A group named by its
 * title, not a landmark: a table inside usually carries the same name, and two regions with one
 * name fail landmark-unique.
 *
 * @example
 * <FormSection
 *   title={t("people-on-the-enrollment-list")}
 *   description={t("closest-match-first")}
 *   aside={<Link href={enrollmentsUrl} target="_blank">{t("enrollments")}</Link>}
 * >
 *   <Table … />
 * </FormSection>
 */
export const FormSection: React.FC<FormSectionProps> = ({
  title,
  description,
  aside,
  headingLevel = 3,
  children,
  className,
  "data-testid": dataTestId,
}) => {
  const titleId = React.useId()
  const Heading = `h${headingLevel}` as const

  return (
    <section
      role="group"
      className={cx(rootCss, className)}
      aria-labelledby={title ? titleId : undefined}
      data-testid={dataTestId}
    >
      {title && aside !== undefined ? (
        <div className={titleRowCss}>
          <Heading id={titleId} className={cx(formSectionTitleCss, titleInRowCss)}>
            {title}
          </Heading>
          {aside}
        </div>
      ) : title ? (
        <Heading id={titleId} className={formSectionTitleCss}>
          {title}
        </Heading>
      ) : null}
      {description ? <p className={descriptionCss}>{description}</p> : null}
      {children}
    </section>
  )
}
