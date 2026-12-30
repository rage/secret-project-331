import type { CreditRegistrationTFunction } from "../constants"
import {
  sisuCheckName,
  sisuSetupState,
  sisuSubjectLabel,
  sisuValidityLabel,
} from "../sisu/sisuCopy"
import { courseSisuSetupHref, sisuCourseUnitStaffUrl } from "../sisu/sisuUrls"

// Renders each key with its interpolations appended, so the values that reach the text are visible.
const t = ((key: string, params?: Record<string, unknown>) =>
  Object.entries(params ?? {}).reduce(
    (text, [name, value]) => `${text} ${name}=${String(value)}`,
    key,
  )) as unknown as CreditRegistrationTFunction

describe("sisuValidityLabel", () => {
  test("shows the last valid day of Kori's exclusive end date", () => {
    expect(sisuValidityLabel(t, { start_date: "2022-08-01", end_date: "2025-08-01" })).toBe(
      "credit-registration-sisu-valid-range start=2022-08-01 end=2025-07-31",
    )
  })

  test("reads an open end as valid from the start", () => {
    expect(sisuValidityLabel(t, { start_date: "2025-08-01" })).toBe(
      "credit-registration-sisu-valid-from start=2025-08-01",
    )
  })
})

describe("sisuSetupState", () => {
  test("keeps a failed check failed even with problems from the last good one", () => {
    expect(sisuSetupState("could_not_check", 2)).toEqual({ kind: "could_not_check" })
    expect(sisuSetupState("checked", 2)).toEqual({ kind: "problems", count: 2 })
    expect(sisuSetupState(null, 0)).toEqual({ kind: "not_checked" })
  })
})

describe("sisuSubjectLabel", () => {
  test("names a completion method by its local id", () => {
    expect(
      sisuSubjectLabel(t, { subjectKind: "completion_method", subjectId: "otm-1#hy-CM-ou" }),
    ).toEqual({ kind: "credit-registration-sisu-subject-completion-method", name: "hy-CM-ou" })
  })
})

describe("sisuCheckName", () => {
  test("falls back to the id for a check newer than this build", () => {
    expect(sisuCheckName(t, "some_future_check")).toBe("some_future_check")
  })
})

describe("Sisu links", () => {
  test("leaves out the staff link without a curriculum period", () => {
    expect(sisuCourseUnitStaffUrl("otm-1", null)).toBeNull()
    expect(sisuCourseUnitStaffUrl("otm-1", "hy-lv-76")).toBe(
      "https://sisu.helsinki.fi/staff/studies/staff/hy-lv-76/courseunit/otm-1/completionmethods",
    )
  })

  test("points a check's link at its row on the course page", () => {
    expect(courseSisuSetupHref("c1", "MOCK101", "no_live_realisation")).toMatch(
      /#sisu-MOCK101-no_live_realisation$/,
    )
  })

  test("links a code written in any case to the card stored under its match key", () => {
    expect(courseSisuSetupHref("c1", " mock101 ")).toMatch(/#sisu-MOCK101$/)
    expect(courseSisuSetupHref("c1", "mock101", "no_live_realisation")).toMatch(
      /#sisu-MOCK101-no_live_realisation$/,
    )
  })
})
