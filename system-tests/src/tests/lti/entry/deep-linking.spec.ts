// Owns the links of teacher@example.com. Links it to "Mock LTI platform" (`MOCK_PLATFORM_CLIENT_ID`), one
// to one, so other specs may sign in with the account but not link it or remove its links.

import type { Page } from "@playwright/test"
import { expect, test } from "@playwright/test"

import accessibilityCheck from "@/utils/accessibilityCheck"
import { ORIGIN } from "@/utils/creditRegistration"
import {
  getMockDeepLinkingResponses,
  mockLaunchUrl,
  newMockPlatformSession,
  startMockDeepLinking,
} from "@/utils/lti/mockPlatform"
import { removeLtiLinksOfUser } from "@/utils/lti/userLinks"

// Seeded by `seed_lti/entry.rs`.
const EXAM_ID = "171a0000-0000-4a5e-9e6e-c0de0000a002"
const COURSE_CHAPTER_ID = "171a0000-0000-4a5e-9e6e-c0de0000a022"
const CONTENT_ITEMS = "https://purl.imsglobal.org/spec/lti-dl/claim/content_items"

const TEACHER = "teacher@example.com"
/** From `seed_users.rs`. */
const TEACHER_ID = "90643204-7656-4570-bdd9-aad5d297f9ce"
const TEACHER_SUB = "deep-linking-teacher"

test.use({ storageState: `src/states/${TEACHER}.json` })
// The later tests use the link that the first one makes.
test.describe.configure({ mode: "serial" })

const TEACHER_ON_PLATFORM = { sub: TEACHER_SUB, name: "Tiina Teacher" }

const pickExam = async (page: Page) => {
  await expect(page.getByRole("heading", { name: "Choose content to add" })).toBeVisible()
  await page.getByRole("checkbox", { name: "LTI exam", exact: true }).click()
}

const expectExamReceived = async (page: Page, session: string) => {
  const responses = await getMockDeepLinkingResponses(page.request, session)
  expect(responses).toHaveLength(1)
  expect(responses[0]?.[CONTENT_ITEMS]).toStrictEqual([
    expect.objectContaining({
      type: "ltiResourceLink",
      title: "LTI exam",
      custom: { target: `exam:${EXAM_ID}` },
      lineItem: expect.anything(),
    }),
  ])
}

test.beforeAll(({ browser }) => removeLtiLinksOfUser(browser, TEACHER_ID))

test("A teacher picks an exam from the platform's frame", async ({ page, context }) => {
  const session = newMockPlatformSession()
  // Any page of the platform's that may hold a frame.
  await page.goto(`${ORIGIN}/api/v0/lti/tool/login`)
  await page.evaluate(
    (src) => {
      const frame = document.createElement("iframe")
      frame.src = src
      document.body.replaceChildren(frame)
    },
    mockLaunchUrl(session, { ...TEACHER_ON_PLATFORM, messageType: "LtiDeepLinkingRequest" }),
  )
  const relay = page.frameLocator("iframe")
  const pickerWindow = context.waitForEvent("page")
  await relay.getByRole("button", { name: "Choose content" }).click()
  const picker = await pickerWindow

  await picker.getByRole("button", { name: "Connect and continue" }).click()
  await pickExam(picker)
  await accessibilityCheck(picker, "LTI content picker")
  const closed = picker.waitForEvent("close")
  await picker.getByRole("button", { name: "Add to the platform" }).click()
  await closed
  await expect(relay.getByRole("heading", { name: "Content received" })).toBeVisible()
  await expectExamReceived(page, session)
})

test("A platform that opens the picker in a window gets the answer there", async ({ page }) => {
  const session = newMockPlatformSession()
  await startMockDeepLinking(page, session, TEACHER_ON_PLATFORM)
  await pickExam(page)
  await page.getByRole("button", { name: "Add to the platform" }).click()
  await expect(page.getByRole("heading", { name: "Content received" })).toBeVisible()
  await expectExamReceived(page, session)
})

test("A teacher adds a course and its chapter", async ({ page }) => {
  const session = newMockPlatformSession()
  await startMockDeepLinking(page, session, TEACHER_ON_PLATFORM)
  await page.getByRole("button", { name: /Choose a course/ }).click()
  await page.getByRole("option", { name: "LTI course (English)" }).click()
  await page.getByRole("checkbox", { name: "The whole course: LTI course" }).click()
  await expect(page.getByText("Some of your choices include others")).toBeHidden()
  await page.getByRole("checkbox", { name: "Chapter 1: Chapter" }).click()
  await expect(page.getByText("Some of your choices include others")).toBeVisible()
  await page.getByRole("button", { name: "Pages and exercises in chapter 1" }).click()
  await accessibilityCheck(page, "LTI content picker with a course")
  await page.getByRole("button", { name: "Add to the platform" }).click()
  await expect(page.getByRole("heading", { name: "Content received" })).toBeVisible()
  const responses = await getMockDeepLinkingResponses(page.request, session)
  expect(responses).toHaveLength(1)
  expect(responses[0]?.[CONTENT_ITEMS]).toStrictEqual([
    expect.objectContaining({
      title: "LTI course",
      custom: { target: expect.stringMatching(/^course:/) },
      lineItem: { scoreMaximum: 1 },
    }),
    expect.objectContaining({
      custom: { target: `chapter:${COURSE_CHAPTER_ID}` },
      lineItem: { scoreMaximum: 1 },
    }),
  ])
})
