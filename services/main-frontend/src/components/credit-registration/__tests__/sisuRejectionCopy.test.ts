import type { CreditRegistrationTFunction } from "../constants"
import { registrationErrorTeacherHelp } from "../creditRegistrationCopy"
import type { SisuRejectionReasonKeys } from "../sisuRejectionCopy"
import { sisuRejectionSentences } from "../sisuRejectionCopy"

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

describe("sisuRejectionSentences", () => {
  test("says a sentence several reasons share only once", () => {
    const wordings: Record<string, string> = {
      "approver-key": "No approver. Ask Suotar.",
      "person-key": "Unknown person. Ask Suotar.",
    }
    const translate = ((key: string) =>
      wordings[key] ?? key) as unknown as CreditRegistrationTFunction
    const keys = {
      approver_required: "approver-key",
      person_not_found: "person-key",
    } as Partial<SisuRejectionReasonKeys> as SisuRejectionReasonKeys
    expect(
      sisuRejectionSentences(translate, keys, "unrecognized", [
        { kind: "approver_required" },
        { kind: "person_not_found" },
      ]),
    ).toBe("No approver. Ask Suotar. Unknown person.")
  })

  test("quotes each of Sisu's own messages whole, even when they share a sentence", () => {
    const translate = ((_key: string, params?: { text: string }) =>
      `In Sisu's words: “${params?.text}”`) as unknown as CreditRegistrationTFunction
    expect(
      sisuRejectionSentences(translate, {} as SisuRejectionReasonKeys, "unrecognized", [
        { kind: "unrecognized", text: "First failure. Retry." },
        { kind: "unrecognized", text: "Second failure. Retry." },
      ]),
    ).toBe("In Sisu's words: “First failure. Retry.” In Sisu's words: “Second failure. Retry.”")
  })
})
