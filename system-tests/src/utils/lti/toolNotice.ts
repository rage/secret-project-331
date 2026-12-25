import type { FrameLocator, Locator, Page } from "@playwright/test"
import { expect } from "@playwright/test"

/** Continues past the notice about what a tool receives, which each user sees once per tool. */
export async function continuePastToolNotice(scope: Page | FrameLocator, tool: Locator) {
  const notice = scope.getByRole("heading", { name: /^Before you open / })
  await expect(notice.or(tool)).toBeVisible()
  if (await notice.isVisible()) {
    await scope.getByRole("button", { name: "Continue" }).click()
  }
  await expect(tool).toBeVisible()
}
