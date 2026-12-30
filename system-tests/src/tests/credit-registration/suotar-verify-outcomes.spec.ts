import {
  countMockCallsForStudent,
  CREDIT_REGISTRATION_STUDENT_1,
  CREDIT_REGISTRATION_STUDENT_2,
  CRS_B_101,
  myRegistrationOnCourse,
  seededStudentStorageState,
  STUDENT_6,
  SUOTAR_B_COURSE_ID,
  SUOTAR_B_COURSE_SLUG,
  waitForRegistrationState,
} from "@/utils/creditRegistration"
import {
  adminRegistrationDetails,
  adminRegistrationTransitionUrl,
  makeRegistrationDueNow,
} from "@/utils/creditRegistrationAdmin"
import { transitionMockSuotarSubmissionsFor } from "@/utils/mockSuotar"
import { expect, testThatCanFail as test } from "@/utils/nonBlockingTest"
import {
  runPhasesUpToSubmission,
  runVerifyPollTick,
  setTestExclusiveHold,
} from "@/utils/suotarControl"

/**
 * Needs the single-phase `verify` tick so verification runs twice without re-running the import.
 * Owns `student6`, `credit-registration-student-1` and `-2` on `via-suotar-b`.
 */
const POLLING_EMAIL = STUDENT_6.email
const POLLING_STUDENT_NUMBER = STUDENT_6.studentNumber
const MISREGISTERED_EMAIL = CREDIT_REGISTRATION_STUDENT_1.email
const MISREGISTERED_STUDENT_NUMBER = CREDIT_REGISTRATION_STUDENT_1.studentNumber
const NOT_REGISTERED_EMAIL = CREDIT_REGISTRATION_STUDENT_2.email
const NOT_REGISTERED_STUDENT_NUMBER = CREDIT_REGISTRATION_STUDENT_2.studentNumber
/**
 * Covers the whole per-test timeout: a verify poll the live worker claims first leaves this spec's
 * own tick nothing to do, and its assertions on what that tick did fail.
 */
const HOLD_SECS = 120

test.describe("A submission the study registry has not answered yet", () => {
  test.use({ storageState: seededStudentStorageState(POLLING_EMAIL) })

  test("Polling stays in waiting until Sisu confirms, then flips to registered", async ({
    page,
    adminApi,
  }) => {
    const scope = { userEmail: POLLING_EMAIL, courseSlug: SUOTAR_B_COURSE_SLUG }
    await setTestExclusiveHold(page.request, POLLING_EMAIL, HOLD_SECS, SUOTAR_B_COURSE_ID)
    await runPhasesUpToSubmission(page.request, scope)
    const submitted = await waitForRegistrationState(page.request, adminApi, SUOTAR_B_COURSE_SLUG, [
      "awaiting_verification",
    ])

    await makeRegistrationDueNow(adminApi, submitted.id)
    await runVerifyPollTick(page.request, scope)

    await test.step("A pending submission is polled before its retryAfter but not resubmitted", async () => {
      const { registration } = await adminRegistrationDetails(adminApi, submitted.id)
      // The mock answers `submissionPending` with a `retryAfter` a day out, like Suotar does; the
      // next poll follows the verify schedule instead of waiting that out.
      expect(registration.resubmit_not_before).not.toBeNull()
      expect(new Date(registration.next_attempt_at).getTime()).toBeLessThan(
        new Date(registration.resubmit_not_before ?? 0).getTime(),
      )
      expect(registration.hand_actions.resubmission).toMatchObject({
        kind: "refused",
        refusal: "already_submitted",
      })
    })

    await makeRegistrationDueNow(adminApi, submitted.id)
    await runVerifyPollTick(page.request, scope)
    // Only a control transition moves a mock submission, so no worker or spec could have moved this.
    expect((await myRegistrationOnCourse(page.request, adminApi, SUOTAR_B_COURSE_SLUG)).state).toBe(
      "awaiting_verification",
    )

    await test.step("Only the assessment item attainment is not yet a registration", async () => {
      await transitionMockSuotarSubmissionsFor(
        page.request,
        POLLING_STUDENT_NUMBER,
        "partiallyRegistered",
        CRS_B_101,
      )
      const pollsBefore = await countMockCallsForStudent(
        page.request,
        POLLING_STUDENT_NUMBER,
        CRS_B_101,
        "verify_attainments",
      )
      await makeRegistrationDueNow(adminApi, submitted.id)
      await runVerifyPollTick(page.request, scope)
      expect(
        await countMockCallsForStudent(
          page.request,
          POLLING_STUDENT_NUMBER,
          CRS_B_101,
          "verify_attainments",
        ),
      ).toBeGreaterThan(pollsBefore)
      expect(
        (await myRegistrationOnCourse(page.request, adminApi, SUOTAR_B_COURSE_SLUG)).state,
      ).toBe("partially_registered")
    })

    await transitionMockSuotarSubmissionsFor(
      page.request,
      POLLING_STUDENT_NUMBER,
      "registered",
      CRS_B_101,
    )
    await makeRegistrationDueNow(adminApi, submitted.id)
    await runVerifyPollTick(page.request, scope)
    const registered = await waitForRegistrationState(
      page.request,
      adminApi,
      SUOTAR_B_COURSE_SLUG,
      ["registered"],
    )
    expect(registered.student_facing_status).toBe("registered")
  })
})

