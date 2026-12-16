import type { BrowserContext, Page } from "@playwright/test"
import { test } from "@playwright/test"

import { respondToConfirmDialog } from "@/utils/dialogs"
import { selectOrganization } from "@/utils/organizationUtils"

import { ChapterSelector } from "../utils/components/ChapterSelector"
import { Topbar } from "../utils/components/Topbar"
import { selectCourseInstanceIfPrompted } from "../utils/courseMaterialActions"
import { getExerciseTaskFrame } from "../utils/iframeLocators"
test.use({
  storageState: "src/states/teacher@example.com.json",
})

// Exercise iframes mount as their data loads, so the first iframe on the page may belong to a
// different exercise than the first Submit button.
const exerciseOnPage = (page: Page) =>
  page.getByRole("region").filter({ has: page.getByRole("heading", { name: "Exercise 1.2" }) })

test("Resetting teacher's own progress resets points", async ({ page }) => {
  await page.goto("http://project-331.local/organizations")
  await selectOrganization(page, "University of Helsinki, Department of Mathematics and Statistics")
  await page.getByRole("link", { name: "Reset progress", exact: true }).click()
  await selectCourseInstanceIfPrompted(page)
  const chapterSelector = new ChapterSelector(page)
  await chapterSelector.clickChapter(1)
  await page.getByRole("link", { name: "2 Page 2" }).click()
  const exercise = exerciseOnPage(page)
  await getExerciseTaskFrame(exercise, 1).getByRole("checkbox", { name: "b" }).click()
  await exercise.getByRole("button", { name: "Submit" }).click()
  await page.getByText("Good job!").waitFor()
  // await page.getByText("Points:1/1").waitFor()
  await page.locator('div.points:has-text("1/1")').waitFor()
  const topbar = new Topbar(page)
  await topbar.quickActions.clickItem("Manage course")

  await page.getByRole("button", { name: "Reset my own progress on the course" }).click()
  await respondToConfirmDialog(page, true)
  await page.getByText("Successfully deleted").waitFor()
  await page.goto(
    "http://project-331.local/org/uh-mathstat/courses/reset-progress/chapter-1/page-2",
  )
  await page.getByText("0/1").first().waitFor()
  await page.getByText("1/1").waitFor({ state: "hidden" })
  await page.getByRole("button", { name: "try again" }).waitFor({ state: "hidden" })
})

test("Teacher can reset progress for all students on draft courses", async ({ page, browser }) => {
  let studentContext: BrowserContext | null = null
  try {
    studentContext = await browser.newContext({
      storageState: "src/states/student1@example.com.json",
    })
    const studentPage = await studentContext.newPage()
    await studentPage.goto("http://project-331.local/organizations")
    await selectOrganization(
      studentPage,
      "University of Helsinki, Department of Mathematics and Statistics",
    )
    await studentPage.getByRole("link", { name: "Reset progress", exact: true }).click()
    await selectCourseInstanceIfPrompted(studentPage)
    const studentChapterSelector = new ChapterSelector(studentPage)
    await studentChapterSelector.clickChapter(1)
    await studentPage.getByRole("link", { name: "2 Page 2" }).click()
    const exercise = exerciseOnPage(studentPage)
    await getExerciseTaskFrame(exercise, 1).getByRole("checkbox", { name: "b" }).click()
    await exercise.getByRole("button", { name: "Submit" }).click()
    await studentPage.getByText("Good job!").waitFor()
    await studentPage.getByText("1/1").waitFor()
    await page.goto("http://project-331.local/org/uh-mathstat")
    await page.locator(`[aria-label="Manage course 'Reset progress'"]`).click()

    await page
      .getByRole("button", {
        name: "Reset my own progress on the course",
      })
      .waitFor()
    // The course is not a draft course so there should be no button to reset progress for all students
    await page
      .getByRole("button", {
        name: "Reset progress for all students on the course (works only on draft courses)",
      })
      .waitFor({ state: "hidden" })

    // Chang the course to a draft course
    await page.getByRole("button", { name: "Edit", exact: true }).click()
    await page.getByRole("checkbox", { name: "Draft" }).check()
    await page.getByRole("button", { name: "Update", exact: true }).click()
    await page.getByRole("heading", { name: "Reset progress (Draft)" }).waitFor()

    await page
      .getByRole("button", {
        name: "Reset progress for all students on the course (works only on draft courses)",
      })
      .click()
    await respondToConfirmDialog(page, true)
    await page.getByText("Successfully deleted").waitFor()
    // Change the course back to a non-draft course so that the student can access it
    await page.getByRole("button", { name: "Edit", exact: true }).click()
    await page.getByRole("checkbox", { name: "Draft" }).uncheck()
    await page.getByRole("button", { name: "Update", exact: true }).click()
    await page.getByRole("heading", { name: "Reset progress (Draft)" }).waitFor({ state: "hidden" })

    // After this the student should not have any points
    await studentPage.goto(
      "http://project-331.local/org/uh-mathstat/courses/reset-progress/chapter-1/page-2",
    )
    await studentPage.getByText("0/1").first().waitFor()
    await studentPage.getByText("1/1").waitFor({ state: "hidden" })
    await studentPage.getByRole("button", { name: "try again" }).waitFor({ state: "hidden" })
  } finally {
    // oxlint-disable-next-line playwright/no-conditional-in-test
    if (studentContext !== null) {
      await studentContext.close()
    }
  }
})
