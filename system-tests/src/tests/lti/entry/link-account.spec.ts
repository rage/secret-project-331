// Links the seeded accounts student7@example.com and student8@example.com to the mock platform.
// Links are one to one per platform, so no other spec may link them. Nor may one link
// assistant@example.com and creator@example.com, which are asked here but never linked.

import type { Browser, Page } from "@playwright/test"
import { expect, test } from "@playwright/test"

import accessibilityCheck from "@/utils/accessibilityCheck"
import { ORIGIN } from "@/utils/creditRegistration"
import { logInFromLaunch } from "@/utils/lti/logInFromLaunch"
import { newMockPlatformSession, startMockLaunch } from "@/utils/lti/mockPlatform"
import { removeLtiLinksOfUser } from "@/utils/lti/userLinks"

/** Assumes `seed_lti/entry.rs` has this exam and publishes it to the mock platform. */
const EXAM_ID = "171a0000-0000-4a5e-9e6e-c0de0000a002"
const EXAM_TARGET = `exam:${EXAM_ID}`
const EXAM_URL = `**/org/lti/exams/${EXAM_ID}`
/** From `seed_lti/grades.rs`. */
const PLATFORM_NAME = "Mock LTI platform"
const PLATFORM_USER = "Maija Mallikas"

/** A chapter of a course that anyone may read, from `seed_lti/entry.rs`. */
const PUBLIC_TARGET = "chapter:171a0000-0000-4a5e-9e6e-c0de0000a042"

const LEARNER = "student7@example.com"
const OTHER_LEARNER = "student8@example.com"
const LEARNER_SUB = "link-account-learner"

const session = newMockPlatformSession()

const storageStateOf = (email: string) => `src/states/${email}.json`

/** From `seed_users.rs`. */
const USER_IDS = ["4ba4beb1-abe8-4bad-8bb2-d012c55b310e", "4ba4beb1-abe8-4bad-8bb2-d012c55b310f"]

/** So that a retry does not start with the links of the failed run. */
const removeLinks = async (browser: Browser) => {
  for (const userId of USER_IDS) {
    await removeLtiLinksOfUser(browser, userId)
  }
}

/** Opens the exam from the mock platform as its user `sub`. */
const launchExam = async (page: Page, sub: string) => {
  await startMockLaunch(page, session, { sub, target: EXAM_TARGET, name: PLATFORM_USER })
  await page.waitForURL("**/lti/continue?code=*")
}

const signInCardButton = (page: Page) =>
  page.getByRole("main").getByRole("link", { name: "Log in", exact: true })

const examStartButton = (page: Page) => page.getByRole("button", { name: "Start the exam!" })

// Each test builds on the links the one before it made.
test.describe.configure({ mode: "serial" })

test.beforeAll(({ browser }) => removeLinks(browser))

test("A learner logs in, confirms the link and lands on the exam without starting it", async ({
  page,
}) => {
  await launchExam(page, LEARNER_SUB)
  await expect(page.getByRole("heading", { name: "Log in to continue" })).toBeVisible()
  await accessibilityCheck(page, "LTI launch, signed out")
  await signInCardButton(page).click()
  await logInFromLaunch(page, LEARNER)

  await expect(page.getByRole("heading", { name: "Connect these accounts?" })).toBeVisible()
  await expect(page.getByText(PLATFORM_NAME, { exact: true })).toBeVisible()
  await expect(page.getByText(PLATFORM_USER, { exact: true })).toBeVisible()
  await expect(page.getByText(LEARNER, { exact: true })).toBeVisible()
  await expect(page.getByText("only support can remove it")).toBeVisible()
  await accessibilityCheck(page, "LTI account link confirmation")

  await test.step("A reload asks again, since nothing is linked before confirming", async () => {
    await page.reload()
    await expect(page.getByRole("heading", { name: "Connect these accounts?" })).toBeVisible()
  })

  await page.getByRole("button", { name: "Connect and continue" }).click()
  await page.waitForURL(EXAM_URL)
  await expect(examStartButton(page)).toBeVisible()

  await test.step("The next launch opens the exam without asking", async () => {
    await startMockLaunch(page, session, { sub: LEARNER_SUB, target: EXAM_TARGET })
    await page.waitForURL(EXAM_URL)
  })
})

