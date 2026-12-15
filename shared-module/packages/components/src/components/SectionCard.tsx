"use client"

import { css, cx } from "@emotion/css"
import { useDisclosureState } from "@react-stately/disclosure"
import React from "react"
import { mergeProps, useButton, useDisclosure, useFocusRing } from "react-aria"

import { omitUndefined } from "../lib/utils/nullability"
import { ChevronIcon } from "./primitives/ChevronIcon"

export type SectionCardHeadingLevel = 2 | 3 | 4

interface SectionCardBaseProps {
  /** The section's heading. Without it the card has no header row and is a plain bordered box. */
  title?: React.ReactNode
  /** Defaults to 2. */
  headingLevel?: SectionCardHeadingLevel
  /** Id of the heading, for content that names itself after the section (`aria-labelledby`). */
  titleId?: string
  /** Beside the title: a name qualifying it, a badge or a short status. */
  titleAside?: React.ReactNode
  /** At the end of the header in secondary text, e.g. "Checked 4 hours ago". */
  meta?: React.ReactNode
  /** At the very end of the header: the one control or link that scopes the whole section. */
  actions?: React.ReactNode
  children?: React.ReactNode
  /** Lands on the `<section>`, e.g. as an anchor target. */
  id?: string
  className?: string
  "data-testid"?: string | undefined
}

interface SectionCardCollapsibleProps {
  /** Makes the title a button that shows and hides the body. Needs a `title`. */
  collapsible: true
  /** Uncontrolled initial state. Defaults to false. */
  defaultExpanded?: boolean
  /** Controlled expanded state; pair with `onExpandedChange`. */
  expanded?: boolean
  onExpandedChange?: (expanded: boolean) => void
}

interface SectionCardStaticProps {
  collapsible?: false
  defaultExpanded?: undefined
  expanded?: undefined
  onExpandedChange?: undefined
}

export type SectionCardProps = SectionCardBaseProps &
  (SectionCardCollapsibleProps | SectionCardStaticProps)

const CHEVRON_DIRECTION = "right"

const rootCss = css`
  display: grid;
  min-width: 0;
  border: 1px solid var(--section-card-border);
  border-radius: var(--surface-radius);
  background: var(--section-card-surface);
  color: var(--section-card-fg);
`

const headerCss = css`
  display: flex;
  flex-wrap: wrap;
  gap: var(--space-3) var(--space-4);
  align-items: center;
  padding: var(--space-4) var(--space-4-5);
  border-bottom: 1px solid var(--section-card-rule);

  &[data-expanded="false"] {
    border-bottom-color: transparent;
  }
`

const titleRowCss = css`
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: var(--space-2) var(--space-3);
  flex: 1 1 auto;
  min-width: 0;
`

const headingCss = css`
  margin: 0;
  min-width: 0;
  overflow-wrap: anywhere;
  font-size: var(--font-size-3-5);
  font-weight: 600;
  line-height: 1.3;
`

const headingSmallCss = css`
  font-size: var(--font-size-2);
`

const endCss = css`
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-3) var(--space-4);
  margin-inline-start: auto;
`

const metaCss = css`
  color: var(--section-card-meta-fg);
  font-size: var(--font-size-1);
`

const triggerCss = css`
  display: inline-flex;
  align-items: center;
  gap: var(--space-2);
  margin: 0 0 0 calc(var(--space-1) * -1);
  padding: 0 var(--space-1) 0 0;
  border: 0;
  border-radius: var(--radius-1);
  background: none;
  color: inherit;
  font: inherit;
  text-align: start;
  cursor: pointer;
  outline: none;

  &[data-focus-visible="true"] {
    outline: var(--focus-ring-width) solid var(--section-card-focus-ring);
    outline-offset: var(--focus-ring-offset);
  }
`

const chevronCss = css`
  display: inline-flex;
  flex: none;
  align-items: center;
  justify-content: center;
  width: 24px;
  height: 24px;
  border-radius: var(--radius-1);
  color: var(--section-card-trigger-fg);
  font-size: var(--font-size-2);
  transition: transform var(--duration-base) var(--ease-standard);

  button:hover > & {
    background: var(--section-card-trigger-surface-hover);
  }

  &[data-expanded="true"] {
    transform: rotate(90deg);
  }

  @media (prefers-reduced-motion: reduce) {
    transition: none;
  }
`

// The disclosure panel wraps the padded body instead of being it: useDisclosure hides the panel
// with `hidden="until-found"`, which skips the content but keeps the box's own padding.
const bodyCss = css`
  display: grid;
  gap: var(--space-4);
  padding: var(--space-4) var(--space-4-5) var(--space-4-5);

  > * {
    min-width: 0;
  }

  &[data-has-header="false"] {
    padding-top: var(--space-4-5);
  }
`

