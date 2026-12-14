import { test } from "@playwright/test"

import { selectOrganization } from "@/utils/organizationUtils"
import { ROUTE_TABS, routeTab } from "@/utils/routeTab"

import expectScreenshotsToMatchSnapshots from "../utils/screenshot"

test.use({
  storageState: "src/states/admin@example.com.json",
})

test("Exercise list works", async ({ page, headless }, testInfo) => {
  await page.goto("http://project-331.local/organizations")
  await selectOrganization(page, "University of Helsinki, Department of Computer Science")
  await page.getByRole("link", { name: "Manage course 'Advanced exercise states'" }).click()
  await routeTab(page, ROUTE_TABS.course, "Exercises").click()
  await page.getByRole("heading", { name: "Manage exercise repositories" }).click()
  await expectScreenshotsToMatchSnapshots({
    screenshotTarget: page,
    headless,
    testInfo,
    snapshotName: "exercise-list-view",
    scrollToYCoordinate: 0,
    waitForTheseToBeVisibleAndStable: [page.getByText("Exercises in this course")],
  })
})
