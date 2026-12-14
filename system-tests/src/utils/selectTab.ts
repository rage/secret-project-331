import { expect, type Page } from "@playwright/test"

import { ROUTE_TABS, routeTab } from "./routeTab"

/**
 * Clicks a course management tab until it is the current page. A click that lands before the page
 * hydrates only focuses the link, so a plain click is lost on slow runs.
 */
export async function selectTab(page: Page, name: string): Promise<void> {
  const tab = routeTab(page, ROUTE_TABS.course, new RegExp(`^${name}( \\d+)?$`))
  await expect(async () => {
    await tab.click()
    await expect(tab).toHaveAttribute("aria-current", "page", { timeout: 1000 })
  }).toPass({ timeout: 15000 })
}
