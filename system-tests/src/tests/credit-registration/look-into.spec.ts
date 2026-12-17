import type { Locator, Page } from "@playwright/test"

import { Select } from "@/utils/components/Select"
import {
  LOOK_INTO_BULK_COURSE_ID,
  myCreditRegistrations,
  ORIGIN,
  seededStudentStorageState,
} from "@/utils/creditRegistration"
import { attentionItems, listedAttentionItems } from "@/utils/creditRegistrationAdmin"
import { ADMIN_STORAGE_STATE, expect, testThatCanFail as test } from "@/utils/nonBlockingTest"
import expectScreenshotsToMatchSnapshots from "@/utils/screenshot"
import { scrollToTableRow } from "@/utils/tableRows"
import { pollUntil } from "@/utils/waitingUtils"

/**
 * Owns the three look-into courses and their `look-into-*` accounts, which hold no student number
 * and are seeded stuck in Needs attention: they pressed "I have enrolled" two hours ago, and
 * each code's enrollment list was fetched since. The seeded fetch keeps the workers off those lists
 * for days, so nothing but this file mails or moves these rows.
 *
 * Serial, because the bulk test reads the whole Needs attention section the other tests' rows sit
 * in.
 */
test.describe.configure({ mode: "serial" })
test.use({ storageState: ADMIN_STORAGE_STATE })

const NEEDS_ATTENTION_URL = `${ORIGIN}/manage/credit-registration/errors`

const LINKING_ACCOUNT = {
  email: "look-into-linking@example.com",
  name: "Zzyzx Lookintolinking",
  studentNumber: "090010013",
  sisuEmail: "zzyzx.lookintolinking@helsinki.example.com",
}
const NOT_ENROLLED_ACCOUNT = {
  email: "look-into-not-enrolled@example.com",
  name: "Zzyzx Lookintonotenrolled",
} as const
const OLD_ACCOUNT_WAITING = {
  email: "look-into-old-account@example.com",
  name: "Zzyzx Lookintoold",
}
const OLD_ACCOUNT_HOLDER = {
  email: "look-into-old-account-older@example.com",
  studentNumber: "090010026",
  sisuEmail: "zzyzx.lookintoold@helsinki.example.com",
}
const BULK_EMAILS = ["look-into-bulk-1@example.com", "look-into-bulk-2@example.com"] as const

const LOOK_INTO_SLUG = "credit-registration-look-into"

/**
 * The timeline phase whose section lists the seeded row, once the attention list carries it; the
 * workers materialize nothing here.
 */
const waitForAttentionPhase = (page: Page, email: string): Promise<string> =>
  pollUntil(
    async () =>
      (await attentionItems(page.request)).phases.find((phase) =>
        phase.items.some(
          (item) => item.email === email && item.reasons.includes("student_number_stuck"),
        ),
      )?.phase ?? null,
    { description: `${email} to be stuck in Needs attention` },
  )

const attentionSection = (page: Page, phase: string): Locator =>
  page.locator(`#needs-attention-${phase}`)

const attentionRow = (page: Page, email: string): Locator =>
  page.getByRole("row").filter({ hasText: email })

const openLookInto = async (page: Page, account: { email: string; name: string }) => {
  const phase = await waitForAttentionPhase(page, account.email)
  await page.goto(NEEDS_ATTENTION_URL)
  const table = attentionSection(page, phase).getByRole("grid")
  const row = await scrollToTableRow(table, attentionRow(page, account.email))
  await row.getByRole("button", { name: "Look into this" }).click()
  const dialog = page.getByRole("dialog", { name: `Look into this: ${account.name}` })
  await expect(dialog).toBeVisible()
  return dialog
}

test("Look into this: a person on the enrollment list gets the linking email", async ({
  page,
  headless,
}, testInfo) => {
  const dialog = await openLookInto(page, LINKING_ACCOUNT)
  const people = dialog.getByRole("grid", {
    name: "People on the CRS-LOOK-LINK-101 enrollment list",
  })
  const person = await scrollToTableRow(
    people,
    people.getByRole("row").filter({ hasText: LINKING_ACCOUNT.studentNumber }),
  )
  await expect(person).toContainText(LINKING_ACCOUNT.sisuEmail)
  await expect(person).toContainText("Not linked")
  await expect(dialog.getByRole("button", { name: "Next" })).toBeDisabled()

  await expectScreenshotsToMatchSnapshots({
    screenshotTarget: dialog,
    headless,
    testInfo,
    snapshotName: "look-into-find-the-person",
    waitForTheseToBeVisibleAndStable: [person],
  })

  await person.getByRole("radio").check()
  await dialog.getByRole("button", { name: "Next" }).click()

  const recipients = dialog.getByRole("grid", { name: "Emails the action sends" })
  const linkingEmail = recipients.getByRole("row").filter({ hasText: "Linking email" })
  await expect(linkingEmail).toContainText(LINKING_ACCOUNT.sisuEmail)
  await expectScreenshotsToMatchSnapshots({
    screenshotTarget: dialog,
    headless,
    testInfo,
    snapshotName: "look-into-summary-linking-email",
    waitForTheseToBeVisibleAndStable: [linkingEmail],
  })

  await dialog.getByRole("button", { name: "Send the linking email" }).click()
  await expect(page.getByText("An email is queued and will be sent shortly.")).toBeVisible()
  await expect(dialog).toBeHidden()
  await expect(attentionRow(page, LINKING_ACCOUNT.email)).toHaveCount(0)
})

