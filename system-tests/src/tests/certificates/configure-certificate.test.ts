import { test } from "@playwright/test"

import { Select } from "@/utils/components/Select"
import { respondToConfirmDialog } from "@/utils/dialogs"
import { selectOrganization } from "@/utils/organizationUtils"
import { ROUTE_TABS, routeTab } from "@/utils/routeTab"

import expectScreenshotsToMatchSnapshots from "../../utils/screenshot"

test.use({
  storageState: "src/states/teacher@example.com.json",
})

test("Configuring certificates works", async ({ page, headless }, testInfo) => {
  // go to config page
  await page.goto("http://project-331.local/organizations")
  await selectOrganization(page, "University of Helsinki, Department of Computer Science")

  await page.getByRole("link", { name: "Manage course 'Certificates'" }).click()
  await routeTab(page, ROUTE_TABS.course, "Course instances").click()
  await page
    .getByTestId("course-instance-card")
    .filter({ has: page.getByRole("heading", { name: "Default", exact: true }) })
    .getByRole("link", { name: "Manage certificates" })
    .click()

  await expectScreenshotsToMatchSnapshots({
    screenshotTarget: page,
    headless,
    testInfo,
    snapshotName: "management-page",
  })

  // create certificate with cancel and confirm on save
  await page
    .getByRole("listitem")
    .filter({
      hasText: "Module: Another module",
    })
    .getByRole("button", { name: "Create certificate configuration" })
    .click()
  await page.getByRole("button", { name: "Cancel" }).click()
  await page
    .getByRole("listitem")
    .filter({
      hasText: "Module: Another module",
    })
    .getByRole("button", { name: "Create certificate configuration" })
    .click()
  await page.locator("input[name=backgroundSvg]").setInputFiles({
    name: "background.svg",
    mimeType: "image/svg+xml",
    buffer: Buffer.from(
      '<svg version="1.1" width="300" height="200" xmlns="http://www.w3.org/2000/svg"> <text x="150" y="125" font-size="60" text-anchor="middle" fill="white">SVG</text> </svg>',
    ),
  })
  // add grade to certificate
  await page.getByLabel("Grade").click()
  await page.locator("input[name=gradePosX]").fill("50%")
  await page.locator("input[name=gradePosY]").fill("88%")
  await page.locator("input[name=gradeFontSize]").fill("30px")
  await page.locator("input[name=gradeTextColor]").fill("black")
  const gradeTextAnchor = new Select(page, page.locator("#gradeTextAnchor"))
  await gradeTextAnchor.chooseOptionByValue("middle")
  await page.getByRole("button", { name: "Save" }).click()

  // disable/enable generating certs with confirmation dialog
  await page
    .getByRole("listitem")
    .filter({
      hasText: "Module: Another module",
    })
    .getByRole("button", { name: "Enable generating certificates" })
    .click()
  await respondToConfirmDialog(page, true)
  await page
    .getByRole("listitem")
    .filter({
      hasText: "Module: Another module",
    })
    .getByRole("button", { name: "Disable generating certificates" })
    .click()
  await respondToConfirmDialog(page, true)

  // edit with cancel and save
  await page
    .getByRole("listitem")
    .filter({
      hasText: "Module: Another module",
    })
    .getByRole("button", { name: "Edit" })
    .click()
  await expectScreenshotsToMatchSnapshots({
    screenshotTarget: page,
    headless,
    testInfo,
    snapshotName: "editing-config",
    scrollToYCoordinate: 800,
    // wait for the Cancel button to be visible to ensure the form has rendered completely
    waitForTheseToBeVisibleAndStable: [page.getByText("Cancel")],
    clearNotifications: true,
  })
  await page
    .getByRole("listitem")
    .filter({
      hasText: "Module: Another module",
    })
    .getByRole("button", { name: "Save" })
    .click()

  await page
    .getByRole("listitem")
    .filter({
      hasText: "Module: Another module",
    })
    .getByRole("button", { name: "Delete" })
    .click()
  await respondToConfirmDialog(page, true)
})
