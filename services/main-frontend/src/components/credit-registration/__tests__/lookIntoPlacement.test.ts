import type { CreditRegistrationAttentionItem } from "@/generated/api/types.generated"

import { lookIntoPlacement } from "../admin/lookIntoPlacement"

type PlacementRow = Parameters<typeof lookIntoPlacement>[0]

const PRESSED_AT = "2026-12-01T10:00:00Z"

const row = (
  reasons: CreditRegistrationAttentionItem["reasons"],
  overrides: Partial<PlacementRow> = {},
): PlacementRow => ({
  reasons,
  state: "failed_permanent",
  pressed_at: null,
  has_linked_number_and_enrolment: false,
  subject_withdrawal: null,
  ...overrides,
})

describe("lookIntoPlacement", () => {
  test("a row stuck on a student number leads with it, pressed or not", () => {
    expect(lookIntoPlacement(row(["student_number_stuck"]))).toBe("lead")
    expect(lookIntoPlacement(row(["student_number_stuck"], { pressed_at: PRESSED_AT }))).toBe(
      "lead",
    )
  })

  test("a row whose completion is withdrawn leads with it", () => {
    expect(
      lookIntoPlacement(
        row(["retry_window_expired"], {
          subject_withdrawal: { reason: "registered_equivalent" },
        }),
      ),
    ).toBe("lead")
    expect(
      lookIntoPlacement(
        row(["partly_registered_overdue"], {
          state: "partially_registered",
          subject_withdrawal: { reason: "registered_equivalent" },
        }),
      ),
    ).toBeNull()
  })

  test("a pressed row with no usable enrollment or no linked number has it in More", () => {
    expect(lookIntoPlacement(row(["permanent_error"], { pressed_at: PRESSED_AT }))).toBe("menu")
  })

  test("a pressed row with a linked number and a usable enrollment does not offer it", () => {
    expect(
      lookIntoPlacement(
        row(["permanent_error"], {
          pressed_at: PRESSED_AT,
          has_linked_number_and_enrolment: true,
        }),
      ),
    ).toBeNull()
  })

  test("a row nobody pressed on, and not stuck on a number, does not offer it", () => {
    expect(lookIntoPlacement(row(["retry_window_expired"]))).toBeNull()
  })

  test("rows with the same reason lead alike whether or not the student pressed", () => {
    const pressed = lookIntoPlacement(row(["permanent_error"], { pressed_at: PRESSED_AT }))
    const unpressed = lookIntoPlacement(row(["permanent_error"]))
    expect(pressed).not.toBe("lead")
    expect(unpressed).not.toBe("lead")
  })
})
