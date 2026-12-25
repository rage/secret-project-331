import accessibilityCheck from "@/utils/accessibilityCheck"
import { submitDialog } from "@/utils/dialogs"
import { ADMIN_STORAGE_STATE, expect, test } from "@/utils/fixtures"

/** Removes a seeded link, so a second run needs a fresh seed. */
test.use({ storageState: ADMIN_STORAGE_STATE })

const PAGE_URL = "http://project-331.local/manage/lti/user-links"
/** From `seed_lti/grades.rs`. */
const PLATFORM_USER = "lti-linked-account-learner"

test("An admin finds an account link by the platform's user and removes it", async ({ page }) => {
  await page.goto(PAGE_URL)
  await page.getByRole("button", { name: "Platform" }).click()
  await page.getByRole("option", { name: "Mock LTI platform", exact: true }).click()
  await page.getByRole("textbox", { name: "Platform user ID" }).fill(`  ${PLATFORM_USER}  `)
  await page.getByRole("button", { name: "Search" }).click()

  const link = page
    .getByRole("grid", { name: "Linked platforms" })
    .getByRole("row")
    .filter({ hasText: PLATFORM_USER })
  await expect(link).toContainText("Mock LTI platform")
  // The platform user id is personal data.
  expect(page.url()).toBe(PAGE_URL)
  await accessibilityCheck(page, "Search for an account link")

  await link.getByRole("button", { name: "Remove" }).click()
  await submitDialog(
    page.getByRole("dialog", { name: "Remove the link to Mock LTI platform?" }),
    "Remove",
  )
  await expect(page.getByText("No linked platforms.")).toBeVisible()
})
