import type { BrowserContext } from "@playwright/test"
import { expect, test } from "@playwright/test"

import { ChapterSelector } from "@/utils/components/ChapterSelector"
import { selectCourseInstanceIfPrompted } from "@/utils/courseMaterialActions"
import { waitForSuccessNotification } from "@/utils/notificationUtils"
import { selectOrganization } from "@/utils/organizationUtils"
import { ROUTE_TABS, routeTab } from "@/utils/routeTab"
import { tableRowByCell } from "@/utils/tableRows"

import { getExerciseTaskFrame } from "../utils/iframeLocators"

test.describe("test teacher changing grade behavior", () => {
  let studentContext: BrowserContext
  let teacherContext: BrowserContext

  test.beforeEach(async ({ browser }) => {
    ;[studentContext, teacherContext] = await Promise.all([
      browser.newContext({ storageState: "src/states/student1@example.com.json" }),
      browser.newContext({ storageState: "src/states/teacher@example.com.json" }),
    ])
  })

  test.afterEach(async () => {
    await Promise.all([studentContext.close(), teacherContext.close()])
  })

  test("teacher changing grade", async () => {
    const studentPage = await studentContext.newPage()
    const teacherPage = await teacherContext.newPage()

    await test.step("student submits exercise", async () => {
      await studentPage.goto("http://project-331.local/")
      await studentPage.getByRole("link", { name: "All organizations" }).click()
      await selectOrganization(
        studentPage,
        "University of Helsinki, Department of Mathematics and Statistics",
      )

      await studentPage.getByRole("link", { name: "Custom points", exact: true }).click()
      await selectCourseInstanceIfPrompted(studentPage)
      const studentChapterSelector = new ChapterSelector(studentPage)
      await studentChapterSelector.clickChapter(1)
      await studentPage.getByRole("link", { name: "1 Page One" }).click()
      await getExerciseTaskFrame(studentPage, 1).getByRole("checkbox", { name: "a" }).click()
      await studentPage.getByRole("button", { name: "Submit" }).click()
      await studentPage.getByText("Your answer was not correct").waitFor()
    })

    await test.step("teacher changes grade", async () => {
      await teacherPage.goto("http://project-331.local/org/uh-mathstat")
      await teacherPage.getByRole("link", { name: "Manage course 'Custom points'" }).click()
      await routeTab(teacherPage, ROUTE_TABS.course, "Course instances").click()
      await teacherPage
        .getByTestId("course-instance-card")
        .filter({ has: teacherPage.getByRole("heading", { name: "Default", exact: true }) })
        .getByRole("link", { name: "View points" })
        .click()
      await tableRowByCell(teacherPage, "student1@example.com").getByRole("link").click()

      const exerciseDetailsComponent = teacherPage
        .getByTestId("exercise-status")
        .filter({ hasText: "Best exercise" })
        .first()

      await exerciseDetailsComponent.getByText("1 submissions").waitFor()

      await exerciseDetailsComponent.getByRole("button", { name: "View details" }).click()

      await exerciseDetailsComponent.getByRole("button", { name: "Grade" }).click()
      await teacherPage.getByRole("slider").fill("0.5")
      await waitForSuccessNotification(teacherPage, async () => {
        await teacherPage.getByRole("button", { name: "Save grading decision" }).click()
      })
      await expect(exerciseDetailsComponent).toContainText("0.5/1")
    })

    await test.step("verify student sees updated grade", async () => {
      await studentPage.reload()
      await expect(studentPage.getByTestId("exercise-points")).toContainText("0.5/1")
    })
  })
})
