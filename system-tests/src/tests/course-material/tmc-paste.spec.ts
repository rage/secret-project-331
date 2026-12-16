import { expect, type FrameLocator, type Page, test } from "@playwright/test"

import { selectCourseInstanceIfPrompted } from "../../utils/courseMaterialActions"

test.use({
  storageState: "src/states/student2@example.com.json",
  // See tmc-browser-exercise.spec.ts: the test runner's service worker needs a secure context.
  channel: "chromium",
  launchOptions: {
    args: ["--unsafely-treat-insecure-origin-as-secure=http://project-331.local"],
  },
})

// Seeded by seed_tmc_browser_exercise.rs.
const EXERCISE_PAGE =
  "http://project-331.local/org/uh-mathstat/courses/tmc-browser-exercise/chapter-1/hello-name"
const FAILING = 'print("Hello")\n'

function exerciseFrame(page: Page): FrameLocator {
  return page.frameLocator('iframe[title="Hello name"]')
}

test("a student shares failing code for help, staff open it and the student removes it", async ({
  page,
  browser,
}) => {
  // Loads Pyodide to run the tests.
  test.slow()
  await page.goto(EXERCISE_PAGE)
  await selectCourseInstanceIfPrompted(page)
  const frame = exerciseFrame(page)

  await test.step("failing tests offer help", async () => {
    await expect(frame.locator(".monaco-editor")).toBeVisible({ timeout: 30_000 })
    await frame.locator(".monaco-editor .view-lines").click()
    await page.keyboard.press("ControlOrMeta+A")
    await page.keyboard.insertText(FAILING)
    await frame.getByRole("button", { name: "Test" }).click()
    await expect(frame.getByRole("button", { name: "Need help?" })).toBeVisible({
      timeout: 60_000,
    })
  })

  let url = ""

  await test.step("the student creates a link", async () => {
    await frame.getByRole("button", { name: "Need help?" }).click()
    await frame.getByRole("button", { name: "Create link" }).click()
    const link = frame.getByLabel("Link to your code")
    await expect(link).toContainText("/shared-submissions/")
    url = (await link.textContent()) ?? ""
  })

  await test.step("course staff open the link and see the code", async () => {
    const teacher = await browser.newContext({
      storageState: "src/states/teacher@example.com.json",
    })
    const teacherPage = await teacher.newPage()
    await teacherPage.goto(url)
    // The page title is also announced in a hidden live region for a moment.
    await expect(teacherPage.locator("#maincontent").getByText("Shared copy")).toBeVisible()
    await expect(teacherPage.getByTestId("shared-submission-not-graded")).toBeVisible()
    await teacher.close()
  })

  await test.step("the link is listed in the student's settings", async () => {
    const settings = await page.context().newPage()
    await settings.goto("http://project-331.local/user-settings/permissions")
    await expect(settings.getByTestId("shared-links-list")).toContainText("Hello name")
    await settings.close()
  })

  await test.step("the student removes the link and it stops opening", async () => {
    await frame.getByRole("button", { name: "Remove link" }).click()
    await expect(frame.getByText("The link was removed. It no longer opens.")).toBeVisible()
    const after = await page.context().newPage()
    await after.goto(url)
    await expect(after.getByText("This shared submission could not be found.")).toBeVisible()
    await expect(after.getByTestId("shared-submission-not-graded")).toHaveCount(0)
    await after.close()
  })
})
