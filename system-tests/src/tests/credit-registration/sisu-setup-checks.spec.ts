import { ORIGIN, SISU_SETUP_COURSE_ID, SISU_SETUP_COURSE_SLUG } from "@/utils/creditRegistration"
import { ADMIN_STORAGE_STATE, expect, testThatCanFail as test } from "@/utils/nonBlockingTest"
import { runTick } from "@/utils/suotarControl"

/**
 * Owns the `credit-registration-sisu-setup` course, whose MOCK101 code the mock Sisu catalog breaks.
 * The tick is scoped to that course so it checks no other spec's codes.
 */
test.use({ storageState: ADMIN_STORAGE_STATE })

const COURSE_URL = `${ORIGIN}/manage/credit-registration/courses/${SISU_SETUP_COURSE_ID}`
const SISU_STAFF_ORIGIN = /^https:\/\/sisu\.helsinki\.fi\//

test("An admin sees the broken code's Sisu setup problems and links into Sisu", async ({
  page,
  request,
}) => {
  // Codes not yet checked are due, so a first run checks both; a rerun finds the stored results.
  await runTick(request, "sisu-catalog", { courseSlug: SISU_SETUP_COURSE_SLUG })

  await page.goto(COURSE_URL)
  const card = page.locator("#sisu-MOCK101")
  await expect(card.getByRole("heading", { name: /MOCK101/ }).first()).toBeVisible()
  await expect(card.getByRole("heading", { name: "Checks" })).toBeVisible()
  await expect(card.getByRole("rowheader", { name: "Problems" })).toBeVisible()

  const staffView = card.getByRole("link", { name: /Staff view/ }).first()
  await expect(staffView).toHaveAttribute("href", SISU_STAFF_ORIGIN)
  await expect(staffView).toHaveAttribute("target", "_blank")
  await expect(card.getByRole("link", { name: /JSON in Kori/ }).first()).toHaveAttribute(
    "target",
    "_blank",
  )
})
