"use client"

import { css, cx } from "@emotion/css"
import type { UseQueryResult } from "@tanstack/react-query"
import { usePathname } from "next/navigation"
import React, { useMemo } from "react"

import {
  RouteTabCount,
  type RouteTabCountTone,
  RouteTabDot,
  type RouteTabItem,
  RouteTabs,
  type RouteTabsOrientation,
} from "@/shared-module/components"

export interface RouteTabDefinition {
  key: string
  title: string
  href: string
  /** Matched against the pathname in place of `href`, for a tab whose `href` is one of its sub-pages. */
  pathPrefix?: string
  /** A hook, called once per render of the tab, whose count is shown after the title. */
  countHook?: () => UseQueryResult<number, unknown>
  /**
   * Tone for the badge `countHook` fills. Defaults to neutral, because only the surface knows
   * which of its counts is urgent, and a strip where every count is red ranks nothing.
   */
  countTone?: RouteTabCountTone
  /** A hook that tells whether to show a dot for a problem the count leaves out, named by `dotLabel`. */
  dotHook?: () => boolean
  dotLabel?: string
}

type RouteTabListLabel =
  | { "aria-label": string; "aria-labelledby"?: never }
  | { "aria-label"?: never; "aria-labelledby": string }

export type RouteTabListProps = RouteTabListLabel & {
  tabs: RouteTabDefinition[]
  orientation?: RouteTabsOrientation
  /** On phones, wraps onto more rows instead of scrolling sideways. */
  shouldWrapOnPhone?: boolean
  /** Composed after the built-in styles, so a layout can override the strip's bottom margin. */
  className?: string | undefined
}

const spacingCss = css`
  margin-bottom: var(--space-4-5);
`

const RouteTabBadge: React.FC<{ tab: RouteTabDefinition }> = ({ tab }) => {
  const count = tab.countHook?.()
  const hasDot = tab.dotHook?.() ?? false

  if (count?.isError) {
    console.error("Could not fetch count:", count.error)
  }

  return (
    <>
      {count && (
        <RouteTabCount
          count={count.data}
          isLoading={count.isLoading}
          {...(tab.countTone ? { tone: tab.countTone } : {})}
        />
      )}
      {hasDot && tab.dotLabel && <RouteTabDot label={tab.dotLabel} />}
    </>
  )
}

/**
 * The shared `RouteTabs` for this app: the current tab follows the Next.js pathname, counts and
 * dots come from per-tab hooks, and switching tabs replaces the history entry.
 */
export const RouteTabList: React.FC<RouteTabListProps> = ({
  tabs,
  orientation,
  shouldWrapOnPhone,
  className,
  ...label
}) => {
  const pathname = usePathname()
  const items = useMemo(
    (): RouteTabItem[] =>
      tabs.map((tab) => ({
        key: tab.key,
        label: tab.title,
        href: tab.href,
        ...(tab.pathPrefix !== undefined ? { pathPrefix: tab.pathPrefix } : {}),
        ...(tab.countHook || tab.dotHook ? { badge: <RouteTabBadge tab={tab} /> } : {}),
      })),
    [tabs],
  )

  return (
    <RouteTabs
      {...label}
      tabs={items}
      pathname={pathname}
      {...(orientation !== undefined ? { orientation } : {})}
      {...(shouldWrapOnPhone !== undefined ? { shouldWrapOnPhone } : {})}
      shouldReplaceHistory
      className={cx(spacingCss, className)}
    />
  )
}
