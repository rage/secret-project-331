import type { BrowserContext } from "@playwright/test"
import { expect, test } from "@playwright/test"

import { getExerciseRegion } from "@/utils/courseMaterialActions"
import { respondToConfirmDialog } from "@/utils/dialogs"
import {
  scrollLocatorsParentIframeToViewIfNeeded,
  waitForMessageChannelIframesToBeReady,
  getExerciseTaskFrame,
} from "@/utils/iframeLocators"
import { waitForSuccessNotification } from "@/utils/notificationUtils"
import { selectOrganization } from "@/utils/organizationUtils"
import { tableCell, tableCells, tableRowByCell } from "@/utils/tableRows"

test.use({
  storageState: "src/states/admin@example.com.json",
})

let context1: BrowserContext
let context2: BrowserContext
let context3: BrowserContext

test.beforeEach(async ({ browser }) => {
  context1 = await browser.newContext({ storageState: "src/states/student1@example.com.json" })
  context2 = await browser.newContext({ storageState: "src/states/student2@example.com.json" })
  context3 = await browser.newContext({ storageState: "src/states/teacher@example.com.json" })
})

test.afterEach(async () => {
  await context1.close()
  await context2.close()
  await context3.close()
})

test("Grade exams manually", async ({}) => {
  test.slow()
  const student1Page = await context1.newPage()
  const student2Page = await context2.newPage()
  const teacherPage = await context3.newPage()

  // Student1 goes to the exam page and submits answers and then ends exam
  await student1Page.goto(
    "http://project-331.local/org/uh-cs/exams/fee8bb0c-8629-477c-86eb-1785005143ae",
  )

  await student1Page.getByRole("button", { name: "Start the exam!" }).click()
  await respondToConfirmDialog(student1Page, true)
  await waitForMessageChannelIframesToBeReady(student1Page)

  await getExerciseTaskFrame(getExerciseRegion(student1Page, "Multiple choice with feedback"), 1)
    .getByRole("button", { name: "cargo" })
    .click()
  await student1Page
    .getByRole("region", { name: "Multiple choice with" })
    .getByRole("button", { name: "Submit" })
    .click()
  await student1Page.getByRole("button", { name: "Try again" }).waitFor()
  await scrollLocatorsParentIframeToViewIfNeeded(
    getExerciseTaskFrame(getExerciseRegion(student1Page, "Best exercise"), 1).getByRole(
      "checkbox",
      { name: "b" },
    ),
  )
  await getExerciseTaskFrame(getExerciseRegion(student1Page, "Best exercise"), 1)
    .getByRole("checkbox", { name: "b" })
    .click()
  await student1Page.getByRole("button", { name: "Submit" }).click()
  await student1Page.getByRole("button", { name: "Try again" }).nth(1).waitFor()

  await waitForSuccessNotification(student1Page, async () => {
    await student1Page.getByRole("button", { name: "End exam" }).click()
    await respondToConfirmDialog(student1Page, true)
  })

  // Student2 goes to the exam page and submits answers and then ends exam
  await student2Page.goto(
    "http://project-331.local/org/uh-cs/exams/fee8bb0c-8629-477c-86eb-1785005143ae",
  )

  await student2Page.getByRole("button", { name: "Start the exam!" }).click()
  await respondToConfirmDialog(student2Page, true)
  await waitForMessageChannelIframesToBeReady(student2Page)

  await getExerciseTaskFrame(getExerciseRegion(student2Page, "Multiple choice with feedback"), 1)
    .getByRole("button", { name: "npm" })
    .click()
  await student2Page
    .getByRole("region", { name: "Multiple choice with" })
    .getByRole("button", { name: "Submit" })
    .click()
  await student2Page.getByRole("button", { name: "Try again" }).waitFor()
  await scrollLocatorsParentIframeToViewIfNeeded(
    getExerciseTaskFrame(getExerciseRegion(student2Page, "Best exercise"), 1).getByRole(
      "checkbox",
      { name: "b" },
    ),
  )
  await getExerciseTaskFrame(getExerciseRegion(student2Page, "Best exercise"), 1)
    .getByRole("checkbox", { name: "b" })
    .click()
  await student2Page.getByRole("button", { name: "Submit" }).click()
  await student2Page.getByRole("button", { name: "Try again" }).nth(1).waitFor()

  await waitForSuccessNotification(student2Page, async () => {
    await student2Page.getByRole("button", { name: "End exam" }).click()
    await respondToConfirmDialog(student2Page, true)
  })

  // Teacher goes to the grading page and grades the students submissions
  await teacherPage.goto("http://project-331.local/organizations")
  await selectOrganization(teacherPage, "University of Helsinki, Department of Computer Science")

  await teacherPage
    .getByTestId("exam-list-item")
    .filter({ hasText: "Exam for manual grading" })
    .getByRole("link", { name: "Manage" })
    .click()
  await teacherPage.getByRole("link", { name: "Grading", exact: true }).click()

  // Check that there are both students submissions
  await teacherPage.getByRole("columnheader", { name: "Number of answered" }).waitFor()
  await expect(tableCell(teacherPage, "2").first()).toBeVisible()

  await tableRowByCell(teacherPage, "Question 1").getByRole("button").click()
  await waitForMessageChannelIframesToBeReady(teacherPage)

  // Check the first submissions has 0 points and it's ungraded
  await expect(tableCell(teacherPage, "Ungraded").first()).toBeVisible()
  await expect(tableCell(teacherPage, "0 / 1", { exact: true }).first()).toBeVisible()

  // Grade both submissions
  await tableRowByCell(teacherPage, "02364d40-2aac-4763-8a06-2381fd298d79")
    .getByRole("button")
    .click()
  await teacherPage.getByRole("textbox", { name: "Justification / Feedback" }).fill("Ok")
  await teacherPage.getByLabel("Score", { exact: true }).fill("1")
  await waitForSuccessNotification(teacherPage, async () => {
    await teacherPage.getByRole("button", { name: "Save and next" }).click()
  })
  await waitForMessageChannelIframesToBeReady(teacherPage)

  await teacherPage.getByRole("textbox", { name: "Justification / Feedback" }).fill("Good")
  await teacherPage.getByLabel("Score", { exact: true }).fill("0.5")
  await waitForSuccessNotification(teacherPage, async () => {
    await teacherPage.getByRole("button", { name: "Submit" }).click()
  })

  // Check both submissions are graded
  await teacherPage.getByRole("link", { name: "Submissions" }).click()
  await expect(teacherPage.getByText("Graded").first()).toBeVisible()
  await expect(tableCell(teacherPage, "1 / 1", { exact: true }).first()).toBeVisible()
  await expect(teacherPage.getByText("Graded").nth(1)).toBeVisible()
  await expect(tableCell(teacherPage, "0.5 / 1", { exact: true })).toBeVisible()

  // Navigate back to the questions overview page
  await teacherPage.getByRole("link", { name: "Questions" }).click()
  await teacherPage.getByRole("heading", { name: "Submissions" }).waitFor({ state: "hidden" })

  // Check question 1 is fully graded and unpublished
  await expect(teacherPage.getByText("Graded", { exact: true })).toBeVisible()
  await expect(tableCells(tableRowByCell(teacherPage, "Question 1"))).toHaveText([
    "Grade",
    "Question 1",
    "Graded",
    "2",
    "2",
    "2",
    "1",
  ])
  await expect(teacherPage.getByText("You have 2 unpublished grading results")).toBeVisible()

  // Check students can't see grading results before they are published
  await student1Page.goto(
    "http://project-331.local/org/uh-cs/exams/fee8bb0c-8629-477c-86eb-1785005143ae",
  )
  await expect(
    student1Page.getByText("Your exam has ended, and you can no longer answer"),
  ).toBeVisible()

  await student2Page.goto(
    "http://project-331.local/org/uh-cs/exams/fee8bb0c-8629-477c-86eb-1785005143ae",
  )
  await expect(
    student2Page.getByText("Your exam has ended, and you can no longer answer"),
  ).toBeVisible()

  // Publish grading results
  await waitForSuccessNotification(teacherPage, async () => {
    await teacherPage.getByRole("button", { name: "Publish grading results" }).click()
    await respondToConfirmDialog(teacherPage, true)
  })

  await expect(tableCells(tableRowByCell(teacherPage, "Question 1"))).toHaveText([
    "Grade",
    "Question 1",
    "Graded",
    "2",
    "2",
    "0",
    "1",
  ])

  //Both students check that they can see grading results after the teacher published them

  await student1Page.goto(
    "http://project-331.local/org/uh-cs/exams/fee8bb0c-8629-477c-86eb-1785005143ae",
  )

  await expect(student1Page.getByText("Name: Best exercise")).toBeVisible()
  await expect(student1Page.getByText("Points: 1 / 1")).toBeVisible()
  await expect(student1Page.getByText("Feedback:Ok")).toBeVisible()

  await student2Page.goto(
    "http://project-331.local/org/uh-cs/exams/fee8bb0c-8629-477c-86eb-1785005143ae",
  )
  await expect(student2Page.getByText("Name: Best exercise")).toBeVisible()
  await expect(student2Page.getByText("Points: 0.5 / 1")).toBeVisible()
  await expect(student2Page.getByText("Feedback:Good")).toBeVisible()
})
