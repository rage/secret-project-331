import { expect, test } from "@playwright/test"

import { getExerciseRegion } from "@/utils/courseMaterialActions"
import { ORIGIN } from "@/utils/creditRegistration"
import { respondToConfirmDialog } from "@/utils/dialogs"
import { ADMIN_STORAGE_STATE } from "@/utils/fixtures"
import { getExerciseTaskFrame, waitForMessageChannelIframesToBeReady } from "@/utils/iframeLocators"
import {
  getAcceptedMockScores,
  MOCK_LTI_PLATFORM_URL,
  MOCK_PLATFORM_FAILING_CLIENT_ID,
  MOCK_PLATFORM_FAILING_REGISTRATION_ID,
  newMockPlatformSession,
  setMockServiceFault,
  startMockLaunch,
} from "@/utils/lti/mockPlatform"
import { removeLtiLinksOfUser } from "@/utils/lti/userLinks"
import { waitForSuccessNotification } from "@/utils/notificationUtils"

/** Seeded by `seed_lti/grades.rs` for this spec alone: graded automatically. */
const EXAM_ID = "171a0000-0000-4a5e-9e6e-c0de0000b004"
const ORGANIZATION_ID = "171a0000-0000-4a5e-9e6e-c0de00000000"
const EXAM_URL = `${ORIGIN}/org/lti/exams/${EXAM_ID}`
const LTI_API = `${ORIGIN}/api/v0/main-frontend/lti`
/** Specs remove the platform links of their accounts, so no other LTI spec may link this one. */
const LEARNER = "student1@example.com"
/** From `seed_users.rs`. */
const LEARNER_ID = "02364d40-2aac-4763-8a06-2381fd298d79"
/** Pauses last 5 to 30 seconds in test mode. */
const PAUSE_TIMEOUT = 90_000

test.use({ storageState: `src/states/${LEARNER}.json` })

test.beforeAll(({ browser }) => removeLtiLinksOfUser(browser, LEARNER_ID))

test("A platform that keeps failing gets no scores until it works again", async ({
  page,
  browser,
}) => {
  test.setTimeout(5 * 60 * 1000)
  const session = newMockPlatformSession()
  const learner = `learner-${session}`
  const contextTitle = `Protection ${session}`
  const adminContext = await browser.newContext({ storageState: ADMIN_STORAGE_STATE })
  const adminPage = await adminContext.newPage()

  const setExamEnd = async (endsAt: Date) => {
    const url = `${ORIGIN}/api/v0/main-frontend/exams/${EXAM_ID}/edit-exam`
    const response = await adminPage.request.post(url, {
      data: {
        name: "LTI delivery protection exam",
        starts_at: new Date(Date.now() - 24 * 60 * 60 * 1000).toISOString(),
        ends_at: endsAt.toISOString(),
        time_minutes: 60,
        minimum_points_treshold: 0,
        organization_id: ORGANIZATION_ID,
        grade_manually: false,
      },
    })
    expect(response.ok()).toBe(true)
  }
  const examRow = adminPage
    .getByRole("grid", { name: `Scores sent to Failing LTI platform, ${contextTitle}` })
    .getByRole("row")
    .filter({ has: adminPage.getByRole("button") })
  /** Makes the score due and sends what is due. The `lti-syncer` program may be faster. */
  const resendAndSync = async () => {
    await adminPage.goto(`${ORIGIN}/manage/exams/${EXAM_ID}`)
    await waitForSuccessNotification(
      adminPage,
      async () => {
        await examRow.getByRole("button", { name: "Send again" }).click()
      },
      "The score will be sent again soon.",
    )
    const response = await adminPage.request.post(
      `${MOCK_LTI_PLATFORM_URL}/syncer/tick?registration_id=${MOCK_PLATFORM_FAILING_REGISTRATION_ID}`,
    )
    expect(response.ok()).toBe(true)
  }
  const platformRow = adminPage
    .getByRole("grid", { name: "Platforms" })
    .getByRole("row")
    .filter({ hasText: "Failing LTI platform" })

  await test.step("The learner opens the exam from the platform and answers", async () => {
    await setExamEnd(new Date(Date.now() + 24 * 60 * 60 * 1000))
    // A timeout counts against the whole platform. A 500 could be about this one link.
    await setMockServiceFault(page.request, session, "scores", { status: 408 })
    await startMockLaunch(page, session, {
      sub: learner,
      target: `exam:${EXAM_ID}`,
      clientId: MOCK_PLATFORM_FAILING_CLIENT_ID,
      contextTitle,
    })
    await page.getByRole("button", { name: "Connect and continue" }).click()
    await page.waitForURL(EXAM_URL)
    await page.getByRole("button", { name: "Start the exam!" }).click()
    await respondToConfirmDialog(page, true)
    await waitForMessageChannelIframesToBeReady(page)
    const exercise = getExerciseRegion(page, "Multiple choice with feedback")
    await getExerciseTaskFrame(exercise, 1).getByRole("button", { name: "cargo" }).click()
    await exercise.getByRole("button", { name: "Submit" }).click()
    await exercise.getByRole("button", { name: "Try again" }).waitFor()
    // Results become final five minutes after the end.
    await setExamEnd(new Date(Date.now() - 10 * 60 * 1000))
  })

  await test.step("After repeated failures the platform is shown as failing", async () => {
    await expect(async () => {
      await resendAndSync()
      await adminPage.goto(`${ORIGIN}/manage/lti/platforms`)
      await expect(platformRow).toContainText("Failing since", { timeout: 2000 })
    }).toPass({ timeout: PAUSE_TIMEOUT })
    expect(await getAcceptedMockScores(page.request, session, learner)).toStrictEqual([])
  })

  await test.step("A connection check finds the platform working", async () => {
    await setMockServiceFault(page.request, session, "scores", {})
    const response = await adminPage.request.post(
      `${LTI_API}/service-calls/registrations/${MOCK_PLATFORM_FAILING_REGISTRATION_ID}/check-connection`,
    )
    expect(response.ok()).toBe(true)
    expect(await response.json()).toMatchObject({
      is_complete: true,
      token: { outcome: "works" },
      line_items: { outcome: "works" },
    })
  })

  await test.step("The score arrives and sending is not paused", async () => {
    await expect(async () => {
      await resendAndSync()
      const [accepted] = await getAcceptedMockScores(page.request, session, learner)
      expect(accepted?.score).toMatchObject({ scoreMaximum: 2, gradingProgress: "FullyGraded" })
    }).toPass({ timeout: PAUSE_TIMEOUT })
    await adminPage.goto(`${ORIGIN}/manage/lti/platforms`)
    await expect(platformRow).toContainText("Not paused")
  })

  await adminContext.close()
})
