import { expect, test } from "@playwright/test"

import accessibilityCheck from "@/utils/accessibilityCheck"
import { ORIGIN } from "@/utils/creditRegistration"
import { respondToConfirmDialog } from "@/utils/dialogs"
import { selectSignupCountry } from "@/utils/flows/signup.flow"
import { newMockPlatformSession, startMockLaunch } from "@/utils/lti/mockPlatform"
import { waitForSuccessNotification } from "@/utils/notificationUtils"

/** From `seed_lti/entry.rs`. */
const EXAM_ID = "171a0000-0000-4a5e-9e6e-c0de0000a002"
const EXAM_URL = `**/org/lti/exams/${EXAM_ID}`
/** The mock platform's login page is on this site, so a return URL here is on its own site. */
const RETURN_URL = `${ORIGIN}/api/v0/mock-lti-platform/jwks.json`
const BACK_LINK = "Back to Mock LTI platform"

test("A new learner signs up with the platform's details and finds the way back", async ({
  page,
}) => {
  const session = newMockPlatformSession()
  const ownEmail = `lti-${session}@example.com`
  await startMockLaunch(page, session, {
    sub: `sign-up-${session}`,
    target: `exam:${EXAM_ID}`,
    givenName: "Maija",
    familyName: "Mallikas",
    email: `platform-${session}@example.com`,
    returnUrl: RETURN_URL,
  })

  await test.step("The form is filled in, and the learner uses another email", async () => {
    await page.getByRole("main").getByRole("link", { name: "Create an account" }).click()
    await expect(page.getByRole("textbox", { name: "First name" })).toHaveValue("Maija")
    await expect(page.getByRole("textbox", { name: "Last name" })).toHaveValue("Mallikas")
    const email = page.getByRole("textbox", { name: "Email" })
    await expect(email).toHaveValue(`platform-${session}@example.com`)
    await expect(page.getByText("Mock LTI platform sent the details")).toBeVisible()
    await accessibilityCheck(page, "Sign-up filled in from an LTI launch")
    await email.fill(ownEmail)
    await selectSignupCountry(page, "Andorra")
    await page.getByRole("textbox", { name: "Password", exact: true }).fill("sign-up-password")
    await page.getByRole("textbox", { name: "Confirm password" }).fill("sign-up-password")
    await waitForSuccessNotification(page, async () => {
      await page.getByRole("button", { name: "Create an account" }).click()
    })
    await page.getByRole("radio", { name: "I do not want to participate" }).check()
    await waitForSuccessNotification(page, async () => {
      await page.getByRole("button", { name: "Save" }).click()
    })
    await page.getByRole("button", { name: "Done" }).click()
  })

  await test.step("The launch still has to be confirmed", async () => {
    await expect(page.getByText(ownEmail, { exact: true })).toBeVisible()
    await page.getByRole("button", { name: "Connect and continue" }).click()
    await page.waitForURL(EXAM_URL)
  })

  await test.step("The top bar has the way back", async () => {
    await page.getByTestId("topbar-quick-actions").click()
    await expect(page.getByRole("menuitem", { name: BACK_LINK })).toHaveAttribute(
      "href",
      RETURN_URL,
    )
    await page.keyboard.press("Escape")
  })

  await test.step("So does the end of the exam", async () => {
    await expect(page.getByRole("link", { name: BACK_LINK })).toHaveCount(0)
    await page.getByRole("button", { name: "Start the exam!" }).click()
    await respondToConfirmDialog(page, true)
    await page.getByRole("button", { name: "End exam" }).click()
    await respondToConfirmDialog(page, true)
    await expect(page.getByRole("link", { name: BACK_LINK })).toHaveAttribute("href", RETURN_URL)
  })
})
