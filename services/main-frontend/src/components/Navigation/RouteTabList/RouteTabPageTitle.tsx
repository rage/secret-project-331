"use client"

import { usePathname } from "next/navigation"
import type React from "react"

import { usePageTitle } from "@/shared-module/common/hooks/usePageTitle"
import { joinTitleSegments } from "@/shared-module/common/utils/pageTitle"
import { findCurrentRouteTab } from "@/shared-module/components"

import type { RouteTabDefinition } from "./RouteTabList"

interface RouteTabPageTitleProps {
  tabs: RouteTabDefinition[]
  entityName: string | null | undefined
  order?: number
}

/**
 * Sets the page title to `"{active tab title} - {entityName}"` for a tabbed layout, e.g.
 * `"Students - Programming 101"`. Renders nothing.
 *
 * The tab titles are already localized.
 */
export const RouteTabPageTitle: React.FC<RouteTabPageTitleProps> = ({
  tabs,
  entityName,
  order,
}) => {
  const pathname = usePathname()
  // On a sub-route with no tab of its own the title is the entity name alone.
  const activeTab = findCurrentRouteTab(tabs, pathname)
  usePageTitle(
    joinTitleSegments([activeTab?.title, entityName]),
    order !== undefined ? { order } : {},
  )
  return null
}
