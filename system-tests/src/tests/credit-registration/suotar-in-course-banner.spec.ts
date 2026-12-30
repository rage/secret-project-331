import type { APIRequestContext, Page } from "@playwright/test"

import { selectCourseInstanceIfPrompted } from "@/utils/courseMaterialActions"
import {
  courseFrontPageUrl,
  CREDIT_REGISTRATIONS_API,
  CRS_101,
  CRS_101_ENROLMENT_LINK,
  getJson,
  type MyCreditRegistration,
  seededStudentStorageState,
  STUDENT_7,
  STUDENT_8,
  SUOTAR_COURSE_ID,
  SUOTAR_COURSE_SLUG,
  waitForRegistrationState,
} from "@/utils/creditRegistration"
import { activeStudyRightPeriod, upsertMockSuotarEnrolments } from "@/utils/mockSuotar"
import { expect, testThatCanFail as test } from "@/utils/nonBlockingTest"
import { waitForSuccessNotification } from "@/utils/notificationUtils"
import {
  expireEnrolmentRecheckAllowance,
  runEnrolmentCheckNow,
  runMaterializeTick,
  runResolveEnrolmentsTick,
  setTestExclusiveHold,
} from "@/utils/suotarControl"

/**
 * Owns `student7` and `student8` on `credit-registration-via-suotar`, and reads its seeded chapter
 * page.
 *
 * The banner's substance — a working enrolment link and a check-again action on a missing enrolment
 * — is asserted on the status page in suotar-enrolment-problems.spec.ts. What is only testable here
 * is where it appears, that it does not block reading, and that its visibility follows the ledger
 * state rather than the browser.
 */
const STUCK_EMAIL = STUDENT_7.email
const REENROLS_EMAIL = STUDENT_8.email
const REENROLS_STUDENT_NUMBER = STUDENT_8.studentNumber

const CHAPTER_PAGE_URL = `${courseFrontPageUrl(SUOTAR_COURSE_SLUG)}/chapter-1/page-1`
const CHAPTER_FRONT_PAGE_URL = `${courseFrontPageUrl(SUOTAR_COURSE_SLUG)}/chapter-1`
const MATERIAL_TEXT = "Completing this module registers credits into Sisu."

/** Covers the whole per-test timeout, so the live worker never touches this spec's rows. */
const HOLD_SECS = 120

const banner = (page: Page) => page.getByTestId("credit-registration-enrolment-banner")

/** Drives the student's seeded completion to the state the banner exists for. */
const parkOnMissingEnrolment = async (
  page: Page,
  adminApi: APIRequestContext,
  userEmail: string,
) => {
  const scope = { userEmail, courseSlug: SUOTAR_COURSE_SLUG }
  // Check requests make a check due at once, and the live worker could take it before this spec's
  // own tick.
  await setTestExclusiveHold(page.request, userEmail, HOLD_SECS, SUOTAR_COURSE_ID)
  await runMaterializeTick(page.request, scope)
  await runEnrolmentCheckNow(page.request, scope)
  return await waitForRegistrationState(page.request, adminApi, SUOTAR_COURSE_SLUG, [
    "no_usable_enrolment",
  ])
}

const bannersDue = (request: APIRequestContext, courseId: string) =>
  getJson<MyCreditRegistration[]>(
    request,
    `${CREDIT_REGISTRATIONS_API}/my/enrolment-banners/by-course/${courseId}`,
  )

