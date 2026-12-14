/* oxlint-disable playwright/no-wait-for-timeout, playwright/prefer-locator */
import { test } from "@playwright/test"

import { NO_H1 } from "@/utils/accessibilityCheck"
import { createCourse } from "@/utils/flows/newCourse.flow"
import { createCourseChapter, openCoursePageInEditor } from "@/utils/manageCoursePages"
import { selectOrganization } from "@/utils/organizationUtils"
import { ROUTE_TABS, routeTab } from "@/utils/routeTab"

import { selectCourseInstanceIfPrompted } from "../utils/courseMaterialActions"
import expectUrlPathWithRandomUuid from "../utils/expect"
import expectScreenshotsToMatchSnapshots from "../utils/screenshot"

test.use({
  storageState: "src/states/admin@example.com.json",
})

test("latex-block renders", async ({ page, headless }, testInfo) => {
  await page.goto("http://project-331.local/organizations")

  await selectOrganization(page, "University of Helsinki, Department of Mathematics and Statistics")

  await createCourse(page, {
    name: "Latex course",
    language: "English",
    teacherInChargeName: "teacher",
    teacherInChargeEmail: "teacher@example.com",
    description: "Course description",
  })

  await page.locator("[aria-label=\"Manage course 'Latex course'\"] svg").click()
  await expectUrlPathWithRandomUuid(page, "/manage/courses/[id]")

  await routeTab(page, ROUTE_TABS.course, "Pages").click()
  await expectUrlPathWithRandomUuid(page, "/manage/courses/[id]/pages")

  await createCourseChapter(page, "first page")
  await openCoursePageInEditor(page, "first page")
  // - CHAPTER GRID
  await page.getByText("Pages in chapter placeholder").click()
  await page.waitForTimeout(100)

  await page.click('[aria-label="Options"]')
  await page.waitForTimeout(100)

  await page.getByText("Delete").click()
  await page.waitForTimeout(100)
  // - EXERCISES
  await page.click(
    "text=Exercises In Chapter PlaceholderThis block is placed on each chapter front page,",
  )
  await page.waitForTimeout(100)

  await page.click('[aria-label="Options"]')
  await page.waitForTimeout(100)

  await page.getByText("Delete").click()
  await page.waitForTimeout(100)

  await page.click('[aria-label="Options"]')
  await page.waitForTimeout(100)

  await page.getByText("Delete").click()
  await page.waitForTimeout(100)
  // - CREATE LATEX BLOCK

  await page
    .locator('[aria-label="Empty block\\; start writing or type forward slash to choose a block"]')
    // oxlint-disable-next-line playwright/no-force-option
    .click({ force: true })

  await page
    .locator('[aria-label="Empty block\\; start writing or type forward slash to choose a block"]')
    .type(`/latex`)

  await page.click('button[role="option"]:has-text("Latex")')
  // Fill textarea
  await page.fill("textarea", "\\int^\\infty_{-\\infty} e^{-x^2} dx = \\sqrt{\\pi}")
  // Focus the block
  await page.locator("textarea").click()

  await page.click(`[aria-label="Options"]`)
  await page.waitForTimeout(100)
  await page.click(`text=Add after`)
  await page.waitForTimeout(100)

  await page.click(
    `[aria-label="Empty block; start writing or type forward slash to choose a block"]`,
    // oxlint-disable-next-line playwright/no-force-option
    { force: true },
  )
  await page.type(
    `[aria-label="Empty block; start writing or type forward slash to choose a block"]`,
    "Inline latex: [latex]e = \\lim_{n \\rightarrow \\infty} (1 + \\frac{1}{n})^n[/latex]",
  )
  await page.press(
    "text=Inline latex: [latex]e = \\lim_{n \\rightarrow \\infty} (1 + \\frac{1}{n})^n[/latex]",
    "Enter",
  )
  await page.type(
    '[aria-label="Empty block; start writing or type forward slash to choose a block"]',
    "Wubba Lubba Dub Dub",
  )

  await page.getByRole("button", { name: "Save", exact: true }).click()
  await page.waitForTimeout(200)

  await page.goto(`http://project-331.local/org/uh-mathstat`)
  // Click text=Latex course
  await page.getByText("Latex course").click()

  await selectCourseInstanceIfPrompted(page)

  await page.getByText("first page").click()
  await expectUrlPathWithRandomUuid(page, "/org/uh-mathstat/courses/latex-course/chapter-1")

  await expectScreenshotsToMatchSnapshots({
    axeSkip: [NO_H1],
    screenshotTarget: page,
    headless,
    testInfo,
    snapshotName: "latex",
    waitForTheseToBeVisibleAndStable: [
      page.getByText("Inline latex"),
      page.getByText("Wubba Lubba Dub Dub"),
    ],
  })
})