test.describe("A submission the study registry reversed after accepting it", () => {
  test.use({ storageState: seededStudentStorageState(MISREGISTERED_EMAIL) })

  test("A reversal in Sisu is its own failure, not a silent return to waiting", async ({
    page,
    adminApi,
  }) => {
    const scope = { userEmail: MISREGISTERED_EMAIL, courseSlug: SUOTAR_B_COURSE_SLUG }
    await setTestExclusiveHold(page.request, MISREGISTERED_EMAIL, HOLD_SECS, SUOTAR_B_COURSE_ID)
    await runPhasesUpToSubmission(page.request, scope)
    const submitted = await waitForRegistrationState(page.request, adminApi, SUOTAR_B_COURSE_SLUG, [
      "awaiting_verification",
    ])

    await transitionMockSuotarSubmissionsFor(
      page.request,
      MISREGISTERED_STUDENT_NUMBER,
      "misregistered",
      CRS_B_101,
    )
    await makeRegistrationDueNow(adminApi, submitted.id)
    await runVerifyPollTick(page.request, scope)
    const reversed = await waitForRegistrationState(page.request, adminApi, SUOTAR_B_COURSE_SLUG, [
      "misregistered",
    ])
    expect(reversed.student_facing_status).toBe("failed")
    expect(reversed.error_code).toBe("misregistered")

    await test.step("A reversed row is not polled again", async () => {
      const before = await countMockCallsForStudent(
        page.request,
        MISREGISTERED_STUDENT_NUMBER,
        CRS_B_101,
        "verify_attainments",
      )
      const checkNow = await adminApi.post(adminRegistrationTransitionUrl(submitted.id), {
        data: {
          action: { kind: "check_now" },
          reason: "System test: a reversed row has no check.",
        },
      })
      expect(await checkNow.json()).toMatchObject({
        outcome: "refused",
        refusal: "nothing_to_check",
      })
      await runVerifyPollTick(page.request, scope)
      await runVerifyPollTick(page.request, scope)
      // Only a human moves a row the study registry reversed, so a poller that keeps
      // asking fails silently.
      expect(
        await countMockCallsForStudent(
          page.request,
          MISREGISTERED_STUDENT_NUMBER,
          CRS_B_101,
          "verify_attainments",
        ),
      ).toBe(before)
    })

    const move = async (toState: "cancelled" | "ready_to_submit") => {
      const response = await adminApi.post(adminRegistrationTransitionUrl(submitted.id), {
        data: {
          action: { kind: "state_move", to_state: toState },
          reason: "System test: resend a row by way of cancelled.",
        },
      })
      await expect(response).toBeOK()
      return response.json()
    }

    await test.step("Cancelling a sent row does not open a way to send it again", async () => {
      expect(await move("cancelled")).toMatchObject({ refusal: null, state: "cancelled" })
      expect(await move("ready_to_submit")).toMatchObject({
        refusal: "already_submitted",
        state: "cancelled",
      })
    })
  })
})

test.describe("A submission the study registry lost", () => {
  test.use({ storageState: seededStudentStorageState(NOT_REGISTERED_EMAIL) })

  test("A lost submission is retried and sent a second time", async ({ page, adminApi }) => {
    const scope = { userEmail: NOT_REGISTERED_EMAIL, courseSlug: SUOTAR_B_COURSE_SLUG }
    await setTestExclusiveHold(page.request, NOT_REGISTERED_EMAIL, HOLD_SECS, SUOTAR_B_COURSE_ID)
    await runPhasesUpToSubmission(page.request, scope)
    const submitted = await waitForRegistrationState(page.request, adminApi, SUOTAR_B_COURSE_SLUG, [
      "awaiting_verification",
    ])
    expect(
      await countMockCallsForStudent(
        page.request,
        NOT_REGISTERED_STUDENT_NUMBER,
        CRS_B_101,
        "import_attainments",
      ),
    ).toBe(1)

    await transitionMockSuotarSubmissionsFor(
      page.request,
      NOT_REGISTERED_STUDENT_NUMBER,
      "notRegistered",
      CRS_B_101,
    )
    await makeRegistrationDueNow(adminApi, submitted.id)
    await runVerifyPollTick(page.request, scope)
    const lost = await waitForRegistrationState(page.request, adminApi, SUOTAR_B_COURSE_SLUG, [
      "failed_retryable",
    ])
    expect(lost.error_code).toBe("not_registered")

    await test.step("The next pass imports it again", async () => {
      await makeRegistrationDueNow(adminApi, lost.id)
      await runPhasesUpToSubmission(page.request, scope)
      await waitForRegistrationState(page.request, adminApi, SUOTAR_B_COURSE_SLUG, [
        "awaiting_verification",
      ])
      expect(
        await countMockCallsForStudent(
          page.request,
          NOT_REGISTERED_STUDENT_NUMBER,
          CRS_B_101,
          "import_attainments",
        ),
      ).toBe(2)
    })
  })
})
