import { test } from "@playwright/test"

import { Select } from "@/utils/components/Select"
import { selectCourseInstanceIfPrompted } from "@/utils/courseMaterialActions"
import { waitForSuccessNotification } from "@/utils/notificationUtils"
import { ROUTE_TABS, routeTab } from "@/utils/routeTab"
import { selectTab } from "@/utils/selectTab"
import waitForSpinnersToDisappear from "@/utils/waitForSpinnersToDisappear"

test.use({
  storageState: "src/states/teacher@example.com.json",
})

const CODE_GIVEAWAY_SELECT = "#code-giveaway-select"

test("Code giveaways work", async ({ page }) => {
  await page.goto("http://project-331.local/")
  await page.getByLabel("Manage course 'Giveaway'").click()
  await selectTab(page, "Other")
  await routeTab(page, ROUTE_TABS.courseOther, "Code giveaways").click()
  await page.getByRole("button", { name: "New", exact: true }).click()
  await page.getByLabel("Name", { exact: true }).fill("Best code giveaway of this generation")
  await waitForSuccessNotification(page, async () => {
    await page.getByRole("button", { name: "Create" }).click()
  })
  await page.getByRole("link", { name: "Best code giveaway of this" }).click()
  await page.getByRole("button", { name: "Import" }).click()
  await page.getByLabel("Codes, one per line").fill("\n\n\ncode 1\n  code 2\n\n  code 3  \n\n\n")
  await page.getByRole("button", { name: "Create" }).click()
  await page.getByText("******").first().waitFor()
  await page.getByRole("button", { name: "Reveal" }).click()
  await page.getByText("code 1").waitFor()
  await page.getByRole("button", { name: "Hide" }).click()
  await page.getByText("******").first().waitFor()
  await page.goBack()
  await selectTab(page, "Pages")
  await waitForSpinnersToDisappear(page)
  await page.getByRole("link", { name: "Edit page Giveaway" }).click()
  await page.getByLabel("Add block").click()
  await page.getByPlaceholder("Search").fill("code")
  await page.getByRole("option", { name: "CodeGiveaway" }).click()
  await page.getByRole("heading", { name: "CodeGiveaway" }).click()
  await new Select(page, page.locator(CODE_GIVEAWAY_SELECT), {
    name: "Code giveaway",
  }).chooseOption("Best code giveaway of this generation")
  await page.getByLabel("Add default block").click()
  await page
    .getByLabel("Empty block; start writing or")
    .fill("Congratulations! You're the 1 billionth visitor to this website!")
  await waitForSuccessNotification(page, async () => {
    await page.getByRole("button", { name: "Save", exact: true }).click()
  })
  const page1Promise = page.waitForEvent("popup")
  await page.getByRole("link", { name: "Open saved page in a new tab" }).click()

  const page1 = await page1Promise
  await selectCourseInstanceIfPrompted(page1)
})
