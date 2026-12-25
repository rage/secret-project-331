// Links no account: the launches are made signed out and never confirmed.

import { expect, type Page, test } from "@playwright/test"

import { submitDialog } from "@/utils/dialogs"
import { newMockPlatformSession, startMockLaunch } from "@/utils/lti/mockPlatform"

// Seeded by `seed_lti/entry.rs` for this spec alone, published to no platform.
const EXAM_ID = "171a0000-0000-4a5e-9e6e-c0de0000a012"
const TARGET = `exam:${EXAM_ID}`
const PLATFORM = "Mock LTI platform"

test.use({ storageState: "src/states/teacher@example.com.json" })

const expectRefused = async (learnerPage: Page) => {
  await expect(learnerPage.getByText("target_not_published", { exact: true })).toBeVisible()
}

test("A teacher chooses which platforms may open an exam", async ({ page, browser }) => {
  const launchAsLearner = async (check: (learnerPage: Page) => Promise<void>) => {
    const context = await browser.newContext({ storageState: { cookies: [], origins: [] } })
    const learnerPage = await context.newPage()
    const session = newMockPlatformSession()
    await startMockLaunch(learnerPage, session, { sub: `publish-${session}`, target: TARGET })
    await check(learnerPage)
    await context.close()
  }

  await page.goto(`http://project-331.local/manage/exams/${EXAM_ID}`)
  const platform = page
    .getByRole("listitem")
    .filter({ has: page.getByText(PLATFORM, { exact: true }) })
  await expect(platform.getByText("Not published.")).toBeVisible()
  await launchAsLearner(expectRefused)

  await test.step("Published, the exam opens and its line for the platform is shown", async () => {
    await page.getByRole("button", { name: `Publish: ${PLATFORM}`, exact: true }).click()
    await expect(platform.getByText("Published. Scores are sent")).toBeVisible()
    await expect(page.getByText(`target=${TARGET}`)).toBeVisible()
    await launchAsLearner(async (learnerPage) => {
      await learnerPage.waitForURL(/\/lti\/continue\?code=/)
    })
  })

  await test.step("Scores can be left out", async () => {
    await page
      .getByRole("button", { name: `Stop sending scores: ${PLATFORM}`, exact: true })
      .click()
    await expect(platform.getByText("Scores are not sent")).toBeVisible()
  })

  await test.step("Unpublished, the exam no longer opens", async () => {
    await page.getByRole("button", { name: `Stop publishing: ${PLATFORM}`, exact: true }).click()
    await submitDialog(page.getByRole("dialog"), "Stop publishing")
    await expect(platform.getByText("Not published.")).toBeVisible()
    await launchAsLearner(expectRefused)
  })
})
