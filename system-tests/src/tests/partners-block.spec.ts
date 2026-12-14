/* oxlint-disable playwright/prefer-locator */
import { expect, test } from "@playwright/test"

import { selectCourseInstanceIfPrompted } from "@/utils/courseMaterialActions"
import { getImgByURLPrefixAndSuffix } from "@/utils/imageLocators"
import { selectOrganization } from "@/utils/organizationUtils"
import { ROUTE_TABS, routeTab } from "@/utils/routeTab"
import waitForSpinnersToDisappear from "@/utils/waitForSpinnersToDisappear"

test.use({
  storageState: "src/states/admin@example.com.json",
})

test("partner block tests", async ({ page }) => {
  test.slow()
  await page.goto("http://project-331.local/organizations")

  await selectOrganization(page, "University of Helsinki, Department of Mathematics and Statistics")

  await page.getByLabel("Manage course 'Giveaway").click()
  await routeTab(page, ROUTE_TABS.course, "Pages").click()
  await waitForSpinnersToDisappear(page)
  await page.getByText("Add Partners Section").click()

  await page.locator("button.components-button").click()

  await page.click('text="Image"')

  // Upload file with fileChooser
  const [fileChooser] = await Promise.all([
    page.waitForEvent("filechooser"),
    page.click('button:has-text("Upload")'),
  ])
  await fileChooser.setFiles("src/fixtures/media/sample-logo.svg")
  // wait for image to upload
  await getImgByURLPrefixAndSuffix(page, "http://project-331.local/api/v0/files/", ".svg")
    .first()
    .waitFor()
  await page.getByRole("button", { name: "Save", exact: true }).click()
  await page.getByText("Content saved successfully!").waitFor()

  await page.goto("http://project-331.local/org/uh-cs/courses/giveaway")

  await selectCourseInstanceIfPrompted(page)

  // Scroll and verify partners block
  const partnersBlock = page.locator('[data-test-id="partners-block"]')
  await partnersBlock.scrollIntoViewIfNeeded()
  await expect(partnersBlock).toBeVisible()
})
