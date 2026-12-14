/* oxlint-disable playwright/prefer-locator */
import { test } from "@playwright/test"

import { createCourse } from "@/utils/flows/newCourse.flow"
import {
  createCourseChapter,
  createCoursePage,
  openCoursePageInEditor,
} from "@/utils/manageCoursePages"
import { waitForSuccessNotification } from "@/utils/notificationUtils"
import { selectOrganization } from "@/utils/organizationUtils"
import { ROUTE_TABS, routeTab } from "@/utils/routeTab"

import { selectCourseInstanceIfPrompted } from "../utils/courseMaterialActions"
import expectUrlPathWithRandomUuid from "../utils/expect"
import {
  getLocatorForNthExerciseServiceIframe,
  scrollLocatorsParentIframeToViewIfNeeded,
  waitForExerciseServiceIframeToBeStable,
} from "../utils/iframeLocators"

test.use({
  storageState: "src/states/teacher@example.com.json",
})

test("Creating a course an returning an exercise works", async ({ page }) => {
  await page.goto("http://project-331.local/organizations")

  await selectOrganization(page, "University of Helsinki, Department of Computer Science")
  await expectUrlPathWithRandomUuid(page, "/org/uh-cs")

  await createCourse(page, {
    name: "Introduction to System Level Testing",
    language: "English",
    teacherInChargeName: "teacher",
    teacherInChargeEmail: "teacher@example.com",
    description: "Course description",
  })

  await page
    .getByRole("link", { name: "Manage course 'Introduction to System Level Testing'" })
    .click()

  await routeTab(page, ROUTE_TABS.course, "Pages").click()

  await createCourseChapter(page, "The Levels of Testing")
  await createCourseChapter(page, "Unit testing")
  for (const pageTitle of ["Integration Testing", "System Testing", "Acceptance Testing"]) {
    await createCoursePage(page, { chapterNumber: 1 }, pageTitle)
  }

  await openCoursePageInEditor(page, "System Testing")

  await page.click('[aria-label="Add block"]')
  await page.keyboard.type("/paragraph")
  await page.click('button[role="option"]:has-text("Paragraph")')
  await page.keyboard.type("In system level testing, we test the system as a whole")
  await page.keyboard.press("Enter")
  await page.keyboard.type("/exercise")

  await page.click(`button:text("Exercise")`)

  await page.getByLabel("Exercise name", { exact: true }).click()
  await page.getByLabel("Exercise name", { exact: true }).fill("What is system testing")

  await page.click('[aria-label="Block: ExerciseTask"] [aria-label="Edit task"]')

  // Gutenberg 16.2's empty state is a ghost block whose placeholder is CSS-generated content,
  // which getByText cannot match. Match the block by role instead.
  await page.getByRole("document", { name: "Add default block" }).click()

  await page.keyboard.type("Please select the most correct alternative.")

  await page.getByText("Example Exercise").click()

  const frame = await getLocatorForNthExerciseServiceIframe(page, "example-exercise", 1)

  // The iframe resizes as the editor view loads; wait for it to settle so the click hits the button.
  await waitForExerciseServiceIframeToBeStable(page, "example-exercise", 1)
  await frame.getByText("New").first().click()

  await frame.locator(':nth-match([placeholder="Option text"], 1)').first().click()

  // Fill :nth-match(input, 2)
  await frame
    .locator(':nth-match([placeholder="Option text"], 1)')
    .fill("Manually reviewing the final system")

  // Adding the previous option grew the iframe; wait for the resize to settle before clicking again.
  await waitForExerciseServiceIframeToBeStable(page, "example-exercise", 1)
  await frame.getByText("New").first().click()

  await frame.locator(':nth-match([placeholder="Option text"], 2)').first().click()

  // Fill :nth-match(input, 4)
  await frame
    .locator(':nth-match([placeholder="Option text"], 2)')
    .fill("Automatically testing the whole system")

  // Adding the previous option grew the iframe; wait for the resize to settle before clicking again.
  await waitForExerciseServiceIframeToBeStable(page, "example-exercise", 1)
  await frame.getByText("New").first().click()

  await frame.locator(':nth-match([placeholder="Option text"], 3)').first().click()

  // Fill div:nth-child(3) .css-16b3rht
  await frame
    .locator(':nth-match([placeholder="Option text"], 3)')
    .fill("Testing one part of the system in isolation")

  // Check :nth-match(input[type="checkbox"], 2)
  await frame.locator(':nth-match(input[type="checkbox"], 2)').check()

  await waitForSuccessNotification(page, async () => {
    await page.getByRole("button", { name: "Save", exact: true }).click()
  })

  // Check that the assignment still displays after saving
  await page.click('[aria-label="Block: ExerciseTask"] [aria-label="Edit task"]')
  await page.getByText(`Please select the most correct alternative.`).waitFor()

  await page.goto(`http://project-331.local/org/uh-cs/courses/introduction-to-system-level-testing`)

  await selectCourseInstanceIfPrompted(page)

  await page.getByText("The Levels of Testing").click()
  await expectUrlPathWithRandomUuid(
    page,
    "/org/uh-cs/courses/introduction-to-system-level-testing/chapter-1",
  )

  await page.getByText("System Testing").first().click()
  await expectUrlPathWithRandomUuid(
    page,
    "/org/uh-cs/courses/introduction-to-system-level-testing/chapter-1/system-testing",
  )

  const frame2 = await getLocatorForNthExerciseServiceIframe(page, "example-exercise", 1)
  await scrollLocatorsParentIframeToViewIfNeeded(frame2)

  // The iframe resizes as the answer view loads; wait for it to settle so the click hits the option.
  await waitForExerciseServiceIframeToBeStable(page, "example-exercise", 1)
  await frame2.getByText("Automatically testing the whole system").first().click()

  await page.locator("#content >> text=Submit").click()

  await Promise.all([
    page.locator('span.heading:has-text("POINTS")').waitFor(),
    page.locator('div.points:has-text("1/1")').waitFor(),
  ])
})
