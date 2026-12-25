import type { BrowserContext, Page } from "@playwright/test"
import { decodeJwt } from "jose"

import accessibilityCheck from "@/utils/accessibilityCheck"
import { saveCMSPage } from "@/utils/cmsUtils"
import { ORIGIN } from "@/utils/creditRegistration"
import { ADMIN_STORAGE_STATE, expect, test } from "@/utils/fixtures"
import { LTI_CLAIM, playTool } from "@/utils/lti/browserTool"
import { authorizeTool } from "@/utils/lti/servicesTool"
import { continuePastToolNotice } from "@/utils/lti/toolNotice"
import { createCoursePage, openCoursePageInEditor } from "@/utils/manageCoursePages"
import { waitForSuccessNotification } from "@/utils/notificationUtils"
import { tableRowByCell } from "@/utils/tableRows"
import waitForSpinnersToDisappear from "@/utils/waitForSpinnersToDisappear"

/** From `seed_lti/services.rs`, where the tool has scored student 4 but not student 5. */
const COURSE_ID = "171d0000-0000-4a5e-9e6e-c0de00000020"
const LINK_ID = "171d0000-0000-4a5e-9e6e-c0de00000023"
const EXERCISE_ID = "171d0000-0000-4a5e-9e6e-c0de00000024"
const EXERCISE_PAGE = `${ORIGIN}/org/lti/courses/lti-exercise/chapter-1/simulation`
/** The markup is part of the comment: a tool's comment is shown as plain text. */
const COMMENT = "The <b>last</b> part is missing."
const SCORE_SCOPE = "https://purl.imsglobal.org/spec/lti-ags/scope/score"
const AGS_CLAIM = "https://purl.imsglobal.org/spec/lti-ags/claim/endpoint"
const WAITING =
  "This exercise is done in an external tool. Your points appear here once the tool has sent them."

const expectNothingToSubmit = async (page: Page) => {
  await expect(page.getByRole("button", { name: "Submit" })).toHaveCount(0)
  await expect(page.getByRole("button", { name: "Try again" })).toHaveCount(0)
}

/** Opens the tool from the exercise and returns what the platform told the tool. */
const openTool = async (page: Page, context: BrowserContext) => {
  const link = page.getByRole("link", { name: "Open Simulation" })
  await expect(link).toHaveAttribute("target", "_blank")
  const url = (await link.getAttribute("href")) ?? ""

  const toolWindow = await context.newPage()
  const received = await playTool(toolWindow)
  await toolWindow.goto(url)
  await continuePastToolNotice(
    toolWindow,
    toolWindow.getByRole("heading", { name: "Launched the tool" }),
  )
  await toolWindow.close()
  return decodeJwt(received.launch?.get("id_token") ?? "")
}

test.describe("A learner whom the tool has scored", () => {
  test.use({ storageState: "src/states/student4@example.com.json" })

  test("sees the points and the tool's comment", async ({ page }) => {
    await page.goto(EXERCISE_PAGE)
    await expect(page.getByTestId("exercise-points")).toContainText("7.5/10")
    await expect(page.getByText("Run the simulation twice.")).toBeVisible()
    await expect(page.getByText(COMMENT)).toBeVisible()
    await expect(page.getByText(WAITING)).toBeHidden()
    await expectNothingToSubmit(page)
    await accessibilityCheck(page, "LTI exercise with a score")
  })
})

test.describe("A learner whom the tool has not scored", () => {
  test.use({ storageState: "src/states/student5@example.com.json" })

  test("is told where the points come from", async ({ page }) => {
    await page.goto(EXERCISE_PAGE)
    await expect(page.getByText(WAITING)).toBeVisible()
    await expect(page.getByTestId("exercise-points")).toContainText("0/10")
    await expectNothingToSubmit(page)
  })

  test("opens the tool", async ({ page, context }) => {
    await page.goto(EXERCISE_PAGE)
    const claims = await openTool(page, context)
    expect(claims[`${LTI_CLAIM}/resource_link`]).toMatchObject({ id: LINK_ID })
    expect(claims[`${LTI_CLAIM}/context`]).toMatchObject({ id: COURSE_ID })
  })
})

