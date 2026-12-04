/* oxlint-disable playwright/prefer-locator */
import { test } from "@playwright/test"

import { NO_H1 } from "@/utils/accessibilityCheck"
import { selectOrganization } from "@/utils/organizationUtils"

import { selectCourseInstanceIfPrompted } from "../utils/courseMaterialActions"
import expectUrlPathWithRandomUuid from "../utils/expect"
import expectScreenshotsToMatchSnapshots from "../utils/screenshot"
test.use({
  storageState: "src/states/teacher@example.com.json",
})

test("content search", async ({ page, headless }, testInfo) => {
  await page.goto("http://project-331.local/organizations")

  await selectOrganization(page, "University of Helsinki, Department of Computer Science")
  await expectUrlPathWithRandomUuid(page, "/org/uh-cs")

  await page.getByRole("link", { name: "Introduction to Course Material", exact: true }).click()

  await selectCourseInstanceIfPrompted(page)

  await page.getByRole("link", { name: "Chapter 2: User Experience" }).click()

  await page.getByText("User research").first().click()

  await page.click('[aria-label="Search for pages"]')

  await page.click('[placeholder="Search..."]')

  // Fill [placeholder="Search..."]
  await page.fill('[placeholder="Search..."]', "ma")
  await page.getByText("Human-machine interface").first().waitFor()

  await expectScreenshotsToMatchSnapshots({
    axeSkip: ["aria-hidden-focus", "landmark-unique", "landmark-one-main", NO_H1],
    headless,
    testInfo,
    screenshotTarget: page,
    snapshotName: "search-content-with-short-prefix",
    waitForTheseToBeVisibleAndStable: [page.getByText("Human-machine interface").first()],
    screenshotOptions: { maxDiffPixelRatio: 0.05 },
  })

  await page.getByText("Human-machine interface").first().click()

  await expectUrlPathWithRandomUuid(
    page,
    "/org/uh-cs/courses/introduction-to-course-material/chapter-1/human-machine-interface",
  )

  await page.click('[aria-label="Search for pages"]')

  await page.click('[placeholder="Search..."]')

  // Fill [placeholder="Search..."]
  await page.fill('[placeholder="Search..."]', "welcome course")
  await page.getByText("Welcome to Introduction to Course Material In this course you'll").waitFor()

  await expectScreenshotsToMatchSnapshots({
    axeSkip: ["aria-hidden-focus", "landmark-one-main", NO_H1],
    screenshotTarget: page,
    headless,
    testInfo,
    snapshotName: "search-content-with-two-words-not-just-after-each-other",
    waitForTheseToBeVisibleAndStable: [
      page.getByText("Welcome to Introduction to Course Material"),
    ],
  })

  // phrases should be ranked higher than word matches
  // For example if the search word is banana cat the text banana cat should be
  // ranked higher than the text banana ...lots of random text... cat
  await page.fill('[placeholder="Search..."]', "banana cat")
  await page.getByText("banana cat enim").waitFor()

  await expectScreenshotsToMatchSnapshots({
    axeSkip: ["landmark-one-main", NO_H1],
    screenshotTarget: page,
    headless,
    testInfo,
    snapshotName: "search-continuous-phrases-ranked-higher-than-word-matches",
    waitForTheseToBeVisibleAndStable: [page.getByText("banana cat enim")],
  })
})