test.describe("A student the University has no enrolment for", () => {
  test.use({ storageState: seededStudentStorageState(STUCK_EMAIL) })

  test("The banner renders above readable content and does not block reading the page", async ({
    page,
    adminApi,
  }) => {
    const parked = await parkOnMissingEnrolment(page, adminApi, STUCK_EMAIL)
    // The park itself was a check, and the button stays hidden for half an hour after one.
    await expireEnrolmentRecheckAllowance(page.request, parked.id)

    await page.goto(CHAPTER_PAGE_URL)
    await selectCourseInstanceIfPrompted(page)

    const notice = banner(page)
    await expect(notice).toBeVisible()
    await expect(notice.getByText("Enrolment needed")).toBeVisible()
    await expect(
      notice.getByRole("link", { name: "Enrol at the Open University" }),
    ).toHaveAttribute("href", CRS_101_ENROLMENT_LINK)
    await expect(notice.getByRole("button", { name: "I have enrolled" })).toBeVisible()

    await test.step("It is a banner, not a dialog", async () => {
      await expect(page.getByRole("dialog")).toHaveCount(0)
      // Clicking the material checks actionability, so an overlay covering it fails here.
      await page.getByText(MATERIAL_TEXT).click()
      await expect(page.getByText(MATERIAL_TEXT)).toBeVisible()
      await expect(notice).toBeVisible()
    })
  })

  test("Dismissal hides it, and a recheck that still finds nothing keeps it hidden", async ({
    page,
    adminApi,
  }) => {
    const scope = { userEmail: STUCK_EMAIL, courseSlug: SUOTAR_COURSE_SLUG }
    const parked = await parkOnMissingEnrolment(page, adminApi, STUCK_EMAIL)

    await page.goto(CHAPTER_PAGE_URL)
    await selectCourseInstanceIfPrompted(page)
    await banner(page).getByRole("button", { name: "Dismiss" }).click()
    await expect(banner(page)).toHaveCount(0)

    await test.step("The dismissal is server state, not sessionStorage", async () => {
      await page.goto(CHAPTER_FRONT_PAGE_URL)
      await expect(banner(page)).toHaveCount(0)
      await page.reload()
      await expect(banner(page)).toHaveCount(0)
    })

    await test.step("A recheck that finds nothing does not bring it back", async () => {
      await expireEnrolmentRecheckAllowance(page.request, parked.id)
      const recheck = await page.request.post(
        `${CREDIT_REGISTRATIONS_API}/my/${parked.id}/recheck-enrolment`,
      )
      expect(recheck.ok()).toBe(true)
      await runResolveEnrolmentsTick(page.request, scope)
      // Every check of a waiting row passes back through the same state, so only starting to wait
      // anew may clear a dismissal.
      await waitForRegistrationState(page.request, adminApi, SUOTAR_COURSE_SLUG, [
        "no_usable_enrolment",
      ])
      expect(await bannersDue(page.request, parked.course_id)).toHaveLength(0)

      await page.reload()
      await expect(banner(page)).toHaveCount(0)
    })
  })
})

test.describe("A student who enrols after being told to", () => {
  test.use({ storageState: seededStudentStorageState(REENROLS_EMAIL) })

  test("It survives navigation and reload, and disappears once the student re-enrols", async ({
    page,
    adminApi,
  }) => {
    const scope = { userEmail: REENROLS_EMAIL, courseSlug: SUOTAR_COURSE_SLUG }
    const parked = await parkOnMissingEnrolment(page, adminApi, REENROLS_EMAIL)
    // The park itself was a check, so the button would otherwise wait out the half hour.
    await expireEnrolmentRecheckAllowance(page.request, parked.id)

    await page.goto(CHAPTER_PAGE_URL)
    await selectCourseInstanceIfPrompted(page)
    await expect(banner(page)).toBeVisible()

    await test.step("It survives navigation and a reload", async () => {
      await page.goto(CHAPTER_FRONT_PAGE_URL)
      await expect(banner(page)).toBeVisible()
      await page.reload()
      await expect(banner(page)).toBeVisible()
    })

    await test.step("It goes away on its own once the enrolment appears", async () => {
      await upsertMockSuotarEnrolments(page.request, [
        {
          studentNumber: REENROLS_STUDENT_NUMBER,
          courseCode: CRS_101,
          kind: "degree",
          state: "ENROLLED",
          studyRightValidityPeriod: activeStudyRightPeriod(),
        },
      ])
      await waitForSuccessNotification(
        page,
        async () => {
          await banner(page).getByRole("button", { name: "I have enrolled" }).click()
        },
        "Success",
      )
      await runResolveEnrolmentsTick(page.request, scope)
      await waitForRegistrationState(page.request, adminApi, SUOTAR_COURSE_SLUG, [
        "checking_enrolment",
        "submitting",
        "awaiting_verification",
        "registered",
        "duplicate",
      ])

      // Gone without a dismissal: the ledger state is the whole visibility predicate.
      await page.reload()
      await expect(banner(page)).toHaveCount(0)
    })
  })
})
