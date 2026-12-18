/// <reference types="jest" />

import type {
  CourseModuleCompletion,
  CourseModuleInfo,
  StudentFacingCreditRegistrationStatus,
} from "@/generated/api/types.generated"

import {
  completedModuleCourseCodes,
  finalGrade,
  missingRegistrationReason,
  registeredCredits,
} from "../completions"
import { registrationStatusDate } from "../creditRegistrations"

type Module = Pick<
  CourseModuleInfo,
  "id" | "order_number" | "uh_course_code" | "ects_credits" | "credit_registration_route"
>
type Completion = Pick<CourseModuleCompletion, "course_module_id" | "passed" | "eligible_for_ects">

const courseModule = (id: string, overrides: Partial<Module> = {}): Module => ({
  id,
  order_number: 0,
  uh_course_code: `TKT-${id}`,
  ects_credits: 5,
  credit_registration_route: "platform",
  ...overrides,
})

const completion = (moduleId: string, overrides: Partial<Completion> = {}): Completion => ({
  course_module_id: moduleId,
  passed: true,
  eligible_for_ects: true,
  ...overrides,
})

const statuses = (entries: Record<string, StudentFacingCreditRegistrationStatus>) =>
  new Map(
    Object.entries(entries).map(([moduleId, status]) => [
      moduleId,
      { student_facing_status: status, credits: null },
    ]),
  )

describe("registeredCredits", () => {
  test("counts registered modules out of every module that can register", () => {
    const modules = [courseModule("a"), courseModule("b", { ects_credits: 2 })]
    const completions = [completion("a"), completion("b")]
    expect(
      registeredCredits(modules, completions, statuses({ a: "registered", b: "waiting_for_sisu" })),
    ).toEqual({ registered: 5, registrable: 7 })
  })

  test("counts a module held for review as registrable before anything is sent", () => {
    expect(registeredCredits([courseModule("a")], [completion("a")], new Map())).toEqual({
      registered: 0,
      registrable: 5,
    })
  })

  test("leaves out completions that are not eligible, not passed, or on modules that do not register", () => {
    const modules = [
      courseModule("ineligible"),
      courseModule("failed"),
      courseModule("external", { credit_registration_route: "external" }),
      courseModule("no-code", { uh_course_code: "  " }),
      courseModule("uncompleted"),
    ]
    const completions = [
      completion("ineligible", { eligible_for_ects: false }),
      completion("failed", { passed: false }),
      completion("external"),
      completion("no-code"),
    ]
    expect(registeredCredits(modules, completions, new Map())).toEqual({
      registered: 0,
      registrable: 0,
    })
  })

  test("keeps a registered module in the total even after it stops being registrable", () => {
    const modules = [courseModule("a", { uh_course_code: null })]
    expect(
      registeredCredits(
        modules,
        [completion("a", { eligible_for_ects: false })],
        statuses({ a: "registered" }),
      ),
    ).toEqual({ registered: 5, registrable: 5 })
  })

  test("counts the credits sent to Sisu for a registered module, even after the module changes", () => {
    const registered = new Map([
      ["a", { student_facing_status: "registered" as const, credits: 5 }],
      ["b", { student_facing_status: "registered" as const, credits: 3 }],
    ])
    expect(
      registeredCredits(
        [courseModule("a", { ects_credits: 10 }), courseModule("b", { ects_credits: null })],
        [completion("a"), completion("b")],
        registered,
      ),
    ).toEqual({ registered: 8, registrable: 8 })
  })

  test("skips modules without credits that are not registered", () => {
    expect(
      registeredCredits([courseModule("a", { ects_credits: null })], [completion("a")], new Map()),
    ).toEqual({ registered: 0, registrable: 0 })
  })

  test("does not count a registration that is not finished or was canceled", () => {
    const modules = [courseModule("a"), courseModule("b"), courseModule("c")]
    const completions = [completion("a"), completion("b"), completion("c")]
    expect(
      registeredCredits(
        modules,
        completions,
        statuses({ a: "waiting_for_sisu", b: "failed", c: "not_registering" }),
      ),
    ).toEqual({ registered: 0, registrable: 15 })
  })
})

describe("completedModuleCourseCodes", () => {
  test("lists passed modules' codes once each, in module order", () => {
    const modules = [
      courseModule("b", { order_number: 1 }),
      courseModule("a", { order_number: 0 }),
      courseModule("c", { order_number: 2 }),
      courseModule("d", { order_number: 3, uh_course_code: null }),
    ]
    const completions = [
      completion("b"),
      completion("a"),
      completion("a"),
      completion("c", { passed: false }),
      completion("d"),
    ]
    expect(completedModuleCourseCodes(modules, completions)).toEqual(["TKT-a", "TKT-b"])
  })
})

describe("finalGrade", () => {
  test("shows the grade when there is one, even on a failed completion", () => {
    expect(finalGrade({ grade: 4, passed: true })).toEqual({ kind: "grade", grade: 4 })
    expect(finalGrade({ grade: 0, passed: false })).toEqual({ kind: "grade", grade: 0 })
  })

  test("says pass or fail on an ungraded completion", () => {
    expect(finalGrade({ grade: null, passed: true })).toEqual({ kind: "pass" })
    expect(finalGrade({ grade: null, passed: false })).toEqual({ kind: "fail" })
  })
})

describe("missingRegistrationReason", () => {
  const eligible = { needs_to_be_reviewed: false, eligible_for_ects: true, passed: true }

  test("puts the review hold first", () => {
    expect(
      missingRegistrationReason({
        ...eligible,
        needs_to_be_reviewed: true,
        eligible_for_ects: false,
      }),
    ).toBe("awaiting_review")
  })

  test("calls a completion that cannot earn credits not eligible", () => {
    expect(missingRegistrationReason({ ...eligible, eligible_for_ects: false })).toBe(
      "not_eligible",
    )
    expect(missingRegistrationReason({ ...eligible, passed: false })).toBe("not_eligible")
  })

  test("gives no reason for an eligible completion", () => {
    expect(missingRegistrationReason(eligible)).toBeNull()
  })
})

describe("registrationStatusDate", () => {
  test("prefers the registration date to when the state was entered", () => {
    expect(
      registrationStatusDate({
        registered_at: "2026-11-14T10:00:00Z",
        state_entered_at: "2026-11-20T10:00:00Z",
      }),
    ).toBe("2026-11-14T10:00:00Z")
    expect(
      registrationStatusDate({ registered_at: null, state_entered_at: "2026-11-20T10:00:00Z" }),
    ).toBe("2026-11-20T10:00:00Z")
  })
})
