import type { APIRequestContext } from "@playwright/test"
import { expect, test } from "@playwright/test"

import { answerQuiz } from "@/utils/courseMaterialActions"
import { getJson, ORIGIN } from "@/utils/creditRegistration"
import { storageStateOf } from "@/utils/languageVersions"
import {
  getAcceptedMockScores,
  newMockPlatformSession,
  startMockLaunch,
} from "@/utils/lti/mockPlatform"
import { removeLtiLinksOfUser } from "@/utils/lti/userLinks"
import { waitForSuccessNotification } from "@/utils/notificationUtils"

/** From `seed_lti/grades.rs`: two exercises worth a point each, published to the mock platform. */
const COURSE_ID = "171a0b03-0000-4a5e-9e6e-c0de00000000"
const COURSE_INSTANCE_ID = "171a0b03-0001-4a5e-9e6e-c0de00000000"
const COURSE_URL = `${ORIGIN}/org/lti/courses/lti-scores-course`

/** Accounts are linked one to one per platform, so no other spec may link this one. */
const LEARNER = "student4@example.com"
/** From `seed_users.rs`. */
const LEARNER_USER_ID = "bc403a82-1e8b-4274-acc8-d765648ef698"

/** The syncer starts a pass every five seconds. */
const SCORE_TIMEOUT = 60_000

const session = newMockPlatformSession()
const LEARNER_SUB = `course-scores-${session}`

const expectLatestScore = async (request: APIRequestContext, scoreGiven: number) => {
  await expect
    .poll(async () => (await getAcceptedMockScores(request, session, LEARNER_SUB)).at(-1)?.score, {
      timeout: SCORE_TIMEOUT,
    })
    .toMatchObject({ scoreGiven, scoreMaximum: 2, gradingProgress: "FullyGraded" })
}

test.beforeAll(({ browser }) => removeLtiLinksOfUser(browser, LEARNER_USER_ID))

test("Course points reach the platform", async ({ browser }) => {
  test.slow()
  const studentContext = await browser.newContext({ storageState: storageStateOf(LEARNER) })
  const student = await studentContext.newPage()

  await test.step("Points from before the first launch are sent", async () => {
    await answerQuiz(student, `${COURSE_URL}/chapter-1/exercise-1`, true)
    const course = await getJson<{ course_language_group_id: string }>(
      student.request,
      `${ORIGIN}/api/v0/course-material/courses/${COURSE_ID}`,
    )
    await startMockLaunch(student, session, {
      sub: LEARNER_SUB,
      target: `course:${course.course_language_group_id}`,
    })
    await student.getByRole("button", { name: "Connect and continue" }).click()
    await student.waitForURL(`${COURSE_URL}**`)
    await expectLatestScore(student.request, 1)
  })

  await test.step("So is a later answer", async () => {
    await answerQuiz(student, `${COURSE_URL}/chapter-1/exercise-2`, true)
    await expectLatestScore(student.request, 2)
  })

  await test.step("The teacher's points override the automatic ones", async () => {
    const teacherContext = await browser.newContext({
      storageState: storageStateOf("teacher@example.com"),
    })
    const teacher = await teacherContext.newPage()
    await teacher.goto(
      `${ORIGIN}/manage/course-instances/${COURSE_INSTANCE_ID}/course-status-summary-for-user/${LEARNER_USER_ID}`,
    )
    const exercise = teacher.getByTestId("exercise-status").filter({ hasText: "Exercise 1" })
    await exercise.getByRole("button", { name: "View details" }).click()
    await exercise.getByRole("button", { name: "Grade" }).click()
    await teacher.getByRole("slider").fill("0.5")
    await waitForSuccessNotification(teacher, async () => {
      await teacher.getByRole("button", { name: "Save grading decision" }).click()
    })
    await expectLatestScore(student.request, 1.5)
    await teacherContext.close()
  })

  await studentContext.close()
})