test("Look into this: a student marked not enrolled sees the notice above the enroll step", async ({
  page,
  browser,
  headless,
}, testInfo) => {
  const dialog = await openLookInto(page, NOT_ENROLLED_ACCOUNT)
  await dialog.getByRole("radio", { name: "Nobody on the list is this student" }).check()
  await dialog.getByRole("button", { name: "Next" }).click()

  await dialog.getByRole("radio", { name: "Not enrolled" }).check()
  await dialog.getByRole("button", { name: "Next" }).click()

  await expect(dialog.getByRole("checkbox", { name: "Email the student" })).toBeChecked()
  await expect(
    dialog
      .getByRole("grid", { name: "Emails the action sends" })
      .getByRole("row")
      .filter({ hasText: "Not enrolled in Sisu" }),
  ).toContainText(NOT_ENROLLED_ACCOUNT.email)
  await dialog.getByRole("button", { name: "Mark as not enrolled in Sisu" }).click()
  await expect(page.getByText("Marked as not enrolled in Sisu.")).toBeVisible()
  await expect(attentionRow(page, NOT_ENROLLED_ACCOUNT.email)).toHaveCount(0)

  const studentContext = await browser.newContext({
    storageState: seededStudentStorageState(NOT_ENROLLED_ACCOUNT.email),
  })
  try {
    const studentPage = await studentContext.newPage()
    const registration = (await myCreditRegistrations(studentPage.request)).find(
      (row) => row.course_slug === LOOK_INTO_SLUG,
    )
    expect(registration, "the student has no registration on the look-into course").toBeDefined()
    await studentPage.goto(`${ORIGIN}/completion-registration/${registration?.course_module_id}`)

    const notice = studentPage.getByText(
      /did not find a completed enrollment for you on CRS-LOOK-101/,
    )
    await expect(studentPage.getByText("Your Sisu enrollment is not complete")).toBeVisible()
    await expect(notice).toBeVisible()
    const enrollStep = studentPage.getByRole("button", { name: "I have enrolled", exact: true })
    await expect(enrollStep).toBeVisible()

    await expectScreenshotsToMatchSnapshots({
      screenshotTarget: studentPage,
      headless,
      testInfo,
      snapshotName: "look-into-not-enrolled-student-notice",
      waitForTheseToBeVisibleAndStable: [notice, enrollStep],
    })
  } finally {
    await studentContext.close()
  }
})

test("Look into this: the account search finds the old account holding the number", async ({
  page,
}) => {
  const dialog = await openLookInto(page, OLD_ACCOUNT_WAITING)
  const people = dialog.getByRole("grid", { name: "People on the CRS-LOOK-101 enrollment list" })
  const person = await scrollToTableRow(
    people,
    people.getByRole("row").filter({ hasText: OLD_ACCOUNT_HOLDER.studentNumber }),
  )
  await expect(person).toContainText(OLD_ACCOUNT_HOLDER.email)
  await person.getByRole("radio").check()
  await dialog.getByRole("button", { name: "Next" }).click()

  await dialog
    .getByRole("textbox", { name: "Student number or name" })
    .fill(OLD_ACCOUNT_HOLDER.studentNumber)
  await dialog.getByRole("button", { name: "Search", exact: true }).click()
  const account = dialog
    .getByRole("grid", { name: `Accounts for “${OLD_ACCOUNT_HOLDER.studentNumber}”` })
    .getByRole("row")
    .filter({ hasText: OLD_ACCOUNT_HOLDER.email })
  await account.getByRole("radio").check()

  const comparison = dialog.getByRole("grid", { name: "The Sisu person and the two accounts" })
  await expect(comparison).toContainText(OLD_ACCOUNT_HOLDER.sisuEmail)
  await expect(comparison).toContainText(OLD_ACCOUNT_WAITING.email)
  await expect(comparison).toContainText(OLD_ACCOUNT_HOLDER.email)
  await expect(dialog.getByText("Staff judgment").first()).toBeVisible()
  await expect(dialog.getByRole("button", { name: "Next" })).toBeDisabled()
  await dialog.getByRole("checkbox", { name: "I judge these to be the same person" }).check()
  await dialog.getByRole("button", { name: "Next" }).click()

  const recipients = dialog.getByRole("grid", { name: "Emails the action sends" })
  await expect(recipients.getByRole("row")).toHaveCount(4)
  await expect(
    recipients.getByRole("row").filter({ hasText: "Instructions for the other account" }),
  ).toContainText(OLD_ACCOUNT_HOLDER.email)
  await expect(
    recipients.getByRole("row").filter({ hasText: "Instructions for the Sisu address" }),
  ).toContainText(OLD_ACCOUNT_HOLDER.sisuEmail)
  await expect(
    recipients.getByRole("row").filter({ hasText: "Instructions for this account" }),
  ).toContainText(OLD_ACCOUNT_WAITING.email)
  await expect(dialog.getByRole("button", { name: "Send the instructions" })).toBeEnabled()
  await dialog.getByRole("button", { name: "Close" }).first().click()
  await expect(dialog).toBeHidden()
})

