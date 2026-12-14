"use client"

import { css, cx } from "@emotion/css"
import { ExclamationTriangle } from "@vectopus/atlas-icons-react"
import React from "react"

import { below } from "../styles/breakpoints"
import { cardTitleCss, pageTitleCss, subheadingCss } from "../styles/typography"

/**
 * - `content`: the default bordered box.
 * - `emphasized`: lifted off the page, its heading in a tinted band. For the few cards a page
 *   is about.
 * - `danger`: holds something destructive or broken.
 * - `compact`: tighter padding, for a repeated item or a form that appears on demand.
 */
export type CardVariant = "content" | "emphasized" | "danger" | "compact"

export type CardHeadingLevel = 1 | 2 | 3 | 4

export type CardBodyLayout = "padded" | "banded" | "flush"

export type CardElement = "div" | "section" | "article" | "li" | "form"

export interface CardProps extends Omit<React.HTMLAttributes<HTMLElement>, "title"> {
  /** Defaults to `content`. */
  variant?: CardVariant
  /** Rendered as a heading. A titled card is a region named by it. */
  title?: React.ReactNode
  /** Defaults to 2. Pick the level that continues the page's outline. */
  headingLevel?: CardHeadingLevel
  /** Id for the heading, for content that names itself by it. Generated when omitted. */
  headingId?: string
  /** Controls at the far end of the title row. */
  actions?: React.ReactNode
  /**
   * More heading content under the title row, such as facts about the card's subject. Without
   * `title` it is the whole heading; give the card an accessible name yourself then.
   */
  header?: React.ReactNode
  /** For the heading area, e.g. a different band tint on an `emphasized` card. */
  headerClassName?: string | undefined
  /**
   * How the body lays out its children. Defaults to `padded`.
   * - `padded`: one padded stack.
   * - `banded`: each direct child is a full-width band, padded and ruled off from the one above.
   * - `flush`: no padding or gap, for content that brings its own edges: a ruled list, a table.
   */
  bodyLayout?: CardBodyLayout
  /** Defaults to `section` with a `title`, `div` without. */
  as?: CardElement
  ref?: React.Ref<HTMLElement>
  children?: React.ReactNode
}

const rootCss = css`
  display: grid;
  border: 1px solid var(--border-card);
  border-radius: var(--surface-radius);
  background: var(--surface-card);
  --card-inset: var(--card-padding);
  --card-stack-gap: var(--card-gap);

  /* No overflow clipping: it would cut the focus ring of a control at the card's edge. */
  > * {
    min-width: 0;
  }

  ${below("sm")} {
    --card-inset: var(--card-padding-compact);
  }
`

const compactCss = css`
  --card-inset: var(--card-padding-compact);
  --card-stack-gap: var(--card-gap-compact);
`

const dangerCss = css`
  border-color: var(--tone-danger-border);
  /* A second cue beside the title's icon; the border color alone would rest on hue. */
  border-inline-start-width: var(--space-2);
`

const emphasizedCss = css`
  border-color: var(--border-raised);
  background: var(--surface-raised);
  box-shadow: var(--elevation-raised);
`

const headerCss = css`
  display: grid;
  gap: var(--space-2);
  padding: var(--card-inset) var(--card-inset) 0;

  > * {
    min-width: 0;
  }

  &:last-child {
    padding-bottom: var(--card-inset);
  }
`

const bandCss = css`
  padding-block: var(--space-4);
  /* The band rounds its own corners because the card does not clip. */
  border-radius: calc(var(--surface-radius) - 1px) calc(var(--surface-radius) - 1px) 0 0;
  border-bottom: 1px solid var(--border-emphasis);
  background: var(--surface-emphasis);

  &:last-child {
    padding-bottom: var(--space-4);
    border-bottom: none;
    border-radius: calc(var(--surface-radius) - 1px);
  }
`

const titleRowCss = css`
  display: flex;
  flex-wrap: wrap;
  gap: var(--space-3) var(--space-4);
  align-items: center;
  justify-content: space-between;
  /* A small button in the row must not make it taller than a row without one. */
  min-height: var(--control-height-sm);
`

const titleCss = css`
  display: flex;
  gap: var(--space-3);
  align-items: center;
`

const dangerIconCss = css`
  flex: none;
  color: var(--tone-danger-text);
`

const bodyCss = css`
  display: grid;
  gap: var(--card-stack-gap);
  padding: var(--card-inset);

  > * {
    min-width: 0;
  }
`

const flushBodyCss = css`
  gap: 0;
  padding: 0;
`

const bodyUnderHeadingCss = css`
  padding-top: var(--card-stack-gap);
`

const headerOverEdgeToEdgeBodyCss = css`
  padding-bottom: var(--card-stack-gap);
  border-bottom: 1px solid var(--border-divider);
`

const bandedBodyCss = css`
  gap: 0;
  padding: 0;

  > * {
    padding: var(--card-inset);
    border-top: 1px solid var(--border-divider);
  }

  > *:first-child {
    border-top: none;
  }
`

const DANGER_ICON_SIZE = 18

const titleTypeCss: Record<CardVariant, string> = {
  content: cardTitleCss,
  emphasized: cardTitleCss,
  danger: cardTitleCss,
  compact: subheadingCss,
}

/**
 * A bordered box for one subject, with an optional heading row that can hold actions.
 *
 * The body stacks its children with the card's own gap unless `bodyLayout` says otherwise.
 */
export const Card: React.FC<CardProps> = ({
  variant = "content",
  title,
  headingLevel = 2,
  headingId,
  actions,
  header,
  headerClassName,
  bodyLayout = "padded",
  as,
  children,
  className,
  ...rest
}) => {
  const generatedId = React.useId()
  const titleId = headingId ?? generatedId
  const hasTitle = title !== undefined && title !== null && title !== false
  const hasHeader = hasTitle || Boolean(actions) || Boolean(header)
  const hasBody = React.Children.toArray(children).length > 0
  const hasTintedBand = variant === "emphasized"
  const isPadded = bodyLayout === "padded"
  const Heading = `h${headingLevel}` as const

  return React.createElement(
    as ?? (hasTitle ? "section" : "div"),
    {
      "aria-labelledby": hasTitle ? titleId : undefined,
      ...rest,
      className: cx(
        rootCss,
        variant === "compact" && compactCss,
        variant === "danger" && dangerCss,
        hasTintedBand && emphasizedCss,
        className,
      ),
    },
    <>
      {hasHeader ? (
        <div
          className={cx(
            headerCss,
            hasTintedBand && bandCss,
            !hasTintedBand && !isPadded && hasBody && headerOverEdgeToEdgeBodyCss,
            headerClassName,
          )}
        >
          {hasTitle || actions ? (
            <div className={titleRowCss}>
              {hasTitle ? (
                <Heading
                  id={titleId}
                  className={cx(
                    titleCss,
                    headingLevel === 1 ? pageTitleCss : titleTypeCss[variant],
                  )}
                >
                  {variant === "danger" ? (
                    <ExclamationTriangle
                      size={DANGER_ICON_SIZE}
                      className={dangerIconCss}
                      aria-hidden
                    />
                  ) : null}
                  <span>{title}</span>
                </Heading>
              ) : null}
              {actions}
            </div>
          ) : null}
          {header}
        </div>
      ) : null}
      {hasBody ? (
        <div
          className={cx(
            bodyCss,
            hasHeader && !hasTintedBand && bodyUnderHeadingCss,
            bodyLayout === "flush" && flushBodyCss,
            bodyLayout === "banded" && bandedBodyCss,
          )}
        >
          {children}
        </div>
      ) : null}
    </>,
  )
}
