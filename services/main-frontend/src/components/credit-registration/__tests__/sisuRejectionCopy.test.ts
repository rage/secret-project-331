import type { CreditRegistrationTFunction } from "../constants"
import { registrationErrorTeacherHelp } from "../creditRegistrationCopy"

// Renders each key with its interpolations appended, so the values that reach the text are visible.
const t = ((key: string, params?: Record<string, unknown>) =>
  Object.entries(params ?? {}).reduce(
    (text, [name, value]) => `${text} ${name}=${String(value)}`,
    key,
  )) as unknown as CreditRegistrationTFunction

describe("registrationErrorTeacherHelp", () => {
  test("lists what Sisu objected to, in Sisu's words where we have none", () => {
    const help = registrationErrorTeacherHelp(t, "sisu_validation_failed", false, [
      { kind: "study_right_required" },
      { kind: "unrecognized", text: "{fi.helsinki.otm.ori.validation.SomethingNew}" },
    ])
    expect(help).toBe(
      "credit-registration-teacher-error-sisu-validation-failed-with-reasons reasons=" +
        "credit-registration-teacher-sisu-rejection-study-right-required " +
        "credit-registration-teacher-sisu-rejection-unrecognized text={fi.helsinki.otm.ori.validation.SomethingNew}",
    )
  })

  test("keeps the reasonless sentence when Sisu named nothing", () => {
    expect(registrationErrorTeacherHelp(t, "sisu_validation_failed", false, [])).toBe(
      "credit-registration-teacher-error-sisu-validation-failed",
    )
  })
})