test("Select these opens the bulk picker on exactly the section, and a bulk verdict applies", async ({
  page,
}) => {
  const phase = await waitForAttentionPhase(page, BULK_EMAILS[0])
  await waitForAttentionPhase(page, BULK_EMAILS[1])
  await page.goto(NEEDS_ATTENTION_URL)
  const section = attentionSection(page, phase)
  await expect(section.getByRole("row").filter({ hasText: "@" }).first()).toBeVisible()
  // The section renders only the rows near the viewport, so its full list comes from the API.
  const sectionEmails = (await attentionItems(page.request)).phases
    .filter((candidate) => candidate.phase === phase)
    .flatMap((candidate) => candidate.items.flatMap((item) => (item.email ? [item.email] : [])))
  expect(sectionEmails).toStrictEqual(expect.arrayContaining([...BULK_EMAILS]))

  await section.getByRole("link", { name: "Select these" }).click()
  await expect(page).toHaveURL(/bulk_needs_attention=true/)
  const picker = page.getByRole("grid", { name: "Pick registrations" })
  const pickerRows = picker.getByRole("row").filter({ hasText: "@" })
  await expect(pickerRows).toHaveCount(sectionEmails.length)
  expect((await rowEmails(pickerRows)).toSorted()).toStrictEqual(sectionEmails.toSorted())

  await page.goto(
    `${page.url().replace(/#.*$/, "")}&bulk_course_id=${LOOK_INTO_BULK_COURSE_ID}#bulk-changes`,
  )
  await expect(pickerRows).toHaveCount(BULK_EMAILS.length)
  await picker.getByRole("checkbox", { name: "Select every listed registration" }).check()
  await expect(page.getByText("2 registrations selected")).toBeVisible()
  await page.getByRole("button", { name: "Change the selected registrations" }).click()

  const dialog = page.getByRole("dialog", { name: "Change 2 selected registrations" })
  await Select.labelled(page, "What to do", dialog).chooseOption("Mark as not enrolled in Sisu")
  await dialog.getByRole("checkbox", { name: "Email the students" }).uncheck()
  await dialog.getByRole("button", { name: "Preview" }).click()
  await expect(dialog.getByText("Mark as not enrolled in Sisu: 2 registrations")).toBeVisible()
  await dialog.getByRole("button", { name: "Apply to 2 registrations" }).click()
  await expect(
    dialog.getByText("Done, Mark as not enrolled in Sisu: 2 registrations"),
  ).toBeVisible()

  const remaining = listedAttentionItems(await attentionItems(page.request)).filter((item) =>
    BULK_EMAILS.some((email) => item.email === email),
  )
  expect(remaining).toHaveLength(0)
})

test("Look into this: only adding a note skips the remaining questions", async ({ page }) => {
  const dialog = await openLookInto(page, OLD_ACCOUNT_WAITING)
  await dialog.getByRole("button", { name: "Only add a note" }).click()
  const steps = dialog.getByRole("list", { name: "Steps" })
  await expect(steps).toContainText("Skipped")
  await expect(dialog.getByText("What was found")).toBeHidden()

  await dialog.getByRole("button", { name: "Back" }).click()
  await expect(
    dialog.getByRole("grid", { name: "People on the CRS-LOOK-101 enrollment list" }),
  ).toBeVisible()
  await dialog.getByRole("button", { name: "Only add a note" }).click()

  const note = "Asked the student which account they use."
  await dialog.getByRole("textbox", { name: "Note" }).fill(note)
  await dialog.getByRole("button", { name: "Save a note" }).click()
  await expect(dialog).toBeHidden()
  await expect(page.getByText("Saved the note.")).toBeVisible()

  const item = listedAttentionItems(await attentionItems(page.request)).find(
    (candidate) => candidate.email === OLD_ACCOUNT_WAITING.email,
  )
  expect(item?.reasons).toContain("student_number_stuck")
})

const rowEmails = async (rows: Locator): Promise<string[]> =>
  (await rows.allInnerTexts()).map((text) => text.match(/[\w.+-]+@[\w.-]+/)?.[0] ?? text)
