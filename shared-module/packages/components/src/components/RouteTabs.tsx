"use client"

import { css, cx } from "@emotion/css"
import React from "react"
import { useFocusRing, useHover, VisuallyHidden } from "react-aria"

import { includeIf, omitUndefined } from "../lib/utils/nullability"
import { findCurrentRouteTab, type RouteTabPath } from "../lib/utils/routeTabs"
import { Link } from "./Link"
import { spinnerGlyphCss } from "./primitives/spinnerStyles"
import {
  tabPillCss,
  tabPillVerticalCss,
  tabStripCss,
  type TabStripOrientation,
} from "./primitives/tabStripStyles"

export type RouteTabsOrientation = TabStripOrientation

/** How loud a tab's count is; `danger` is for a backlog someone has to work through. */
export type RouteTabCountTone = "neutral" | "danger"

export interface RouteTabItem extends RouteTabPath {
  key: string
  label: React.ReactNode
  isDisabled?: boolean
  /**
   * Shown after the label, inside the link, so its text is part of the link's name: a
   * `RouteTabCount` or a `RouteTabDot`.
   */
  badge?: React.ReactNode
}

type RouteTabsLabel =
  | { "aria-label": string; "aria-labelledby"?: never }
  | { "aria-label"?: never; "aria-labelledby": string }

export type RouteTabsProps = RouteTabsLabel & {
  tabs: readonly RouteTabItem[]
  /** Current route path, such as Next.js `usePathname()`. The tab it belongs to is the current page. */
  pathname: string
  orientation?: RouteTabsOrientation
  /** Fills the container instead of ending at the last tab. A vertical strip always fills. */
  isFullWidth?: boolean
  /** On phones, wraps onto more rows instead of scrolling sideways. */
  shouldWrapOnPhone?: boolean
  /** Replaces the history entry on navigation, so Back leaves the tabbed page in one step. */
  shouldReplaceHistory?: boolean
  className?: string | undefined
}

const listItemCss = css`
  display: flex;

  & > a {
    flex: 1 1 auto;
  }
`

const CURRENT_PAGE = "page"

interface RouteTabLinkProps {
  tab: RouteTabItem
  isCurrent: boolean
  isVertical: boolean
  shouldReplaceHistory: boolean
}

const RouteTabLink: React.FC<RouteTabLinkProps> = ({
  tab,
  isCurrent,
  isVertical,
  shouldReplaceHistory,
}) => {
  const isDisabled = tab.isDisabled === true
  const { focusProps, isFocusVisible } = useFocusRing()
  const { hoverProps, isHovered } = useHover({ isDisabled })
  // next/link types its optional handlers without `undefined`, which the hooks' props include;
  // `omitUndefined` removes those keys at runtime, and the cast tells the compiler so.
  const interactionProps = omitUndefined({ ...hoverProps, ...focusProps }) as object

  return (
    <Link
      {...interactionProps}
      href={tab.href}
      // oxlint-disable-next-line i18next/no-literal-string
      appearance="inherit"
      isDisabled={isDisabled}
      replace={shouldReplaceHistory}
      className={cx(tabPillCss, isVertical && tabPillVerticalCss)}
      {...includeIf(isCurrent, { "aria-current": CURRENT_PAGE })}
      {...includeIf(isHovered, { "data-hovered": "" })}
      {...includeIf(isFocusVisible, { "data-focus-visible": "" })}
    >
      <span>{tab.label}</span>
      {tab.badge}
    </Link>
  )
}

/**
 * Navigation between sibling pages, drawn as a strip of tabs. Each tab is a link to its own URL,
 * so this is a `nav` landmark whose current link carries `aria-current="page"`, not a tablist:
 * Tab moves between the links and there are no arrow keys.
 * Sets no outer margin; the strip is as wide as its tabs unless `isFullWidth`.
 */
export const RouteTabs: React.FC<RouteTabsProps> = ({
  tabs,
  pathname,
  orientation = "horizontal",
  isFullWidth = false,
  shouldWrapOnPhone = false,
  shouldReplaceHistory = false,
  className,
  "aria-label": ariaLabel,
  "aria-labelledby": ariaLabelledBy,
}) => {
  const currentKey = findCurrentRouteTab(tabs, pathname)?.key
  const isVertical = orientation === "vertical"

  return (
    <nav aria-label={ariaLabel} aria-labelledby={ariaLabelledBy} className={className}>
      {/* oxlint-disable-next-line jsx-a11y/no-redundant-roles -- list-style: none makes VoiceOver drop the implicit list role; this restores it */}
      <ul role="list" className={tabStripCss({ orientation, isFullWidth, shouldWrapOnPhone })}>
        {tabs.map((tab) => (
          <li key={tab.key} className={listItemCss}>
            <RouteTabLink
              tab={tab}
              isCurrent={tab.key === currentKey}
              isVertical={isVertical}
              shouldReplaceHistory={shouldReplaceHistory}
            />
          </li>
        ))}
      </ul>
    </nav>
  )
}

const COUNT_TONE_CSS: Record<RouteTabCountTone, string> = {
  neutral: css`
    background: var(--color-gray-100);
    color: var(--color-gray-700);
  `,
  danger: css`
    background: var(--color-red-600);
    color: var(--color-primary-100);
  `,
}

const countCss = css`
  display: inline-flex;
  align-items: center;
  justify-content: center;
  flex-shrink: 0;
  box-sizing: border-box;
  padding: var(--space-1) var(--space-3);
  border-radius: var(--radius-full);
  font-size: var(--font-size-0);
  font-weight: 500;
  line-height: var(--space-4);

  @media (forced-colors: active) {
    border: 1px solid CanvasText;
  }
`

const countSpinnerCss = css`
  flex-shrink: 0;
`

export interface RouteTabCountProps {
  /** Nothing is drawn for 0 or `undefined`. */
  count: number | undefined
  isLoading?: boolean
  tone?: RouteTabCountTone
}

/** A count for a `RouteTabItem`'s `badge`, such as the number of items waiting behind the tab. */
export const RouteTabCount: React.FC<RouteTabCountProps> = ({
  count,
  isLoading = false,
  tone = "neutral",
}) => {
  if (isLoading) {
    return (
      <span aria-hidden="true" className={cx(spinnerGlyphCss("sm", "current"), countSpinnerCss)} />
    )
  }
  if (count === undefined || count === 0) {
    return null
  }
  return <span className={cx(countCss, COUNT_TONE_CSS[tone])}>{count}</span>
}

const dotCss = css`
  flex-shrink: 0;
  width: var(--space-3);
  height: var(--space-3);
  border-radius: var(--radius-full);
  background: var(--color-red-600);

  @media (forced-colors: active) {
    background: CanvasText;
  }
`

/** `VisuallyHidden.elementType`: its default `<div>` cannot sit inside a link. */
const VISUALLY_HIDDEN_INLINE = "span" as const

export interface RouteTabDotProps {
  /** What the dot stands for, read as part of the link's name. */
  label: string
}

/** A dot for a `RouteTabItem`'s `badge`, marking a problem behind the tab that a count leaves out. */
export const RouteTabDot: React.FC<RouteTabDotProps> = ({ label }) => (
  <>
    <span aria-hidden="true" className={dotCss} />
    <VisuallyHidden elementType={VISUALLY_HIDDEN_INLINE}>{label}</VisuallyHidden>
  </>
)
