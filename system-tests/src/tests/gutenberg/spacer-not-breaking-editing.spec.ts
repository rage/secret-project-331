/* oxlint-disable playwright/no-wait-for-timeout */
import { test } from "@playwright/test"

import { selectOrganization } from "@/utils/organizationUtils"
import { ROUTE_TABS, routeTab } from "@/utils/routeTab"
import waitForSpinnersToDisappear from "@/utils/waitForSpinnersToDisappear"

import { waitForFooterTranslationsToLoad } from "../../utils/waitingUtils"

test.use({
  storageState: "src/states/teacher@example.com.json",
})

test.describe("Gutenberg spacer editing", () => {
  // Sometimes the location of the Gutenberg toolbar is nondeterministic
  test.describe.configure({ retries: 4 })

  test("Spacers should not break text editing under them, block inserter should not go on top of the typing caret", async ({
    page,
  }) => {
    await page.goto("http://project-331.local/organizations")
    await selectOrganization(page, "University of Helsinki, Department of Computer Science")
    await page.getByRole("link", { name: "Manage course 'Permission management'" }).click()
    await routeTab(page, ROUTE_TABS.course, "Pages").click()
    await waitForSpinnersToDisappear(page)
    await page
      .getByRole("row", { name: "The Basics /chapter-1" })
      .getByRole("link", { name: "Edit page" })
      .first()
      .click()

    await page.getByRole("button", { name: "Add block" }).waitFor()
    await waitForFooterTranslationsToLoad(page)

    // oxlint-disable-next-line playwright/no-networkidle
    await page.waitForLoadState("networkidle")
    await page.getByRole("button", { name: "Add block" }).click()
    await page.getByRole("option", { name: "Paragraph" }).click()
    await page.waitForTimeout(100)
    await page
      .getByRole("document", {
        name: "Empty block; start writing or type forward slash to choose a block",
      })
      .waitFor()
    await page.waitForTimeout(100)
    await page
      .getByRole("document", {
        name: "Empty block; start writing or type forward slash to choose a block",
      })
      .fill("This text should remain editable")
    await page.waitForTimeout(100)
    await page.getByText("This text should remain editable").press("Control+A")
    await page
      .getByText("Pages in chapter placeholderThis block is placed on each chapter front page, e.g")
      .click()

    await page.waitForTimeout(100)
    await page.getByLabel("Options", { exact: true }).click()
    await page.getByRole("menuitem", { name: "Add after Ctrl+Alt+Y" }).click()
    await page
      .getByRole("document", {
        name: "Empty block; start writing or type forward slash to choose a block",
      })
      .fill("/spa")
    await page.getByRole("option", { name: "Spacer" }).click()
    await page.getByLabel("Block: Paragraph").first().click()
    await page
      .getByLabel("Block: Paragraph")
      .first()
      .fill("This text should remain editable. Yes, I can edit!")
  })
})
