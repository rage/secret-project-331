import { expect, test } from "@playwright/test"

import { answerQuiz } from "@/utils/courseMaterialActions"
import { getJson, ORIGIN } from "@/utils/creditRegistration"
import { submitDialog } from "@/utils/dialogs"
import { signUp } from "@/utils/flows/signup.flow"
import { storageStateOf } from "@/utils/languageVersions"
import {
  getMockScoreRequests,
  MOCK_LTI_PLATFORM_URL,
  MOCK_PLATFORM_REGISTRATION_ID,
  newMockPlatformSession,
  startMockLaunch,
} from "@/utils/lti/mockPlatform"
import { waitForSuccessNotification } from "@/utils/notificationUtils"

/** From `seed_lti/grades.rs`: two exercises worth a point each. Other specs use it too, through links in
 * platform courses of their own. */
const COURSE_ID = "171a0b03-0000-4a5e-9e6e-c0de00000000"
const COURSE_PATH = "/org/lti/courses/lti-scores-course"
const COURSE_URL = `${ORIGIN}${COURSE_PATH}`
const PLATFORM = "Mock LTI platform"

/** The syncer starts a pass every five seconds. */
const SCORE_TIMEOUT = 60_000

test("A teacher stops the scores of one link and starts them again", async ({ page, browser }) => {
  test.slow()
  const session = newMockPlatformSession()
  const sub = `course-stop-${session}`
  const courseA = `Last year ${session}`
  const courseB = `This year ${session}`
  const getPoints = async (link: string) =>
    (await getMockScoreRequests(page.request, session))
      .filter(({ resource_link_id }) => resource_link_id === link)
      .map(({ score }) => score?.scoreGiven)

  await test.step("Both courses on the platform get the first point", async () => {
    await signUp(page, {
      firstName: "Stop",
      lastName: "Learner",
      email: `lti-${session}@example.com`,
      password: "course-stop-learner",
      returnTo: COURSE_PATH,
    })
    await page.waitForURL(`${COURSE_URL}**`)
    await answerQuiz(page, `${COURSE_URL}/chapter-1/exercise-1`, true)
    const course = await getJson<{ course_language_group_id: string }>(
      page.request,
      `${ORIGIN}/api/v0/course-material/courses/${COURSE_ID}`,
    )
    const target = `course:${course.course_language_group_id}`
    await startMockLaunch(page, session, {
      sub,
      target,
      resourceLinkId: "a",
      contextId: `a-${session}`,
      contextTitle: courseA,
    })
    await page.getByRole("button", { name: "Connect and continue" }).click()
    await page.waitForURL(`${COURSE_URL}**`)
    await startMockLaunch(page, session, {
      sub,
      target,
      resourceLinkId: "b",
      contextId: `b-${session}`,
      contextTitle: courseB,
    })
    await page.waitForURL(`${COURSE_URL}**`)
    for (const link of ["a", "b"]) {
      await expect.poll(() => getPoints(link), { timeout: SCORE_TIMEOUT }).toStrictEqual([1])
    }
  })

  const teacherContext = await browser.newContext({
    storageState: storageStateOf("teacher@example.com"),
  })
  const teacherPage = await teacherContext.newPage()
  const row = teacherPage
    .getByRole("grid", { name: "Scores sent to platforms" })
    .getByRole("row")
    .filter({ hasText: courseA })
  const linkA = `The whole course: LTI scores course, ${PLATFORM}, ${courseA}`

  await test.step("The teacher stops the scores of the first course's link", async () => {
    await teacherPage.goto(`${ORIGIN}/manage/courses/${COURSE_ID}/other/lti`)
    await row.getByRole("button", { name: `Stop: ${linkA}`, exact: true }).click()
    const dialog = teacherPage.getByRole("dialog", {
      name: `Stop sending the scores of “${linkA}”?`,
    })
    await waitForSuccessNotification(
      teacherPage,
      () => submitDialog(dialog, "Stop"),
      "No more scores of the link are sent.",
    )
    await expect(row).toContainText("Stopped")
    await expect(row.getByRole("button", { name: /^Send again/ })).toHaveCount(0)
  })

  await test.step("Only the second course gets the second point", async () => {
    await answerQuiz(page, `${COURSE_URL}/chapter-1/exercise-2`, true)
    await expect.poll(() => getPoints("b"), { timeout: SCORE_TIMEOUT }).toStrictEqual([1, 2])
    // The change has gone out, so one more pass handles whatever was still due.
    const response = await page.request.post(
      `${MOCK_LTI_PLATFORM_URL}/syncer/tick?registration_id=${MOCK_PLATFORM_REGISTRATION_ID}`,
    )
    expect(response.ok()).toBe(true)
    expect(await getPoints("a")).toStrictEqual([1])
  })

  await test.step("The first course gets the current score after the start", async () => {
    await row.getByRole("button", { name: `Start again: ${linkA}`, exact: true }).click()
    const dialog = teacherPage.getByRole("dialog", {
      name: `Start sending the scores of “${linkA}” again?`,
    })
    await waitForSuccessNotification(
      teacherPage,
      () => submitDialog(dialog, "Start again"),
      "The scores will be sent again soon.",
    )
    await expect(row.getByRole("button", { name: /^Send again/ })).toBeVisible()
    // A score that had slipped through the stop would be here too.
    await expect.poll(() => getPoints("a"), { timeout: SCORE_TIMEOUT }).toStrictEqual([1, 2])
  })

  await teacherContext.close()
})
