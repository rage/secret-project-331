import { Select } from "@/utils/components/Select"
import { ADMIN_STORAGE_STATE, expect, test } from "@/utils/fixtures"

/** Reads the launches and requests seeded for the "Diagnostics platform". */
test.use({ storageState: ADMIN_STORAGE_STATE })

const PAGE_URL = "http://project-331.local/manage/lti/launches"
const PLATFORM = "Diagnostics platform"

test("An admin sees why launches and requests failed", async ({ page }) => {
  await page.goto("http://project-331.local/manage/lti/platforms")
  const platforms = page.getByRole("grid", { name: "Platforms" })
  const platformRow = platforms.getByRole("row").filter({ hasText: PLATFORM })
  await expect(platformRow.getByRole("gridcell", { name: "3", exact: true })).toBeVisible()

  await page.goto(`${PAGE_URL}?outcome=rejected`)
  await Select.labelled(page, "Registration").chooseOption(PLATFORM)
  const launches = page.getByRole("grid", { name: "Launches" })
  const refused = launches.getByRole("row").filter({ hasText: "unknown_deployment" })
  await expect(refused).toHaveCount(1)
  await refused.getByRole("button", { name: "Show details" }).click()

  const dialog = page.getByRole("dialog", { name: "Launch details" })
  await expect(dialog).toContainText("deployment seeded-unknown")
  await expect(dialog).toContainText("Reference id")
  await page.keyboard.press("Escape")

  await page.goto(`${PAGE_URL}?view=service-calls&only_failed=true`)
  const calls = page.getByRole("grid", { name: "Service calls" })
  await Select.labelled(page, "Registration").chooseOption(PLATFORM)
  await expect(calls.getByRole("row").filter({ hasText: "503" })).toBeVisible()
})
