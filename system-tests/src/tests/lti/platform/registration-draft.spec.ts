import { expect, test } from "@playwright/test"

import { respondToConfirmDialog } from "@/utils/dialogs"
import { waitForSuccessNotification } from "@/utils/notificationUtils"

const PLATFORM = "Draft spec platform"

test.use({ storageState: "src/states/admin@example.com.json" })

// The link is never opened: no platform registers in this spec.
test("makes a draft registration and a link for it", async ({ page }) => {
  await test.step("create a draft", async () => {
    await page.goto("http://project-331.local/manage/lti/platforms/new")
    await page.getByRole("textbox", { name: "Name", exact: true }).first().fill(PLATFORM)
    await waitForSuccessNotification(page, async () => {
      await page.getByRole("button", { name: "Save" }).first().click()
    })
    await page.getByText("State: Waiting for the platform").waitFor()
    await expect(page.getByRole("button", { name: "Activate", exact: true })).toBeHidden()
  })

  await test.step("create a link", async () => {
    await page.getByRole("button", { name: "Create link" }).click()
    await page.getByText("/api/v0/lti/tool/register?token=").waitFor()
    await expect(page.getByRole("button", { name: "Copy registration link" })).toBeVisible()
  })

  await test.step("saving the draft takes the link away", async () => {
    await page.getByRole("textbox", { name: "Name", exact: true }).fill(`${PLATFORM} edited`)
    await waitForSuccessNotification(page, async () => {
      await page.getByRole("button", { name: "Save" }).click()
    })
    await expect(page.getByText("/api/v0/lti/tool/register?token=")).toBeHidden()
  })

  await test.step("delete the draft", async () => {
    await page.getByRole("button", { name: "Delete" }).click()
    await waitForSuccessNotification(
      page,
      async () => {
        await respondToConfirmDialog(page, true)
      },
      "Successfully deleted",
    )
    await page.getByRole("heading", { name: "Platforms" }).waitFor()
  })
})
