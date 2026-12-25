import type { Browser } from "@playwright/test"
import { expect } from "@playwright/test"

import { ORIGIN } from "@/utils/creditRegistration"
import { ADMIN_STORAGE_STATE } from "@/utils/fixtures"

/** Disconnects the user from every platform, so that a retry starts like the first run. */
export const removeLtiLinksOfUser = async (browser: Browser, userId: string): Promise<void> => {
  const context = await browser.newContext({ storageState: ADMIN_STORAGE_STATE })
  const url = `${ORIGIN}/api/v0/main-frontend/lti/user-links/users/${userId}`
  const response = await context.request.get(url)
  expect(response.ok()).toBe(true)
  const links: { id: string }[] = await response.json()
  for (const { id } of links) {
    const removal = await context.request.delete(`${url}/${id}`)
    expect(removal.ok()).toBe(true)
  }
  await context.close()
}
