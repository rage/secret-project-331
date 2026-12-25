import { expect, test } from "@playwright/test"

import { Select } from "@/utils/components/Select"
import { respondToConfirmDialog } from "@/utils/dialogs"
import { waitForSuccessNotification } from "@/utils/notificationUtils"

// The LTI fixtures' own organization, so that no other spec sees the tool.
const ORGANIZATION = "LTI fixtures"
const TOOL = "Admin spec tool"
const PLATFORM = "Admin spec platform"

test.describe("as a global admin", () => {
  test.use({ storageState: "src/states/admin@example.com.json" })

  test("manages a tool and a platform registration", async ({ page }) => {
    await test.step("follow the front page link", async () => {
      await page.goto("http://project-331.local/")
      await page.getByRole("link", { name: "LTI", exact: true }).click()
      await page.getByRole("heading", { name: "Platforms" }).waitFor()
    })

    await test.step("add a tool", async () => {
      await page.getByRole("tab", { name: "Tools" }).click()
      await page.getByRole("link", { name: "Add tool" }).click()
      await page.getByRole("textbox", { name: "Name", exact: true }).fill(TOOL)
      await page
        .getByRole("textbox", { name: "Login initiation URL" })
        .fill("https://tool.example.com/login")
      await page
        .getByRole("textbox", { name: "Target link URI" })
        .fill("https://tool.example.com/launch")
      await page
        .getByRole("textbox", { name: "Redirect URIs" })
        .fill("https://tool.example.com/launch")
      await page
        .getByRole("textbox", { name: "Key set URL (JWKS)" })
        .fill("https://tool.example.com/jwks.json")
      await waitForSuccessNotification(page, async () => {
        await page.getByRole("button", { name: "Save" }).click()
      })
      await page.getByRole("heading", { name: TOOL }).waitFor()
    })

    await test.step("deploy the tool and see what to copy", async () => {
      await Select.labelled(page, "Organization").chooseOption(ORGANIZATION)
      await waitForSuccessNotification(page, async () => {
        await page.getByRole("button", { name: "Add deployment" }).click()
      })
      await page.getByText(`Organization: ${ORGANIZATION}`).waitFor()
      await page.getByText("/api/v0/lti/platform/jwks.json").waitFor()
      await expect(page.getByRole("button", { name: "Copy Client ID" })).toBeVisible()
      await expect(page.getByRole("button", { name: "Copy Deployment ID" })).toBeVisible()
      await expect(page.getByRole("link", { name: "Test launch" })).toHaveAttribute(
        "href",
        /\/api\/v0\/lti\/platform\/launch\/test\/[0-9a-f-]+$/,
      )
    })

    await test.step("edit and deactivate the tool", async () => {
      await page.getByRole("textbox", { name: "Name", exact: true }).fill(`${TOOL} edited`)
      await waitForSuccessNotification(page, async () => {
        await page.getByRole("button", { name: "Save" }).click()
      })
      await page.getByRole("heading", { name: `${TOOL} edited` }).waitFor()
      await page.getByRole("button", { name: "Deactivate" }).click()
      await waitForSuccessNotification(page, async () => {
        await respondToConfirmDialog(page, true)
      })
      await page.getByText("State: Deactivated").waitFor()
    })

    await test.step("add a platform with a deployment", async () => {
      await page.getByRole("tab", { name: "Platforms" }).click()
      await page.getByRole("link", { name: "Add platform" }).click()
      await page.getByText("target=exam:<exam id>").waitFor()
      await page.getByRole("textbox", { name: "Name", exact: true }).last().fill(PLATFORM)
      await page.getByRole("textbox", { name: "Issuer" }).fill("https://admin-spec.example.com")
      await page.getByRole("textbox", { name: "Client ID" }).fill("admin-spec-client")
      await page
        .getByRole("textbox", { name: "Authentication request URL" })
        .fill("https://admin-spec.example.com/auth")
      await page
        .getByRole("textbox", { name: "Access token URL" })
        .fill("https://admin-spec.example.com/token")
      await page
        .getByRole("textbox", { name: "Key set URL (JWKS)" })
        .fill("https://admin-spec.example.com/certs")
      await waitForSuccessNotification(page, async () => {
        await page.getByRole("button", { name: "Save" }).last().click()
      })
      await page.getByRole("heading", { name: PLATFORM }).waitFor()
      await page.getByRole("textbox", { name: "Deployment ID" }).fill("1")
      await waitForSuccessNotification(page, async () => {
        await page.getByRole("button", { name: "Add deployment" }).click()
      })
      await expect(page.getByRole("button", { name: "Remove deployment 1" })).toBeVisible()
    })

    await test.step("activate the platform after checking its values", async () => {
      await page.getByRole("button", { name: "Deactivate" }).click()
      await waitForSuccessNotification(page, async () => {
        await respondToConfirmDialog(page, true)
      })
      await page.getByText("State: Deactivated").waitFor()
      await page.getByRole("button", { name: "Activate", exact: true }).click()
      await waitForSuccessNotification(page, async () => {
        await respondToConfirmDialog(page, true, "admin-spec-client")
      })
      await page.getByText("State: Active").waitFor()
    })

    await test.step("delete the platform", async () => {
      await page.getByRole("button", { name: "Delete" }).click()
      await waitForSuccessNotification(
        page,
        async () => {
          await respondToConfirmDialog(page, true)
        },
        "Successfully deleted",
      )
      await page.getByRole("heading", { name: "Platforms" }).waitFor()
      await expect(page.getByRole("link", { name: PLATFORM })).toBeHidden()
    })
  })
})

test.describe("as a teacher", () => {
  test.use({ storageState: "src/states/teacher@example.com.json" })

  test("cannot manage registrations", async ({ page }) => {
    await page.goto("http://project-331.local/")
    await page.getByRole("heading", { name: "Navigation" }).waitFor()
    await expect(page.getByRole("link", { name: "LTI", exact: true })).toBeHidden()
    await page.goto("http://project-331.local/manage/lti/tools")
    // oxlint-disable-next-line playwright/no-networkidle -- there is nothing to wait for
    await page.waitForLoadState("networkidle")
    await expect(page.getByRole("link", { name: "Add tool" })).toBeHidden()
  })
})
