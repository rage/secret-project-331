// Links the seeded account langs@example.com to the mock platform with the pasted key ("Mock LTI
// platform") and removes its links. Links are one to one per platform, so no other spec may link it.

import { expect, test } from "@playwright/test"

import accessibilityCheck from "@/utils/accessibilityCheck"
import { logInFromLaunch } from "@/utils/lti/logInFromLaunch"
import { newMockPlatformSession, startMockLaunch } from "@/utils/lti/mockPlatform"
import { removeLtiLinksOfUser } from "@/utils/lti/userLinks"

// Seeded by `seed_lti/entry.rs`.
const CHAPTER_ID = "171a0000-0000-4a5e-9e6e-c0de0000a042"
const COURSE_URL = "http://project-331.local/org/lti/courses/lti-public-course"
const NOTHING_SENT = "Your progress is not sent to Mock LTI platform"

const LEARNER = "langs@example.com"
/** From `seed_users.rs`. */
const LEARNER_ID = "c60ca874-bab9-452a-895f-02597cf60886"

test("A learner reads a public course without logging in and connects from the platform later", async ({
  browser,
  page,
}) => {
  await removeLtiLinksOfUser(browser, LEARNER_ID)
  const session = newMockPlatformSession()
  const launch = {
    sub: "read-first-learner",
    name: "Maija Mallikas",
    target: `chapter:${CHAPTER_ID}`,
  }

  await test.step("The course opens and says that no points are sent", async () => {
    await startMockLaunch(page, session, launch)
    await expect(page.getByRole("heading", { name: "Log in to continue" })).toBeVisible()
    await accessibilityCheck(page, "Launch into a public course, signed out")
    await page.getByRole("button", { name: "Read without logging in" }).click()
    await page.waitForURL(`${COURSE_URL}/chapter-1`)
    await expect(page.getByText(NOTHING_SENT)).toBeVisible()
    await expect(page.getByText("open the link on Mock LTI platform again")).toBeVisible()
  })

  await test.step("Opening the platform's link again connects the account", async () => {
    await startMockLaunch(page, session, launch)
    await page.getByRole("main").getByRole("link", { name: "Log in", exact: true }).click()
    await logInFromLaunch(page, LEARNER)
    await page.getByRole("button", { name: "Connect and continue" }).click()
    await page.waitForURL(`${COURSE_URL}/chapter-1`)
    await expect(page.getByText(NOTHING_SENT)).toHaveCount(0)
  })
})

test("A launch without a user id offers to read the course, which says that nothing is reported", async ({
  page,
}) => {
  await startMockLaunch(page, newMockPlatformSession(), { target: `chapter:${CHAPTER_ID}` })
  await page.getByRole("button", { name: "Read the material" }).click()
  await page.waitForURL(`${COURSE_URL}/chapter-1`)
  await expect(page.getByText(NOTHING_SENT)).toBeVisible()
  await accessibilityCheck(page, "Course opened by a launch without a user id")
})