interface HeaderProps {
  title: React.ReactNode
  headingLevel: SectionCardHeadingLevel
  headingId: string
  titleAside: React.ReactNode
  meta: React.ReactNode
  actions: React.ReactNode
  isExpanded: boolean
  trigger?: React.ReactNode
}

const Header: React.FC<HeaderProps> = ({
  title,
  headingLevel,
  headingId,
  titleAside,
  meta,
  actions,
  isExpanded,
  trigger,
}) => {
  const Heading = `h${headingLevel}` as const
  return (
    <div className={headerCss} data-expanded={isExpanded}>
      <div className={titleRowCss}>
        <Heading id={headingId} className={cx(headingCss, headingLevel > 2 && headingSmallCss)}>
          {trigger ?? title}
        </Heading>
        {titleAside}
      </div>
      {meta !== undefined || actions !== undefined ? (
        <div className={endCss}>
          {meta !== undefined ? <span className={metaCss}>{meta}</span> : null}
          {actions}
        </div>
      ) : null}
    </div>
  )
}

const CollapsibleSectionCard: React.FC<
  SectionCardBaseProps & SectionCardCollapsibleProps & { headingId: string }
> = ({
  title,
  headingLevel = 2,
  headingId,
  titleAside,
  meta,
  actions,
  children,
  defaultExpanded = false,
  expanded,
  onExpandedChange,
  id,
  className,
  "data-testid": dataTestId,
}) => {
  const disclosureProps = omitUndefined({
    defaultExpanded,
    isExpanded: expanded,
    onExpandedChange,
  })
  const state = useDisclosureState(disclosureProps)
  const panelRef = React.useRef<HTMLDivElement>(null)
  const triggerRef = React.useRef<HTMLButtonElement>(null)
  const { buttonProps: disclosureButtonProps, panelProps } = useDisclosure(
    disclosureProps,
    state,
    panelRef,
  )
  const { buttonProps } = useButton(disclosureButtonProps, triggerRef)
  const { focusProps, isFocusVisible } = useFocusRing()

  const trigger = (
    <button
      {...mergeProps(buttonProps, focusProps)}
      ref={triggerRef}
      type="button"
      className={triggerCss}
      data-focus-visible={isFocusVisible}
    >
      <span className={chevronCss} data-expanded={state.isExpanded} aria-hidden="true">
        <ChevronIcon direction={CHEVRON_DIRECTION} />
      </span>
      <span>{title}</span>
    </button>
  )

  return (
    <section
      id={id}
      className={cx(rootCss, className)}
      aria-labelledby={headingId}
      data-testid={dataTestId}
    >
      <Header
        title={title}
        headingLevel={headingLevel}
        headingId={headingId}
        titleAside={titleAside}
        meta={meta}
        actions={actions}
        isExpanded={state.isExpanded}
        trigger={trigger}
      />
      <div {...panelProps} ref={panelRef}>
        <div className={bodyCss}>{children}</div>
      </div>
    </section>
  )
}

/**
 * A section drawn as a card: a header row ruled off from the body, for a page that stacks many
 * sections. With `collapsible`, the title shows and hides the body.
 *
 * @example
 * <SectionCard title="AYTKT21018" titleAside={<Badge tone="warning">1 problem</Badge>}
 *   meta="Checked 4 hours ago" actions={<Link href={rawHref}>Raw Sisu data</Link>}>
 *   <ChecksTable … />
 * </SectionCard>
 */
export const SectionCard: React.FC<SectionCardProps> = (props) => {
  const generatedId = React.useId()
  const headingId = props.titleId ?? generatedId

  if (props.collapsible && props.title !== undefined) {
    return <CollapsibleSectionCard {...props} headingId={headingId} />
  }

  const {
    title,
    headingLevel = 2,
    titleAside,
    meta,
    actions,
    children,
    id,
    className,
    "data-testid": dataTestId,
  } = props
  const hasHeader = title !== undefined
  return (
    <section
      id={id}
      className={cx(rootCss, className)}
      aria-labelledby={hasHeader ? headingId : undefined}
      data-testid={dataTestId}
    >
      {hasHeader ? (
        <Header
          title={title}
          headingLevel={headingLevel}
          headingId={headingId}
          titleAside={titleAside}
          meta={meta}
          actions={actions}
          isExpanded
        />
      ) : null}
      {React.Children.count(children) > 0 ? (
        <div className={bodyCss} data-has-header={hasHeader}>
          {children}
        </div>
      ) : null}
    </section>
  )
}
