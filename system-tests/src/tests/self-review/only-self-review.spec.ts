import type { BrowserContext } from "@playwright/test"
import { expect, test } from "@playwright/test"

import { expandPeerAndSelfReviewConfig } from "@/utils/cmsUtils"
import { Checkbox } from "@/utils/components/Checkbox"
import { Select } from "@/utils/components/Select"
import { waitForSuccessNotification } from "@/utils/notificationUtils"
import { selectOrganization } from "@/utils/organizationUtils"
import { ROUTE_TABS, routeTab } from "@/utils/routeTab"

import { selectCourseInstanceIfPrompted } from "../../utils/courseMaterialActions"
import {
  getExerciseTaskFrame,
  waitForExerciseServiceIframeToBeStable,
} from "../../utils/iframeLocators"

test.describe("An exercise that has self review but no peer review works", () => {
  let context1: BrowserContext
  let context2: BrowserContext

  test.beforeEach(async ({ browser }) => {
    ;[context1, context2] = await Promise.all([
      browser.newContext({ storageState: "src/states/teacher@example.com.json" }),
      browser.newContext({ storageState: "src/states/student1@example.com.json" }),
    ])
  })

  test("An exercise that has self review but no peer review works", async () => {
    const teacherPage = await context1.newPage()
    const student1Page = await context2.newPage()

    await test.step("Teacher configures an exercise that has a self review using the inline editor", async () => {
      await teacherPage.goto("http://project-331.local/")
      await teacherPage.getByRole("link", { name: "All organizations" }).click()
      await selectOrganization(
        teacherPage,
        "University of Helsinki, Department of Mathematics and Statistics",
      )
      await teacherPage.getByLabel("Manage course 'Self review'").click()
      await routeTab(teacherPage, ROUTE_TABS.course, "Pages").click()
      await teacherPage
        .getByRole("row", { name: "Multiple choice with feedback" })
        .getByRole("link", { name: "Edit page" })
        .click()
      await expandPeerAndSelfReviewConfig(teacherPage)
      await Checkbox.labelled(teacherPage, "Add self review").setChecked(true)
      await Checkbox.labelled(teacherPage, "Use course default peer review config").setChecked(
        false,
      )
      await teacherPage.getByLabel("Add default block").click()
      await teacherPage
        .getByLabel("Empty block; start writing or")
        .fill("In this review, you have to do x.")
      // Defocus the rich text editor
      await teacherPage.getByRole("heading", { name: "Configure review answers" }).click()
      await teacherPage.getByRole("button", { name: "Add peer review question" }).click()
      await teacherPage.getByLabel("Peer review question", { exact: true }).fill("General feedback")
      await teacherPage.getByRole("button", { name: "Add peer review question" }).click()
      await new Select(
        teacherPage,
        teacherPage.getByRole("button", { name: /Peer review question type/ }).nth(1),
      ).chooseOption("Likert Scale")
      await teacherPage
        .getByLabel("Peer review question", { exact: true })
        .nth(1)
        .fill("The answer was correct")
      await waitForSuccessNotification(teacherPage, async () => {
        await teacherPage.getByRole("button", { name: "Save", exact: true }).click()
      })
    })

    await test.step("Student 1 answers the exercise and reviews their own answer", async () => {
      await student1Page.goto(
        "http://project-331.local/org/uh-mathstat/courses/self-review/chapter-1/the-multiple-choice-with-feedback",
      )
      await selectCourseInstanceIfPrompted(student1Page)
      await getExerciseTaskFrame(student1Page, 1).getByRole("button", { name: "cargo" }).click()
      await student1Page.getByRole("button", { name: "Submit" }).click()
      await getExerciseTaskFrame(student1Page, 1).getByText("Your answer was correct.").waitFor()
      await student1Page.getByRole("button", { name: "Start self-review" }).click()
      await student1Page.getByText("In this review, you have to do x.").waitFor()
      await waitForExerciseServiceIframeToBeStable(student1Page, "quizzes", 1)
      await student1Page
        .getByRole("textbox", { name: "General feedback" })
        .fill("This was such a good answer 100/100.")
      await student1Page.getByRole("radio", { name: "Agree", exact: true }).first().click()
      await waitForSuccessNotification(student1Page, async () => {
        await student1Page.getByRole("button", { name: "Submit" }).click()
      })
      await student1Page.getByText("Waiting for course staff to review your answer").waitFor()
    })

    await test.step(`Teacher reviews the answer`, async () => {
      await teacherPage.goto(
        "http://project-331.local/manage/courses/3cbaac48-59c4-4e31-9d7e-1f51c017390d/pages",
      )
      await routeTab(teacherPage, ROUTE_TABS.course, "Exercises").click()
      await teacherPage.getByRole("link", { name: "View answers requiring" }).click()
      await teacherPage.getByRole("slider").fill("0.7")
      await waitForSuccessNotification(teacherPage, async () => {
        await teacherPage.getByRole("button", { name: "Save grading decision" }).click()
      })
    })

    await test.step("Student 1 sees the results", async () => {
      await student1Page.reload()
      await expect(student1Page.getByTestId("exercise-points")).toContainText("0.7/1")
      await student1Page.getByText("Your answer has been reviewed").waitFor()
    })
  })
})
