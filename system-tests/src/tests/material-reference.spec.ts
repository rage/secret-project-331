/* oxlint-disable playwright/prefer-locator */
import { expect, test } from "@playwright/test"

import accessibilityCheck, { NO_H1 } from "@/utils/accessibilityCheck"
import { openCoursePageInEditor } from "@/utils/manageCoursePages"
import { waitForSuccessNotification } from "@/utils/notificationUtils"
import { selectOrganization } from "@/utils/organizationUtils"
import { ROUTE_TABS, routeTab } from "@/utils/routeTab"
import { selectTab } from "@/utils/selectTab"

import { selectCourseInstanceIfPrompted } from "../utils/courseMaterialActions"
import expectScreenshotsToMatchSnapshots from "../utils/screenshot"
test.use({
  storageState: "src/states/admin@example.com.json",
})

test("material reference tests", async ({ page, headless }, testInfo) => {
  test.slow()
  await page.goto("http://project-331.local/organizations")

  await selectOrganization(page, "University of Helsinki, Department of Mathematics and Statistics")

  await page.locator("[aria-label=\"Manage course \\'Material references course\\'\"] svg").click()
  await selectTab(page, "Other")
  await routeTab(page, ROUTE_TABS.courseOther, "References").click()

  await expectScreenshotsToMatchSnapshots({
    screenshotTarget: page,
    headless,
    testInfo,
    snapshotName: "material-reference-list",
    waitForTheseToBeVisibleAndStable: [page.getByText("Add new reference")],
  })

  await page.getByText("Add new reference").click()

  await expectScreenshotsToMatchSnapshots({
    axeSkip: [NO_H1],
    screenshotTarget: page,
    headless,
    testInfo,
    snapshotName: "add-new-material-reference-dialog",
    waitForTheseToBeVisibleAndStable: [page.getByText("Submit")],
  })

  await page.locator('textarea[name="references"]').click()

  // Fill textarea[name="references"]
  await page.locator('textarea[name="references"]').fill(
    `
@incollection{wang2003artificial,
  title={Artificial neural network},
  author={Wang, Sun-Chong},
  booktitle={Interdisciplinary computing in java programming},
  pages={81--100},
  year={2003},
  publisher={Springer}
}
      `,
  )

  await page.getByText("Submit").click()

  await page.getByText("Success").first().waitFor()

  // If the bibtext fails to parse, an error will be displayed.
  await page.getByText("Error").first().waitFor({ state: "hidden" })

  await expectScreenshotsToMatchSnapshots({
    axeSkip: ["heading-order"],
    screenshotTarget: page,
    headless,
    testInfo,
    snapshotName: "new-material-reference-added",
    waitForTheseToBeVisibleAndStable: [page.getByText("Add new reference")],
    clearNotifications: true,
  })

  await page.getByText("Edit reference").click()

  await expectScreenshotsToMatchSnapshots({
    axeSkip: ["heading-order", NO_H1],
    screenshotTarget: page,
    headless,
    testInfo,
    snapshotName: "material-reference-editor",
    waitForTheseToBeVisibleAndStable: [page.getByRole("heading", { name: "Edit reference" })],
  })

  // Fill textarea[name="references"]
  await page
    .locator('textarea[name="reference"]')
    .fill(
      "@incollection{wang2003,\n  title={Artificial neural network},\n  author={Wang, Sun-Chong},\n  booktitle={Interdisciplinary computing in java programming},\n  pages={81--100},\n  year={2003},\n  publisher={Springer}\n}\n",
    )

  await page.getByText("Save").click()

  await page.getByText("Success").first().waitFor()

  await expectScreenshotsToMatchSnapshots({
    axeSkip: ["heading-order"],
    screenshotTarget: page,
    headless,
    testInfo,
    snapshotName: "material-reference-edited",
    waitForTheseToBeVisibleAndStable: [page.getByText("Add new reference")],
    clearNotifications: true,
  })

  await routeTab(page, ROUTE_TABS.course, "Pages").click()

  await openCoursePageInEditor(page, "Page One", { chapterNumber: 1 })

  await page.locator('[aria-label="Add block"]').click()

  await page.locator('button[role="option"]:has-text("Paragraph")').click()

  const PARAGRAPH = `This paragraph contains a citation\\cite{wang2003}.`

  await page.fill(
    '[aria-label="Empty block\\; start writing or type forward slash to choose a block"]',
    PARAGRAPH,
  )

  // Create table with citations
  await page.keyboard.press("Enter")
  await page.fill(
    '[aria-label="Empty block\\; start writing or type forward slash to choose a block"]',
    "/table",
  )
  await page.keyboard.press("Enter")

  const TABLE_CONTENT = ["This cell contains citation\\cite{wang2003}", "Blank", "Blank", "Blank"]
  const CAPTION_CONTENT = "This caption has citation\\cite{wang2003}"

  await page.getByText("Create Table").click()

  // safe: TABLE_CONTENT is a literal array with four entries
  await page.locator('[aria-label="Body cell text"]').first().fill(TABLE_CONTENT[0]!)

  await page.locator('[aria-label="Body cell text"]').nth(1).fill(TABLE_CONTENT[1]!)

  await page.locator('[aria-label="Body cell text"]').nth(2).fill(TABLE_CONTENT[2]!)

  await page.locator('[aria-label="Body cell text"]').nth(3).fill(TABLE_CONTENT[3]!)

  await page.getByLabel("Add caption").click()

  await page.locator('[aria-label="Table caption text"]').fill(CAPTION_CONTENT)

  await waitForSuccessNotification(page, async () => {
    await page.getByText("Save").nth(3).click()
  })

  await page.goto(
    "http://project-331.local/org/uh-mathstat/courses/material-references-course/chapter-1/page-1",
  )

  await selectCourseInstanceIfPrompted(page)

  await expectScreenshotsToMatchSnapshots({
    screenshotTarget: page,
    headless,
    testInfo,
    snapshotName: "citation-paragraph",
    beforeScreenshot: async () =>
      await page.locator(`text=This paragraph contains a citation`).scrollIntoViewIfNeeded(),
  })

  await page.getByText("References", { exact: true }).scrollIntoViewIfNeeded()

  await expectScreenshotsToMatchSnapshots({
    screenshotTarget: page,
    headless,
    testInfo,
    snapshotName: "closed-course-material-reference-list",
    waitForTheseToBeVisibleAndStable: [page.getByText("References", { exact: true })],
    beforeScreenshot: async () =>
      await page.getByText("References", { exact: true }).scrollIntoViewIfNeeded(),
  })

  await page.getByText("References", { exact: true }).click()

  await expectScreenshotsToMatchSnapshots({
    screenshotTarget: page,
    headless,
    testInfo,
    snapshotName: "open-course-material-reference-list",
    waitForTheseToBeVisibleAndStable: [
      page.getByText("References", { exact: true }),
      page.locator("text=Wang"),
    ],
    beforeScreenshot: async () =>
      await page.getByText("References", { exact: true }).scrollIntoViewIfNeeded(),
  })

  await test.step("Citation link is accessible and reaches the reference", async () => {
    await accessibilityCheck(page, "Reference citation closed view")
    await page.getByRole("link", { name: "[1]" }).first().click()
    await expect(page.locator("#ref-1")).toBeFocused()
    await expect(page.locator("#ref-1")).toContainText("Wang")
    await accessibilityCheck(page, "Reference citation after navigation")
    await expect(page.locator("#content")).toMatchAriaSnapshot(`
    - paragraph:
      - text: This paragraph contains a citation
      - superscript:
        - link
    `)
  })
})
