import accessibilityCheck from "@/utils/accessibilityCheck"
import {
  CREDIT_REGISTRATIONS_API,
  MAIN_FRONTEND_API,
  linkStudentNumberUrl,
  seededStudentStorageState,
} from "@/utils/creditRegistration"
import { expect, testThatCanFail as test } from "@/utils/nonBlockingTest"

/**
 * Owns student numbers `0900020xx` and the four fixed tokens the seed writes rather than mails.
 *
 * Serial and order-dependent: the first test links `090002018` to the claiming account, which is
 * what makes the conflict case below a conflict.
 * `retries: 0` follows: a retry replays the group from that first test, whose token is single-use and
 * by then spent, so retrying only turns one failure into three.
 */
const CLAIMER_EMAIL = "credit-registration-link-claimer@example.com"

test.use({ storageState: seededStudentStorageState(CLAIMER_EMAIL) })

const repeated = (uuid: string) => uuid.repeat(4)
const TOKEN_VALID = repeated("11111111-1111-1111-1111-111111111111")
const TOKEN_EXPIRED = repeated("22222222-2222-2222-2222-222222222222")
const TOKEN_ALREADY_USED = repeated("33333333-3333-3333-3333-333333333333")
const TOKEN_CONFLICT = repeated("44444444-4444-4444-4444-444444444444")

const EXPIRED_COPY = "This link has expired."
const ALREADY_USED_COPY = "This link has already been used."
const CONFLICT_COPY = "This student number is already linked to another account."

test.describe.configure({ mode: "serial", retries: 0 })

test("A preview consumes nothing, and confirming links the number to the logged-in account", async ({
  page,
}) => {
  await page.goto(linkStudentNumberUrl(TOKEN_VALID))

  const confirm = page.getByTestId("link-student-number-confirm-button")
  await expect(confirm).toBeVisible()
  // The token carries no account, so this display is all that stands between a forwarded email and
  // the wrong account.
  await expect(page.getByText("090002018")).toBeVisible()
  // Twice: the account is "Zzyzx Claimer", so the name update line repeats Sisu's name.
  await expect(page.getByText("Zzyzx Linkvalid", { exact: true }).first()).toBeVisible()
  await expect(page.getByText(CLAIMER_EMAIL)).toBeVisible()
  await accessibilityCheck(page, "Student number linking confirmation")

  // A mail scanner following the link must not spend the token, so only the POST may claim it.
  await page.reload()
  await expect(page.getByTestId("link-student-number-confirm-button")).toBeVisible()

  await page.getByTestId("link-student-number-confirm-button").click()
  await expect(page.getByText("Student number linked")).toBeVisible()

  const response = await page.request.get(`${CREDIT_REGISTRATIONS_API}/my/student-number`)
  await expect(response).toBeOK()
  const link = await response.json()
  expect(link).toMatchObject({
    student_number: "090002018",
    verified_via: "emailed_link",
  })
  expect(link).not.toHaveProperty("first_names")
  expect(link).not.toHaveProperty("last_name")

  const details = await page.request.get(`${MAIN_FRONTEND_API}/user-details/user-details-for-user`)
  await expect(details).toBeOK()
  expect(await details.json()).toMatchObject({ first_name: "Zzyzx", last_name: "Linkvalid" })
})

test("An expired link and an already-used link say different things", async ({ page }) => {
  await page.goto(linkStudentNumberUrl(TOKEN_EXPIRED))
  await expect(page.getByText(EXPIRED_COPY)).toBeVisible()
  await expect(page.getByTestId("link-student-number-confirm-button")).toHaveCount(0)

  await page.goto(linkStudentNumberUrl(TOKEN_ALREADY_USED))
  await expect(page.getByText(ALREADY_USED_COPY)).toBeVisible()
  await expect(page.getByText(EXPIRED_COPY)).toHaveCount(0)
})

test("A number already live on another account is refused, and the token survives", async ({
  page,
}) => {
  await page.goto(linkStudentNumberUrl(TOKEN_CONFLICT))
  await expect(page.getByText(CONFLICT_COPY)).toBeVisible()
  await expect(page.getByTestId("link-student-number-confirm-button")).toHaveCount(0)

  // Retry-able once support has unlinked the other account, so the refusal must not have spent it.
  const preview = await page.request.post(
    `${CREDIT_REGISTRATIONS_API}/student-number-verifications/preview`,
    { data: { token: TOKEN_CONFLICT } },
  )
  await expect(preview).toBeOK()
  expect(await preview.json()).toMatchObject({
    already_used: false,
    conflicts_with_other_account: true,
  })
})
