import { expect, test } from "@playwright/test"

import accessibilityCheck from "../../../utils/accessibilityCheck"
import { ADMIN_STORAGE_STATE } from "../../../utils/fixtures"
import { PLATFORM_URL } from "../../../utils/lti/browserTool"
import {
  AGS_SCOPES,
  authorizeTool,
  LEARNER_SUB,
  lineItemOfLink,
  postScore,
} from "../../../utils/lti/servicesTool"

// The seeded course "LTI services" and its exercise whose deadline has passed.
const COURSE_ID = "171d0000-0000-4a5e-9e6e-c0de00000003"
const LINE_ITEMS_URL = `${PLATFORM_URL}/ags/courses/${COURSE_ID}/lineitems`
const CLOSED_EXERCISE_LINK = "171d0000-0000-4a5e-9e6e-c0de00000201"
const COURSE_LTI_PAGE = `http://project-331.local/manage/courses/${COURSE_ID}/other/lti`

test.describe("A teacher", () => {
  test.use({ storageState: ADMIN_STORAGE_STATE })

  test("sees why a tool's score gave no points", async ({ page, request }) => {
    await test.step("The tool sends a score after the deadline", async () => {
      const headers = await authorizeTool(request, AGS_SCOPES)
      const lineItem = await lineItemOfLink(request, headers, LINE_ITEMS_URL, CLOSED_EXERCISE_LINK)
      const score = await postScore(request, headers, lineItem, LEARNER_SUB, 80)
      expect(score.status()).toBe(403)
    })

    await page.goto(COURSE_LTI_PAGE)
    const lineItems = page.getByRole("grid", { name: "Scores from external tools" })
    const closed = lineItems.getByRole("row").filter({ hasText: "Closed tool exercise" })
    await expect(closed).toContainText("Services test tool")
    await closed.getByRole("button", { name: "Show log: Closed tool exercise" }).click()

    const dialog = page.getByRole("dialog", { name: "Scores that gave no points" })
    const late = dialog.getByRole("row").filter({
      hasText:
        "The score came after the deadline of the exercise, and the tool did not say that the work was submitted before it.",
    })
    await expect(late).toContainText("Services learner-1")
    await expect(late).toContainText("80 / 100")
    await accessibilityCheck(page, "Log of a tool's scores")
  })
})
