import type { Locator, Page } from "@playwright/test"

const REQUIRED_CREDIT_FIELDS = [
  ["Course code", "MODULE001"],
  ["Credits (ECTS)", "5"],
  ["Registration link", "https://example.com/register"],
] as const

/**
 * Opens a module's editor on the course's Modules tab and fills the credit fields it can't be saved
 * without, leaving any that already have a value. Returns the editor's form.
 */
export async function editModule(page: Page, courseId: string, moduleName: string) {
  await page.goto(`http://project-331.local/manage/courses/${courseId}/modules`)
  await page.getByRole("button", { name: `Edit module ${moduleName}`, exact: true }).click()
  const form: Locator = page
    .getByRole("button", { name: "Done" })
    .locator("xpath=ancestor::form[1]")
  for (const [name, value] of REQUIRED_CREDIT_FIELDS) {
    const field = form.getByRole("textbox", { name, exact: true })
    if ((await field.inputValue()) === "") {
      await field.fill(value)
    }
  }
  return form
}
