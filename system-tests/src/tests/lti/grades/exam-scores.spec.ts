import { expect, type Page, test } from "@playwright/test"

import { DIALOG_PROVIDER_DIALOG_TEST_ID } from "@/shared-module/components/components/dialogProvider/testIds"
import accessibilityCheck from "@/utils/accessibilityCheck"
import { getExerciseRegion } from "@/utils/courseMaterialActions"
import { getJson, ORIGIN } from "@/utils/creditRegistration"
import { respondToConfirmDialog } from "@/utils/dialogs"
import { ADMIN_STORAGE_STATE } from "@/utils/fixtures"
import { getExerciseTaskFrame, waitForMessageChannelIframesToBeReady } from "@/utils/iframeLocators"
import {
  getAcceptedMockScores,
  getMockScoreRequests,
  MOCK_LTI_PLATFORM_URL,
  MOCK_PLATFORM_REGISTRATION_ID,
  newMockPlatformSession,
  setMockServiceFault,
  startMockLaunch,
} from "@/utils/lti/mockPlatform"
import { removeLtiLinksOfUser } from "@/utils/lti/userLinks"
import { waitForSuccessNotification } from "@/utils/notificationUtils"
import { tableCell } from "@/utils/tableRows"

/** Seeded by `seed_lti/grades.rs`: graded by hand, two exercises of 1 point. The learner of
 * `account-links.spec.ts` is enrolled in it too. */
const EXAM_ID = "171a0000-0000-4a5e-9e6e-c0de0000b002"
const ORGANIZATION_ID = "171a0000-0000-4a5e-9e6e-c0de00000000"
const EXAM_URL = `${ORIGIN}/org/lti/exams/${EXAM_ID}`
const EXAMS_API = `${ORIGIN}/api/v0/main-frontend/exams`
const EXERCISE = "Multiple choice with feedback"
/** Accounts are linked one to one per platform, so no other LTI spec may link this one. */
const LEARNER = "student3@example.com"
/** From `seed_users.rs`. */
const LEARNER_ID = "6b9b61f2-012a-4dc2-9e35-5da81cd3936b"

interface ExamSubmission {
  exercise: { id: string }
  user_exercise_state: { id: string }
}

test.use({ storageState: `src/states/${LEARNER}.json` })

test.beforeAll(({ browser }) => removeLtiLinksOfUser(browser, LEARNER_ID))

/** Sends what is due. The `lti-syncer` program may be faster, so tests poll for the result. */
const sync = async (page: Page) => {
  const response = await page.request.post(
    `${MOCK_LTI_PLATFORM_URL}/syncer/tick?registration_id=${MOCK_PLATFORM_REGISTRATION_ID}`,
  )
  expect(response.ok()).toBe(true)
}

const getOnlySubmission = async (teacherPage: Page): Promise<ExamSubmission> => {
  const url = `${EXAMS_API}/${EXAM_ID}/submissions-with-exam-id`
  const [submission] = (await getJson<ExamSubmission[][]>(teacherPage.request, url)).flat()
  if (!submission) {
    throw new Error("No learner who has ended the exam has answered it")
  }
  return submission
}

