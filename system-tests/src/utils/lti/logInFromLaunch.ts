import type { Page } from "@playwright/test"

/**
 * Logs a seeded student in on the login page, back to the continue page.
 * Accounts that have not answered the research consent question are asked it before they get back.
 */
export const logInFromLaunch = async (page: Page, email: string) => {
  await page.getByRole("textbox", { name: "Email" }).fill(email)
  await page.getByRole("textbox", { name: "Password", exact: true }).fill(email.split("@")[0] ?? "")
  const consentDialog = page.getByTestId("research-consent-dialog")
  // Waited for from the start, because a linked launch leaves the continue page at once.
  const backFromLogin = page.waitForURL("**/lti/continue?code=*")
  await Promise.all([
    page.locator("id=login-button").click(),
    Promise.race([backFromLogin, consentDialog.waitFor()]),
  ])
  if (await consentDialog.isVisible()) {
    await consentDialog.getByRole("radio", { name: "I do not want to participate" }).check()
    await consentDialog.getByRole("button", { name: "Save" }).click()
  }
  await backFromLogin
}
