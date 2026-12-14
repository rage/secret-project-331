import { expect, test } from "@playwright/test"

import { selectOrganization } from "@/utils/organizationUtils"
import { ROUTE_TABS, routeTab } from "@/utils/routeTab"

import { selectCourseInstanceIfPrompted } from "../../utils/courseMaterialActions"
import { getLocatorForNthExerciseServiceIframe } from "../../utils/iframeLocators"
import expectScreenshotsToMatchSnapshots from "../../utils/screenshot"
test.use({
  storageState: "src/states/teacher@example.com.json",
})

test("Points view works", async ({ page, headless }, testInfo) => {
  await page.goto("http://project-331.local/organizations")

  await selectOrganization(page, "University of Helsinki, Department of Computer Science")
  await expect(page).toHaveURL("http://project-331.local/org/uh-cs")

  await page.getByText("Point view for teachers").click()

  await selectCourseInstanceIfPrompted(page)

  await page.getByText("The Basics").click()

  await page
    .getByTestId("pages-in-chapter-container")
    .getByRole("link", { name: "Page One" })
    .click()

  const frame = await getLocatorForNthExerciseServiceIframe(page, "example-exercise", 1)
  await frame.getByText("b").click()

  await page.getByText("Submit").click()
  await page.getByRole("button", { name: "try again" }).waitFor()

  await page.goto("http://project-331.local/organizations")

  await selectOrganization(page, "University of Helsinki, Department of Computer Science")
  await expect(page).toHaveURL("http://project-331.local/org/uh-cs")

  await page.locator("[aria-label=\"Manage course 'Point view for teachers'\"] svg").click()
  await expect(page).toHaveURL(
    "http://project-331.local/manage/courses/b4cb334c-11d6-4e93-8f3d-849c4abfcd67/overview",
  )

  await routeTab(page, ROUTE_TABS.course, "Course instances").click()

  await page.getByText("View points").nth(1).click()

  await expectScreenshotsToMatchSnapshots({
    headless,
    testInfo,
    snapshotName: "point-view-top",
    waitForTheseToBeVisibleAndStable: [page.getByText("Another chapter").first()],
    screenshotTarget: page,
  })

  await page.getByText("user_4@example.com").click()

  await expectScreenshotsToMatchSnapshots({
    headless,
    testInfo,
    snapshotName: "point-view-bottom",
    waitForTheseToBeVisibleAndStable: [page.getByText("User id").first()],
    scrollToYCoordinate: 1200,
    screenshotTarget: page,
  })
})
