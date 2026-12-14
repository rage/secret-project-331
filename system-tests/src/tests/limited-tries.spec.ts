import { expect, test } from "@playwright/test"

import { Checkbox } from "@/utils/components/Checkbox"
import { waitForSuccessNotification } from "@/utils/notificationUtils"
import { selectOrganization } from "@/utils/organizationUtils"
import { ROUTE_TABS, routeTab } from "@/utils/routeTab"

import { selectCourseInstanceIfPrompted } from "../utils/courseMaterialActions"

test.use({
  storageState: "src/states/admin@example.com.json",
})

test("Limited tries work", async ({ page }) => {
  await page.goto("http://project-331.local/organizations")

  await selectOrganization(page, "University of Helsinki, Department of Computer Science")

  await page.locator("[aria-label=\"Manage\\ course\\ \\'Limited\\ tries\\'\"] svg").click()

  await routeTab(page, ROUTE_TABS.course, "Pages").click()
  await expect(page).toHaveURL(
    "http://project-331.local/manage/courses/9da60c66-9517-46e4-b351-07d0f7aa6cd4/pages",
  )

  await page
    .getByRole("row", { name: "Page 6 /chapter-1/page-6 Edit" })
    .getByRole("link", { name: "Edit page" })
    .click()

  await page.getByLabel("Max points", { exact: true }).click()
  await page.getByLabel("Max points", { exact: true }).fill("8")

  await Checkbox.labelled(page, "Limit number of tries").setChecked(true)

  await page.getByLabel("Max tries per slide", { exact: true }).click()
  await page.getByLabel("Max tries per slide", { exact: true }).fill("2")

  await waitForSuccessNotification(page, async () => {
    await page.getByRole("button", { name: "Save", exact: true }).click()
  })

  await page.goto("http://project-331.local/organizations")

  await selectOrganization(page, "University of Helsinki, Department of Computer Science")

  await page.getByText("Limited tries").click()

  await page.getByText("Objective #1").waitFor({ state: "attached" })

  await selectCourseInstanceIfPrompted(page)

  await page.getByText("Start course").click()

  await page.getByText("The Basics").click()

  await page.getByText("6Page 6").click()
  await expect(page).toHaveURL(
    "http://project-331.local/org/uh-cs/courses/limited-tries/chapter-1/page-6",
  )

  await Promise.all([
    page.locator('span.heading:has-text("POINTS")').waitFor(),
    page.locator('div.points:has-text("0/8")').waitFor(),
  ])

  await page.locator('div.tries:has-text("2")').waitFor()

  await page.frameLocator("iframe").getByText("AC").click()

  await page.frameLocator("iframe").getByText("Jupiter").click()

  await page.getByRole("button", { name: "Submit" }).click()

  await page.locator('div.tries:has-text("1")').waitFor()

  await page.getByText("try again").click()

  await page.frameLocator("iframe").getByText("AC").click()
  await page.frameLocator("iframe").getByText("Jupiter").click()

  await page.frameLocator("iframe").getByText("Erlang").click()

  await page.frameLocator("iframe").getByText("Jupiter").click()

  await page.getByRole("button", { name: "Submit" }).click()

  await page.locator('div.tries:has-text("0")').waitFor()
  await page.getByText("try again").waitFor({ state: "hidden" })
})