test("Exam points reach the platform only after the exam has ended and the grades are published", async ({
  page,
  browser,
}) => {
  test.slow()
  const session = newMockPlatformSession()
  const learner = `learner-${session}`
  const contextTitle = `Exam ${session}`
  const teacherContext = await browser.newContext({ storageState: ADMIN_STORAGE_STATE })
  const teacherPage = await teacherContext.newPage()

  const postJson = async (url: string, data: unknown) => {
    const response = await teacherPage.request.post(url, { data })
    expect(response.ok()).toBe(true)
  }
  const setExamEnd = (endsAt: Date) =>
    postJson(`${EXAMS_API}/${EXAM_ID}/edit-exam`, {
      name: "LTI graded exam",
      starts_at: new Date(Date.now() - 24 * 60 * 60 * 1000).toISOString(),
      ends_at: endsAt.toISOString(),
      time_minutes: 60,
      minimum_points_treshold: 0,
      organization_id: ORGANIZATION_ID,
      grade_manually: true,
    })
  const manageUrl = `${ORIGIN}/manage/exams/${EXAM_ID}`
  const table = teacherPage.getByRole("grid", {
    name: `Scores sent to Mock LTI platform, ${contextTitle}`,
  })
  const row = table.getByRole("row").filter({ has: teacherPage.getByRole("button") })
  const resend = async () => {
    await waitForSuccessNotification(
      teacherPage,
      async () => {
        await row.getByRole("button", { name: "Send again" }).click()
      },
      "The score will be sent again soon.",
    )
  }

  await test.step("The learner opens the exam from the platform and answers", async () => {
    await setExamEnd(new Date(Date.now() + 24 * 60 * 60 * 1000))
    await startMockLaunch(page, session, { sub: learner, target: `exam:${EXAM_ID}`, contextTitle })
    await page.getByRole("button", { name: "Connect and continue" }).click()
    await page.waitForURL(EXAM_URL)
    await page.getByRole("button", { name: "Start the exam!" }).click()
    await respondToConfirmDialog(page, true)
    await waitForMessageChannelIframesToBeReady(page)
    const exercise = getExerciseRegion(page, EXERCISE)
    await getExerciseTaskFrame(exercise, 1).getByRole("button", { name: "cargo" }).click()
    await exercise.getByRole("button", { name: "Submit" }).click()
    await exercise.getByRole("button", { name: "Try again" }).waitFor()
    // Teachers get only the answers of learners who have ended the exam.
    await waitForSuccessNotification(page, async () => {
      // After an answer the page may scroll back to the exercise under the pointer, and lose the press.
      await expect(async () => {
        await page.getByRole("button", { name: "End exam" }).click()
        await page.getByTestId(DIALOG_PROVIDER_DIALOG_TEST_ID).waitFor({ timeout: 1000 })
      }).toPass()
      await respondToConfirmDialog(page, true)
    })
  })

  await test.step("Nothing is sent before the grades are published", async () => {
    // The table lists a score once a pass has looked at it.
    await sync(page)
    await teacherPage.goto(manageUrl)
    await expect(row).toContainText("Waiting")
    await expect(row).toContainText("Scores are sent after the exam has ended.")
    await accessibilityCheck(teacherPage, "LTI scores of an exam")
    await resend()
    await sync(page)
    // Results become final five minutes after the end.
    await setExamEnd(new Date(Date.now() - 10 * 60 * 1000))
    await resend()
    await sync(page)
    await teacherPage.reload()
    await expect(row).toContainText("Waiting")
    await expect(row).toContainText("An answer has no grade yet.")
    expect(await getMockScoreRequests(page.request, session)).toStrictEqual([])
  })

  await test.step("A grade that is not published stays here", async () => {
    const answered = await getOnlySubmission(teacherPage)
    await postJson(`${ORIGIN}/api/v0/main-frontend/teacher-grading-decisions`, {
      user_exercise_state_id: answered.user_exercise_state.id,
      exercise_id: answered.exercise.id,
      action: "CustomPoints",
      manual_points: 0.5,
      justification: "Ok",
      hidden: true,
      reset_exercise: false,
    })
    await resend()
    await sync(page)
    await teacherPage.reload()
    await expect(row).toContainText("A grade is not published yet.")
    expect(await getMockScoreRequests(page.request, session)).toStrictEqual([])
  })

  await test.step("A refusal by the platform is shown to the teacher", async () => {
    await setMockServiceFault(page.request, session, "scores", { status: 403, times: 1 })
    await teacherPage.goto(`${manageUrl}/questions`)
    await waitForSuccessNotification(teacherPage, async () => {
      await teacherPage.getByRole("button", { name: "Publish grading results" }).click()
      await respondToConfirmDialog(teacherPage, true)
    })
    await expect(async () => {
      await sync(page)
      await teacherPage.goto(manageUrl)
      await expect(row).toContainText("The platform answered 403", { timeout: 5000 })
    }).toPass()
  })

  await test.step("Sent again, the points arrive", async () => {
    await resend()
    await expect(async () => {
      await sync(page)
      const [accepted] = await getAcceptedMockScores(page.request, session, learner)
      expect(accepted?.score).toMatchObject({
        scoreGiven: 0.5,
        scoreMaximum: 2,
        activityProgress: "Completed",
        gradingProgress: "FullyGraded",
      })
    }).toPass()
    await teacherPage.reload()
    await expect(tableCell(row, "Sent", { exact: true })).toBeVisible()
  })

  await teacherContext.close()
})
