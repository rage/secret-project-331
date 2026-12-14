import { expect, test } from "@playwright/test"

import { Select } from "@/utils/components/Select"
import { selectOrganization } from "@/utils/organizationUtils"
import { ROUTE_TABS, routeTab } from "@/utils/routeTab"

import { downloadToString } from "../../utils/download"

test.use({
  storageState: "src/states/teacher@example.com.json",
})

test("Manually adding completions works", async ({ page }) => {
  await page.goto("http://project-331.local/organizations")

  await selectOrganization(page, "University of Helsinki, Department of Computer Science")
  await expect(page).toHaveURL("http://project-331.local/org/uh-cs")

  await page.locator("[aria-label=\"Manage course \\'Manual Completions\\'\"] path").click()
  await expect(page).toHaveURL(
    "http://project-331.local/manage/courses/34f4e7b7-9f55-48a7-95d7-3fc3e89553b5/overview",
  )

  await routeTab(page, ROUTE_TABS.course, "Course instances").click()

  await page
    .getByTestId("course-instance-card")
    .filter({ has: page.getByRole("heading", { name: "Default", exact: true }) })
    .getByRole("link", { name: "View completions" })
    .click()
  // A course's completions live on one roster; the instance link lands there with the instance picked.
  await expect(page).toHaveURL(
    "http://project-331.local/manage/courses/34f4e7b7-9f55-48a7-95d7-3fc3e89553b5/students/completions?instance=6e3764c9-f2ad-5fe5-b310-ab73c289842e",
  )

  await page.getByText("Manually add completions").click()

  // The module select is required and starts on its placeholder, so "Check" submits nothing
  // until one is picked.
  const courseModule = new Select(page, page.getByRole("button", { name: "Course module" }))
  await courseModule.chooseOption("Default")

  await page.locator('textarea[name="completions"]').click()
  // Fill textarea[name="completions"]
  await page.locator('textarea[name="completions"]').fill(`user_id,grade
  00e249d8-345f-4eff-aedb-7bdc4c44c1d5,5
  8d7d6c8c-4c31-48ae-8e20-c68fa95c25cc,4
  fbeb9286-3dd8-4896-a6b8-3faffa3fabd6,4
  3524d694-7fa8-4e73-aa1a-de9a20fd514b,3`)

  await page.getByRole("button", { name: "Check" }).click()

  await page
    .locator('div[role="button"]:has-text("Users receiving a completion for the first time (3)")')
    .click()

  // oxlint-disable-next-line playwright/no-wait-for-timeout
  await page.waitForTimeout(200)

  await page.locator('button:has-text("Submit")').click()

  await page.getByText(`Completions submitted successfully`).waitFor()

  await page.getByText("Manually add completions").click()

  await courseModule.chooseOption("Another module")

  await page.locator('textarea[name="completions"]').click()
  // Fill textarea[name="completions"]
  await page.locator('textarea[name="completions"]').fill(`user_id,grade
  00e249d8-345f-4eff-aedb-7bdc4c44c1d5,pass
  fbeb9286-3dd8-4896-a6b8-3faffa3fabd6,pass`)

  await page.getByRole("button", { name: "Check" }).click()

  await page
    .locator('div[role="button"]:has-text("Users receiving a completion for the first time (2)")')
    .click()

  await page.locator('button:has-text("Submit")').click()

  await page.getByText("Completions submitted successfully.").waitFor()
  await page.getByText("User1").waitFor()
  await page.getByText("User2").waitFor()
  await page.getByText("User3").waitFor()
  await page.getByText("User4").waitFor()

  const [download] = await Promise.all([
    page.waitForEvent("download"),
    page.getByRole("link", { name: "Export grades as CSV" }).click(),
  ])

  const completionsCsvContents = await downloadToString(download)
  expect(completionsCsvContents).toContain(
    "user_id,first_name,last_name,email,default_module_grade,default_module_registered,default_module_completion_date",
  )
  expect(completionsCsvContents).toMatch(
    /[^, ]*-[^, ]*-[^, ]*-[^, ]*-[^, ].*,user_2@example\.com,4,false,[^, ]*T[^, ]*,-,,,-,,/,
  )
  expect(completionsCsvContents).toMatch(
    /[^, ]*-[^, ]*-[^, ]*-[^, ]*-[^, ].*,user_3@example\.com,4,false,[^, ]*T[^, ]*,pass,false,[^, ]*T[^, ]*/,
  )
})
