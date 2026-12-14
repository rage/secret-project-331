import { expect, test } from "@playwright/test"

import { DateTimeLocalField } from "@/utils/components/DateTimeLocalField"
import { selectOrganization } from "@/utils/organizationUtils"
import { ROUTE_TABS, routeTab } from "@/utils/routeTab"

import { downloadToString } from "../../utils/download"
import { showNextToastsInfinitely, showToastsNormally } from "../../utils/notificationUtils"

test.use({
  storageState: "src/states/admin@example.com.json",
})

test("Managing course instances works", async ({ page }) => {
  await page.goto("http://project-331.local/organizations")

  await selectOrganization(page, "University of Helsinki, Department of Computer Science")
  await expect(page).toHaveURL("http://project-331.local/org/uh-cs")

  await page
    .locator("[aria-label=\"Manage course 'Advanced course instance management'\"] svg")
    .click()
  // The index route immediately replaces itself with /overview; asserting the bare course URL is a
  // race against that redirect, which is why this only failed intermittently.
  await expect(page).toHaveURL(
    "http://project-331.local/manage/courses/1e0c52c7-8cb9-4089-b1c3-c24fc0dd5ae4/overview",
  )

  await page.getByText("For instructions on how to edit your course materials, view the").waitFor()
  await routeTab(page, ROUTE_TABS.course, "Course instances").waitFor()

  await page.getByText("Export submissions (exercise tasks) as CSV").waitFor()
  await page.getByText("Export submissions (exercise tasks) as CSV").scrollIntoViewIfNeeded()

  const [submissionsDownload] = await Promise.all([
    page.waitForEvent("download"),
    page.getByRole("link", { name: "Export submissions (exercise tasks) as CSV" }).click(),
  ])

  const submissionsCsvContents = await downloadToString(submissionsDownload)
  expect(submissionsCsvContents).toContain(
    "exercise_slide_submission_id,exercise_task_submission_id,user_id,created_at,course_id,exercise_id,exercise_task_id,score_given,data_json,data_files",
  )
  expect(submissionsCsvContents).toContain("e10557bd-9835-51b4-b0d9-f1d9689ebc8d")
  expect(submissionsCsvContents).toContain(
    "bcd944f3-bba5-53a4-a0c5-b20d496607ee,00e249d8-345f-4eff-aedb-7bdc4c44c1d5",
  )

  const [usersDownload] = await Promise.all([
    page.waitForEvent("download"),
    page.getByRole("link", { name: "Export user details as CSV" }).click(),
  ])

  const usersCsvContents = await downloadToString(usersDownload)
  expect(usersCsvContents).toContain("user_id,created_at,updated_at,first_name,last_name,email")
  expect(usersCsvContents).toContain("3524d694-7fa8-4e73-aa1a-de9a20fd514b,")
  expect(usersCsvContents).toContain(",User4,User4,user_4@example.com")

  await routeTab(page, ROUTE_TABS.course, "Course instances").click()
  await page.getByRole("heading", { name: "All course instances" }).waitFor()
  await page.getByRole("button", { name: "New" }).click()

  await page.getByText("New course instance").waitFor()

  await page.getByLabel("Name", { exact: true }).fill("some name")
  await page.getByLabel("Description", { exact: true }).fill("some description")
  await page.getByLabel("Teacher in charge name").fill("some teacher")
  await page.getByLabel("Teacher in charge email").fill("teacher@example.com")
  await page.getByLabel("Support email").fill("support@example.com")
  await new DateTimeLocalField(page, "course-instance-opening-time-field").setValue(
    "2000-01-01T00:00",
  )
  await new DateTimeLocalField(page, "course-instance-closing-time-field").setValue(
    "2099-01-01T23:59",
  )

  await showNextToastsInfinitely(page)
  await page.getByText("Submit").click()
  await expect(page).toHaveURL(
    "http://project-331.local/manage/courses/1e0c52c7-8cb9-4089-b1c3-c24fc0dd5ae4/course-instances",
  )

  await page.getByText("Success").first().waitFor()
  await showToastsNormally(page)

  await page
    .getByTestId("course-instance-card")
    .filter({ has: page.getByRole("heading", { name: "Default", exact: true }) })
    .getByRole("link", { name: "Manage (Default)", exact: true })
    .click()
  await expect(page).toHaveURL(
    "http://project-331.local/manage/course-instances/211556f5-7793-5705-ac63-b84465916da5",
  )

  await expect(page.getByRole("heading", { name: /^Course instance Default/i })).toBeVisible()

  await page.getByRole("button", { name: "Edit" }).first().click()

  await page.getByText("Name").first().waitFor()

  await page.getByLabel("Name", { exact: true }).fill("new name")
  await page.getByLabel("Description", { exact: true }).fill("new description")
  await page.getByLabel("Support email").fill("newsupport@example.com")
  await page.getByLabel("Teacher in charge name").fill("new teacher")
  await page.getByLabel("Teacher in charge email").fill("newteacher@example.com")
  await new DateTimeLocalField(page, "course-instance-opening-time-field").setValue(
    "2000-01-01T00:00",
  )
  await new DateTimeLocalField(page, "course-instance-closing-time-field").setValue(
    "2098-01-01T23:59",
  )

  await page.getByText("Submit").click()

  await page.evaluate(() => {
    window.scrollTo(0, 0)
  })

  await page.getByText("Instance is open and ends at").waitFor()

  await page.getByText("newsupport@example.com").first().waitFor()

  await page.getByText("Delete").click()

  await routeTab(page, ROUTE_TABS.course, "Course instances").click()

  await page.getByRole("heading", { name: "All course instances" }).waitFor()
})
