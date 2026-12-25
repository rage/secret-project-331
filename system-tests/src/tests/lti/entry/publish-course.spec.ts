// Links the seeded account student2@example.com to the mock platform with the pasted key ("Mock LTI
// platform") and removes its links. Links are one to one per platform, so no other spec may link it.

import { expect, type Page, test } from "@playwright/test"

import accessibilityCheck from "@/utils/accessibilityCheck"
import { submitDialog } from "@/utils/dialogs"
import { newMockPlatformSession, startMockLaunch } from "@/utils/lti/mockPlatform"
import { removeLtiLinksOfUser } from "@/utils/lti/userLinks"

// Seeded by `seed_lti/entry.rs`.
const CHAPTER_ID = "171a0000-0000-4a5e-9e6e-c0de0000a022"
const COURSE_URL = "http://project-331.local/org/lti/courses/lti-course"
/** For this spec alone, published to no platform. */
const UNPUBLISHED_COURSE_ID = "171a0000-0000-4a5e-9e6e-c0de0000a031"
const UNPUBLISHED_COURSE_URL = "http://project-331.local/org/lti/courses/lti-unpublished-course"
const PLATFORM = "Mock LTI platform"

const LEARNER = "student2@example.com"
/** From `seed_users.rs`. */
const LEARNER_ID = "d7d6246c-45a8-4ff4-bf4d-31dedfaac159"
const LEARNER_SUB = "publish-course-learner"

const ltiPageOf = (courseId: string) =>
  `http://project-331.local/manage/courses/${courseId}/other/lti`

test.describe("Publishing a course", () => {
  test.use({ storageState: "src/states/teacher@example.com.json" })

  test("A teacher chooses which platforms may open a course", async ({ page, browser }) => {
    let target = ""
    const launchAsLearner = async (check: (learnerPage: Page) => Promise<void>) => {
      const context = await browser.newContext({ storageState: { cookies: [], origins: [] } })
      const learnerPage = await context.newPage()
      const session = newMockPlatformSession()
      await startMockLaunch(learnerPage, session, { sub: `publish-${session}`, target })
      await check(learnerPage)
      await context.close()
    }

    await page.goto(ltiPageOf(UNPUBLISHED_COURSE_ID))
    const platform = page
      .getByRole("listitem")
      .filter({ has: page.getByText(PLATFORM, { exact: true }) })
    await expect(platform.getByText("Not published.")).toBeVisible()

    await test.step("Published, the course opens and its line for the platform is shown", async () => {
      await page.getByRole("button", { name: `Publish: ${PLATFORM}`, exact: true }).click()
      await expect(platform.getByText("Published. Scores are sent")).toBeVisible()
      const line = page.getByText(/^target=course:/)
      await expect(line).toBeVisible()
      target = ((await line.textContent()) ?? "").replace("target=", "")
      await accessibilityCheck(page, "Course LTI publications")
      await launchAsLearner(async (learnerPage) => {
        // Open to everyone, so it can be read without a login.
        await learnerPage.getByRole("button", { name: "Read without logging in" }).click()
        await learnerPage.waitForURL(UNPUBLISHED_COURSE_URL)
      })
    })

    await test.step("What a link to the whole course reports changes after a confirmation", async () => {
      await expect(platform).toContainText("What a link to the whole course reports: Points")
      await page
        .getByRole("button", { name: `Change what is reported: ${PLATFORM}`, exact: true })
        .click()
      const dialog = page.getByRole("dialog", { name: `Change what ${PLATFORM} gets?` })
      const confirm = dialog.getByRole("button", { name: "Change what is reported" })
      await expect(confirm).toBeDisabled()
      await dialog.getByRole("radio", { name: "Completion" }).click()
      await expect(dialog.getByText("they are sent again")).toBeVisible()
      await accessibilityCheck(page, "Changing what a course reports")
      await submitDialog(dialog, "Change what is reported")
      await expect(platform).toContainText("What a link to the whole course reports: Completion")
    })

    await test.step("Unpublished, the course no longer opens", async () => {
      await page.getByRole("button", { name: `Stop publishing: ${PLATFORM}`, exact: true }).click()
      await submitDialog(page.getByRole("dialog"), "Stop publishing")
      await expect(platform.getByText("Not published.")).toBeVisible()
      await launchAsLearner(async (learnerPage) => {
        await expect(learnerPage.getByText("target_not_published", { exact: true })).toBeVisible()
      })
    })
  })
})

test.describe("Opening a published course", () => {
  test.use({ storageState: `src/states/${LEARNER}.json` })

  test.beforeAll(({ browser }) => removeLtiLinksOfUser(browser, LEARNER_ID))

  test("Without a launch the course needs a join code", async ({ browser }) => {
    // Has never opened the course from a platform.
    const context = await browser.newContext({
      storageState: "src/states/student4@example.com.json",
    })
    const page = await context.newPage()
    await page.goto(COURSE_URL)
    await expect(page.getByRole("heading", { name: /Forbidden|Unauthorized/i })).toBeVisible()
    await context.close()
  })

  test("A launch stands in for the join code and enrolls the learner", async ({ page }) => {
    await startMockLaunch(page, newMockPlatformSession(), {
      sub: LEARNER_SUB,
      target: `chapter:${CHAPTER_ID}`,
    })
    await page.getByRole("button", { name: "Connect and continue" }).click()
    const chapterUrl = `${COURSE_URL}/chapter-1`
    await page.waitForURL(chapterUrl)
    await expect(page.getByRole("heading", { name: "Chapter" }).first()).toBeVisible()
    await expect(page.getByRole("dialog", { name: "Course settings" })).toBeHidden()

    await test.step("The rest of the course is open without another launch", async () => {
      await page.goto(`${chapterUrl}/exercise`)
      await expect(page.getByRole("button", { name: "Submit" })).toBeVisible()
    })
  })
})
