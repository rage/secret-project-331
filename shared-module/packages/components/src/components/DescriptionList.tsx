"use client"

import { css, cx } from "@emotion/css"
import React from "react"

export interface DescriptionListItem {
  /** The term. */
  label: React.ReactNode
  /** The detail. */
  value: React.ReactNode
  /** A muted line under `value` that qualifies it, e.g. dates behind a count. */
  secondary?: React.ReactNode
  /**
   * Links or small actions about this item, right-aligned at the end of its row. They wrap under
   * the value when the row is too narrow for both.
   */
  aside?: React.ReactNode
}

/** A titled group of items, such as "Student" and "Course" in one panel. */
export interface DescriptionListSection {
  /** The group's heading. */
  label: React.ReactNode
  items: DescriptionListItem[]
}

/**
 * `inline` puts each term beside its detail in two aligned columns, `stacked` puts the detail under
 * the term, and `row` runs the pairs one after another in a wrapping line, for a few short facts.
 */
export type DescriptionListLayout = "inline" | "stacked" | "row"

/** `compact` sets details at 14px instead of 16px, for a dense panel or a table's detail row. */
export type DescriptionListSize = "default" | "compact"

type DescriptionListContent =
  | {
      /** The term and detail pairs. */
      items: DescriptionListItem[]
      sections?: undefined
      sectionHeadingLevel?: undefined
    }
  | {
      items?: undefined
      /** Groups rendered one after another, each a heading over its own list. */
      sections: DescriptionListSection[]
      /** Heading level of the section labels, to fit the outline they sit in. Defaults to 3. */
      sectionHeadingLevel?: 2 | 3 | 4 | 5 | 6
    }

export type DescriptionListProps = DescriptionListContent & {
  /** Defaults to `inline`. */
  layout?: DescriptionListLayout
  /** Defaults to `default`. */
  size?: DescriptionListSize
  className?: string
  "data-testid"?: string | undefined
}

/** Below this the label column eats the value column, so the inline layout stacks instead. */
const STACK_BELOW = "30rem"

const rootInlineCss = css`
  display: grid;
  /* minmax(0, …) on both: without it the longest unwrapped label sets the label column and a long
     unbroken value (a masked address, an id) overflows the value column. */
  grid-template-columns: minmax(0, max-content) minmax(0, 1fr);
  gap: var(--space-2) var(--space-4);
  /* The label is smaller than its value; top-aligned, it would sit above the value's line. */
  align-items: baseline;
  margin: 0;

  @media (max-width: ${STACK_BELOW}) {
    grid-template-columns: minmax(0, 1fr);
    gap: var(--space-3);
  }
`

const rootStackedCss = css`
  display: grid;
  gap: var(--space-3);
  margin: 0;
`

const rootRowCss = css`
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: var(--space-2) var(--space-4-5);
  margin: 0;
`

const compactCss = css`
  --description-list-label-size: var(--font-size-0);
  --description-list-value-size: var(--font-size-1);
  row-gap: var(--space-2);
`

const inlineItemCss = css`
  display: contents;

  @media (max-width: ${STACK_BELOW}) {
    display: grid;
    gap: var(--space-1);
  }
`

const rowItemCss = css`
  display: inline-flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: var(--space-2);
  min-width: 0;
`

const dtCss = css`
  color: var(--description-list-label-fg);
  font-size: var(--description-list-label-size, var(--font-size-1));
  font-weight: 500;
`

const ddCss = css`
  margin: 0;
  min-width: 0;
  color: var(--description-list-value-fg);
  font-size: var(--description-list-value-size, var(--font-size-2));
  overflow-wrap: anywhere;
`

const ddWithAsideCss = css`
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: var(--space-1) var(--space-4);
`

const valueWithAsideCss = css`
  flex: 1 1 auto;
  min-width: 0;
`

const asideCss = css`
  display: inline-flex;
  flex-wrap: wrap;
  gap: var(--space-3-5);
  margin-inline-start: auto;
  font-size: var(--font-size-1);
`

const secondaryCss = css`
  display: block;
  color: var(--description-list-secondary-fg);
  font-size: var(--font-size-1);
`

const sectionsCss = css`
  display: grid;
  gap: var(--space-4-5);
`

const sectionCss = css`
  display: grid;
  gap: var(--space-3);
  min-width: 0;
`

const sectionLabelCss = css`
  margin: 0;
  color: var(--description-list-section-fg);
  font-size: var(--font-size-1);
  font-weight: 600;
  line-height: 1.3;
`

const rootCss: Record<DescriptionListLayout, string> = {
  inline: rootInlineCss,
  stacked: rootStackedCss,
  row: rootRowCss,
}

const itemCss: Record<DescriptionListLayout, string | undefined> = {
  inline: inlineItemCss,
  stacked: undefined,
  row: rowItemCss,
}

const List: React.FC<{
  items: DescriptionListItem[]
  layout: DescriptionListLayout
  size: DescriptionListSize
  className?: string | undefined
  "data-testid"?: string | undefined
}> = ({ items, layout, size, className, "data-testid": dataTestId }) => (
  <dl
    className={cx(rootCss[layout], size === "compact" && compactCss, className)}
    data-testid={dataTestId}
  >
    {items.map((item, i) => {
      const secondary = item.secondary ? (
        <span className={secondaryCss}>{item.secondary}</span>
      ) : null
      return (
        <div key={i} className={itemCss[layout]}>
          <dt className={dtCss}>{item.label}</dt>
          {item.aside ? (
            <dd className={cx(ddCss, ddWithAsideCss)}>
              <span className={valueWithAsideCss}>
                {item.value}
                {secondary}
              </span>
              <span className={asideCss}>{item.aside}</span>
            </dd>
          ) : (
            <dd className={ddCss}>
              {item.value}
              {secondary}
            </dd>
          )}
        </div>
      )
    })}
  </dl>
)

/**
 * Semantic key/value list (`<dl>`); associates each label with its value for assistive tech. Use
 * instead of `<p>label: value</p>` rows.
 *
 * @example
 * <DescriptionList
 *   size="compact"
 *   sections={[
 *     { label: "Student", items: [{ label: "Sisu person", value: personId, aside: <Link …>Attainments</Link> }] },
 *   ]}
 * />
 */
export const DescriptionList: React.FC<DescriptionListProps> = ({
  items,
  sections,
  sectionHeadingLevel = 3,
  layout = "inline",
  size = "default",
  className,
  "data-testid": dataTestId,
}) => {
  if (sections === undefined) {
    return (
      <List
        items={items}
        layout={layout}
        size={size}
        className={className}
        data-testid={dataTestId}
      />
    )
  }
  const Heading = `h${sectionHeadingLevel}` as const
  return (
    <div className={cx(sectionsCss, className)} data-testid={dataTestId}>
      {sections.map((section, i) => (
        <div key={i} className={sectionCss}>
          <Heading className={sectionLabelCss}>{section.label}</Heading>
          <List items={section.items} layout={layout} size={size} />
        </div>
      ))}
    </div>
  )
}
