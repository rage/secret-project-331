import { test } from "@playwright/test"

import { ROUTE_TABS, routeTab } from "@/utils/routeTab"
import { tableCell } from "@/utils/tableRows"

test.use({
  storageState: "src/states/teacher@example.com.json",
})

test("Can visit the stats page", async ({ page }) => {
  await page.goto("http://project-331.local/")
  await page.getByRole("link", { name: "Manage course 'Introduction to localizing'" }).click()
  await routeTab(page, ROUTE_TABS.course, "Stats").click()
  await page.getByRole("heading", { name: "Students started the course" }).waitFor()
  await page.getByRole("heading", { name: "Students Starting the Course" }).waitFor()
  await page.getByRole("heading", { name: "Course Completions" }).waitFor()
  await routeTab(page, ROUTE_TABS.courseStats, "User activity").click()
  await page.getByRole("heading", { name: "Users with submissions by day" }).waitFor()
  await routeTab(page, ROUTE_TABS.courseStats, "Visitors").click()
  await page.getByRole("heading", { name: "Course Visitors" }).waitFor()
  await routeTab(page, ROUTE_TABS.courseStats, "Course instances").click()
  await tableCell(page, "Default instance").waitFor()
  await page.getByRole("heading", { name: "Students Starting the Course" }).waitFor()
})
