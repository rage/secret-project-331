import { test } from "@playwright/test"

import { createCoursePage, openCoursePageInEditor } from "@/utils/manageCoursePages"
import { selectOrganization } from "@/utils/organizationUtils"
import { ROUTE_TABS, routeTab } from "@/utils/routeTab"
import waitForSpinnersToDisappear from "@/utils/waitForSpinnersToDisappear"

test.use({
  storageState: "src/states/teacher@example.com.json",
})

test("Can convert blocks", async ({ page }) => {
  await page.goto("http://project-331.local/organizations")
  await selectOrganization(page, "University of Helsinki, Department of Computer Science")

  await page.getByRole("link", { name: "Manage course 'Permission management'" }).click()
  await routeTab(page, ROUTE_TABS.course, "Pages").click()
  await waitForSpinnersToDisappear(page)
  await createCoursePage(page, { chapterNumber: 2 }, "Test page")
  await openCoursePageInEditor(page, "Test page", { chapterNumber: 2 })
  await page.getByRole("button", { name: "Add block" }).click()
  await page.getByRole("option", { name: "Paragraph" }).click()
  await page
    .getByRole("document", {
      name: "Empty block; start writing or type forward slash to choose a block",
    })
    .fill("Test paragraph 1")
  await page.getByLabel("Block: Paragraph").press("Enter")
  await page
    .getByRole("document", {
      name: "Empty block; start writing or type forward slash to choose a block",
    })
    .fill("Test paragraph 2")
  await page.getByRole("textbox", { name: "Hero section subtitle" }).click()
  await page.getByText("Test paragraph 1").click()
  await page.getByRole("button", { name: "Paragraph" }).click()
  await page.getByRole("menuitem", { name: "Heading" }).click()
  await page.getByRole("button", { name: "Heading 2" }).click()
  await page.getByRole("menuitem", { name: "Heading 3" }).click()
  // There once was a regression where the page crashed here if we waited for a moment
  // oxlint-disable-next-line playwright/no-wait-for-timeout
  await page.waitForTimeout(200)
  await page.getByLabel("Block: Paragraph").first().waitFor()
})