test("The wrong account is refused, and the right one can continue", async ({ page }) => {
  await launchExam(page, LEARNER_SUB)
  await signInCardButton(page).click()
  await logInFromLaunch(page, OTHER_LEARNER)

  await expect(
    page.getByRole("heading", { name: "You are logged in with the wrong account" }),
  ).toBeVisible()
  await expect(page.getByText(OTHER_LEARNER, { exact: true })).toBeVisible()
  await expect(page.getByText(LEARNER)).toHaveCount(0)
  await expect(page.getByText("account_conflict", { exact: true })).toBeVisible()
  await accessibilityCheck(page, "LTI account conflict")

  await page.getByRole("button", { name: "Log out and use another account" }).click()
  await logInFromLaunch(page, LEARNER)
  await page.waitForURL(EXAM_URL)
})

test("An account linked to one platform user cannot be used by another", async ({ page }) => {
  await launchExam(page, "link-account-second-user")
  await signInCardButton(page).click()
  await logInFromLaunch(page, LEARNER)
  await expect(
    page.getByText("Your account on this site is already connected to another user"),
  ).toBeVisible()
})

test("The code of a launch is useless in another browser", async ({ page, browser }) => {
  await launchExam(page, "link-account-shared-code")
  const url = page.url()
  const otherContext = await browser.newContext({
    storageState: storageStateOf(OTHER_LEARNER),
  })
  const otherPage = await otherContext.newPage()
  await otherPage.goto(url)
  await expect(
    otherPage.getByRole("heading", { name: "This link could not be opened" }),
  ).toBeVisible()
  await expect(otherPage.getByText("launch_expired", { exact: true })).toBeVisible()
  await otherContext.close()
})

test("Only support can disconnect a platform that has opened an exam", async ({ browser }) => {
  const context = await browser.newContext({ storageState: storageStateOf(LEARNER) })
  const page = await context.newPage()
  await page.goto(`${ORIGIN}/user-settings/permissions`)
  const section = page.getByTestId("lti-links-section")
  await expect(section.getByText(PLATFORM_NAME, { exact: true })).toBeVisible()
  await expect(section.getByText("contact support")).toBeVisible()
  await expect(section.getByRole("button")).toHaveCount(0)
  await accessibilityCheck(page, "Locked LTI connection in user settings")

  await removeLinks(browser)
  await launchExam(page, LEARNER_SUB)
  await expect(page.getByRole("heading", { name: "Connect these accounts?" })).toBeVisible()
  await context.close()
})

test("Another account can be chosen before connecting, for an exam and for a public course", async ({
  page,
}) => {
  const first = "assistant@example.com"
  const second = "creator@example.com"
  const sub = `link-account-switch-${session}`
  const expectAsked = async (email: string) => {
    await expect(page.getByRole("heading", { name: "Connect these accounts?" })).toBeVisible()
    await expect(page.getByText(email, { exact: true })).toBeVisible()
  }
  const switchTo = async (email: string) => {
    await page.getByRole("button", { name: "Use another account" }).click()
    await logInFromLaunch(page, email)
    await expectAsked(email)
  }

  await test.step("An exam", async () => {
    await launchExam(page, sub)
    await signInCardButton(page).click()
    await logInFromLaunch(page, first)
    await expectAsked(first)
    await switchTo(second)
  })

  await test.step("A course that opens without an account", async () => {
    await startMockLaunch(page, session, { sub, target: PUBLIC_TARGET, name: PLATFORM_USER })
    await expectAsked(second)
    await switchTo(first)
  })
})