// No other test may depend on this learner's points.
test.describe("A learner who works in the tool", () => {
  test.use({ storageState: "src/states/student3@example.com.json" })

  test("sees the tool's score after coming back", async ({ page, context, request }) => {
    await page.goto(EXERCISE_PAGE)
    const claims = await openTool(page, context)

    const { lineitem: lineItem } = claims[AGS_CLAIM] as { lineitem: string }
    // A new comment each time, so that a rerun does not pass on the previous score.
    const comment = `Scored at ${Date.now()}`
    const response = await request.post(`${lineItem}/scores`, {
      headers: {
        ...(await authorizeTool(request, SCORE_SCOPE)),
        "Content-Type": "application/vnd.ims.lis.v1.score+json",
      },
      data: JSON.stringify({
        userId: claims.sub,
        scoreGiven: 80,
        scoreMaximum: 100,
        activityProgress: "Completed",
        gradingProgress: "FullyGraded",
        timestamp: new Date().toISOString(),
        comment,
      }),
    })
    expect(response.status()).toBe(204)

    // The browser sends this when the learner comes back to the tab; headless ones do not.
    await page.evaluate(() => window.dispatchEvent(new Event("visibilitychange")))
    await expect(page.getByText(comment)).toBeVisible()
    await expect(page.getByTestId("exercise-points")).toContainText("8/10")
    await expect(page.getByText(WAITING)).toBeHidden()
  })
})

test.describe("A teacher", () => {
  test.use({ storageState: ADMIN_STORAGE_STATE })

  test("sees the tool's points and comment in the submission", async ({ page }) => {
    await page.goto(`${ORIGIN}/manage/exercises/${EXERCISE_ID}/submissions`)
    // Other tests add submissions of other learners.
    await tableRowByCell(page, "student4@example.com").getByRole("link").click()
    await expect(page.getByText("An external tool graded this exercise.")).toBeVisible()
    await expect(page.getByText("Points from the tool: 7.5 / 10")).toBeVisible()
    await expect(page.getByText(COMMENT)).toBeVisible()
  })

  test("renames the exercise and it stays an exercise of the tool", async ({ page }) => {
    await page.goto(`${ORIGIN}/manage/courses/${COURSE_ID}/pages`)
    await waitForSpinnersToDisappear(page)
    await openCoursePageInEditor(page, "Simulation", { chapterNumber: 1 })

    // The editor can take longer than the default timeout to load.
    await expect(page.getByText("External tool", { exact: true })).toBeVisible({ timeout: 30_000 })
    for (const name of ["Add slide", "Add task", "Delete task"]) {
      await expect(page.getByRole("button", { name })).toHaveCount(0)
    }
    await expect(page.getByText("Limit number of tries")).toHaveCount(0)

    // Save is disabled until something changes, also when the test runs again.
    const name = `Simulation ${Date.now()}`
    const nameField = page.getByLabel("Exercise name", { exact: true })
    await nameField.fill(name)
    await saveCMSPage(page)

    await page.reload()
    await expect(nameField).toHaveValue(name, { timeout: 30_000 })
    await expect(page.getByText("External tool", { exact: true })).toBeVisible()
  })

  test("creates an exercise of a tool", async ({ page }) => {
    // A name of its own, so that the test can run again.
    const title = `Tool exercise ${Date.now()}`
    await page.goto(`${ORIGIN}/manage/courses/${COURSE_ID}/pages`)
    await waitForSpinnersToDisappear(page)
    await createCoursePage(page, { chapterNumber: 1 }, title)
    await openCoursePageInEditor(page, title, { chapterNumber: 1 })

    await page.getByLabel("Add block").click()
    await page.getByPlaceholder("Search").fill("exercise")
    await page.getByRole("option", { name: "Exercise", exact: true }).click()
    await page.getByLabel("Exercise name", { exact: true }).fill(title)

    const task = page.locator('[data-type="moocfi/exercise-task"]')
    await task.getByRole("button", { name: "Edit task" }).click()
    await task.getByRole("button", { name: "External tool", exact: true }).click()
    await expect(page.getByRole("button", { name: "Add slide" })).toHaveCount(0)
    await task.getByRole("button", { name: "Tool", exact: true }).click()
    await page.getByRole("option", { name: "Services test tool", exact: true }).click()
    await task.getByRole("textbox", { name: "Title" }).fill("New simulation")
    await task.getByRole("button", { name: "Add tool" }).click()
    await expect(task.getByText("Tool: Services test tool")).toBeVisible()

    await waitForSuccessNotification(page, async () => {
      // The tool's settings have a save button of the same name further down.
      await page.getByRole("button", { name: "Save", exact: true }).first().click()
    })
    await page.reload()
    await expect(page.getByLabel("Exercise name", { exact: true })).toHaveValue(title)
    await task.getByRole("button", { name: "Edit task" }).click()
    await expect(task.getByText("Tool: Services test tool")).toBeVisible()
    await expect(task.getByRole("textbox", { name: "Title" })).toHaveValue("New simulation")
  })
})
