import { expect, test } from "@playwright/test"

import { answerQuiz } from "@/utils/courseMaterialActions"
import { getJson, ORIGIN } from "@/utils/creditRegistration"
import { submitDialog } from "@/utils/dialogs"
import { signUp } from "@/utils/flows/signup.flow"
import { storageStateOf } from "@/utils/languageVersions"
import {
  getMockScoreRequests,
  newMockPlatformSession,
  setMockServiceFault,
  startMockLaunch,
} from "@/utils/lti/mockPlatform"
import { waitForSuccessNotification } from "@/utils/notificationUtils"
import { tableCells } from "@/utils/tableRows"

/** From `seed_lti/grades.rs`: two exercises worth a point each. `course-scores.spec.ts` uses it too,
 * through a link of its own. */
const COURSE_ID = "171a0b03-0000-4a5e-9e6e-c0de00000000"
const COURSE_PATH = "/org/lti/courses/lti-scores-course"
const COURSE_URL = `${ORIGIN}${COURSE_PATH}`

/** An answer after which the syncer does not try again by itself. */
const REFUSED_FOR_GOOD = 410
const LINK_TITLE = "Exercises of <b>week 1</b>"
/** The syncer starts a pass every five seconds. */
const SCORE_TIMEOUT = 60_000

test("A teacher sends the scores of a course link again", async ({ page, browser }) => {
  test.slow()
  const session = newMockPlatformSession()
  const sub = `course-resend-${session}`
  const contextTitle = `Resend ${session}`
  const getStatuses = async () =>
    (await getMockScoreRequests(page.request, session)).map(({ status }) => status)

  await test.step("The platform refuses the score", async () => {
    await signUp(page, {
      firstName: "Resend",
      lastName: "Learner",
      email: `lti-${session}@example.com`,
      password: "course-resend-learner",
      returnTo: COURSE_PATH,
    })
    await page.waitForURL(`${COURSE_URL}**`)
    await answerQuiz(page, `${COURSE_URL}/chapter-1/exercise-1`, true)
    const course = await getJson<{ course_language_group_id: string }>(
      page.request,
      `${ORIGIN}/api/v0/course-material/courses/${COURSE_ID}`,
    )
    await setMockServiceFault(page.request, session, "scores", {
      status: REFUSED_FOR_GOOD,
      times: 1,
    })
    await startMockLaunch(page, session, {
      sub,
      target: `course:${course.course_language_group_id}`,
      contextTitle,
      resourceLinkTitle: LINK_TITLE,
    })
    await page.getByRole("button", { name: "Connect and continue" }).click()
    await page.waitForURL(`${COURSE_URL}**`)
    await expect.poll(getStatuses, { timeout: SCORE_TIMEOUT }).toStrictEqual([REFUSED_FOR_GOOD])
  })

  const teacherContext = await browser.newContext({
    storageState: storageStateOf("teacher@example.com"),
  })
  const teacherPage = await teacherContext.newPage()

  await test.step("The teacher sees why and sends it again", async () => {
    await teacherPage.goto(`${ORIGIN}/manage/courses/${COURSE_ID}/other/lti`)
    const link = `The whole course: LTI scores course, Mock LTI platform, ${contextTitle}, ${LINK_TITLE}`
    const row = teacherPage
      .getByRole("grid", { name: "Scores sent to platforms" })
      .getByRole("row")
      .filter({ hasText: contextTitle })
    await expect(row).toContainText(LINK_TITLE)
    // The columns are Opens, Platform, Waiting, Not sent and State.
    await expect(tableCells(row).nth(2)).toHaveAccessibleName("0")
    await expect(tableCells(row).nth(3)).toHaveAccessibleName("1")
    await expect(row).toContainText("The platform did not accept the score.")
    await row.getByRole("button", { name: `Send again: ${link}`, exact: true }).click()
    const dialog = teacherPage.getByRole("dialog", { name: `Send the scores of “${link}” again?` })
    expect(await getStatuses()).toStrictEqual([REFUSED_FOR_GOOD])
    await waitForSuccessNotification(
      teacherPage,
      () => submitDialog(dialog, "Send again"),
      "The learners’ scores will be sent again soon.",
    )
  })

  await test.step("The platform receives the score", async () => {
    await expect
      .poll(getStatuses, { timeout: SCORE_TIMEOUT })
      .toStrictEqual([REFUSED_FOR_GOOD, 204])
    const received = (await getMockScoreRequests(page.request, session)).at(-1)
    expect(received?.score).toMatchObject({
      userId: sub,
      scoreGiven: 1,
      scoreMaximum: 2,
      gradingProgress: "FullyGraded",
    })
  })

  await teacherContext.close()
})
