import { expect, test } from "@playwright/test"

import { Checkbox } from "@/utils/components/Checkbox"
import { TOOLS_COURSE_ID } from "@/utils/lti/browserTool"
import { createCoursePage, openCoursePageInEditor } from "@/utils/manageCoursePages"
import { waitForSuccessNotification } from "@/utils/notificationUtils"

test.use({ storageState: "src/states/admin@example.com.json" })

test("a teacher places a tool on a page and changes its settings", async ({ page }) => {
  await page.goto(`http://project-331.local/manage/courses/${TOOLS_COURSE_ID}/pages`)
  await createCoursePage(page, "top-level", "Page with a tool")
  await openCoursePageInEditor(page, "Page with a tool", "top-level")

  await page.getByLabel("Add block").click()
  await page.getByPlaceholder("Search").fill("external tool")
  await page.getByRole("option", { name: "External tool" }).click()

  // The page and its other blocks have fields and buttons of the same names.
  const block = page.locator('[data-type="moocfi/lti-tool"]')
  await block.getByRole("button", { name: "Tool", exact: true }).click()
  await page.getByRole("option", { name: "Browser test tool" }).click()
  await block.getByRole("textbox", { name: "Title" }).fill("Simulation")
  await block.getByRole("button", { name: "Add tool" }).click()
  await expect(block.getByText("Tool: Browser test tool")).toBeVisible()

  const newWindow = Checkbox.labelled(page, "Open in a new window", block)
  await newWindow.setChecked(true)
  await waitForSuccessNotification(page, async () => {
    await block.getByRole("button", { name: "Save" }).click()
  })

  await waitForSuccessNotification(page, async () => {
    await page.getByRole("button", { name: "Save", exact: true }).first().click()
  })
  await page.reload()
  await expect(block.getByText("Tool: Browser test tool")).toBeVisible()
  await expect(block.getByRole("textbox", { name: "Title" })).toHaveValue("Simulation")
  await newWindow.expectChecked()
})
