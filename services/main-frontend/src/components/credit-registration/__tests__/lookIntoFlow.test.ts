import type {
  AdminAccountSearchResult,
  AdminLinkingCandidate,
  AdminSamePersonCheck,
} from "@/generated/api/types.generated"

import type { LookIntoAnswers, SummaryFields } from "../admin/lookIntoFlow"
import {
  actionBlocker,
  candidatePick,
  canPreview,
  lookIntoOutcome,
  nextBlocker,
  nextStep,
  NOBODY,
  previewKeyOf,
  offeredSummaryKind,
  previousStep,
  isCancelKind,
  isSkippedForNoteOnly,
  STEP,
  stepAnswer,
  stepStates,
  summaryKind,
} from "../admin/lookIntoFlow"

const candidate = (overrides: Partial<AdminLinkingCandidate> = {}): AdminLinkingCandidate => ({
  student_number: "014752360",
  sisu_person_id: "hy-hlo-1",
  first_names: "Maija",
  last_name: "Meikäläinen",
  email: "maija@example.com",
  enrolled_before_account_linking: false,
  linking_emails_for_course: 0,
  can_send_linking_email: true,
  manual_sends: [],
  similarities: ["email"],
  linked_account: null,
  ...overrides,
})

const OTHER_ACCOUNT = {
  user_id: "old",
  email: "mmeikalainen@example.com",
  first_name: "Maija",
  last_name: "Meikäläinen",
  is_this_account: false,
  created_at: "2023-09-04T10:00:00Z",
}

const searchResult: AdminAccountSearchResult = {
  account: OTHER_ACCOUNT,
  student_number: "014752360",
}

const check = (overrides: Partial<AdminSamePersonCheck> = {}): AdminSamePersonCheck => ({
  student_number: "014752360",
  confidence: "confirmed",
  reason: "primary_sisu_address_is_this_accounts",
  holder: {
    account: OTHER_ACCOUNT,
    linked_at: "2023-09-05T10:00:00Z",
    verified_via: "study_registry",
  },
  other_account_has_completion: false,
  other_account_holds_credit_as_good: false,
  study_registry_unavailable: false,
  sisu_person: {
    sisu_person_id: "hy-hlo-1",
    first_names: "Maija",
    last_name: "Meikäläinen",
    is_on_enrollment_list: true,
    primary_email: "maija@example.com",
  },
  this_account: {
    ...OTHER_ACCOUNT,
    user_id: "new",
    email: "maija@example.com",
    is_this_account: true,
  },
  ...overrides,
})

const answers = (overrides: Partial<LookIntoAnswers> = {}): LookIntoAnswers => ({
  person: null,
  typedNumber: "",
  typedLookup: null,
  enrollment: null,
  account: null,
  isJudgedSamePerson: false,
  isSubjectWithdrawn: false,
  noteOnlyFrom: null,
  ...overrides,
})

const notEnrolled = (message: string | null) =>
  ({ kind: "not_enrolled", email_student: true, message }) as const

const FIELDS: SummaryFields = {
  linkingAction: "send_linking_email",
  emailStudent: true,
  message: "",
  wrongCourse: "",
  reason: "",
}

const linkedElsewhere = candidate({
  linked_account: { user_id: "old", email: OTHER_ACCOUNT.email, is_this_account: false },
})

describe("which steps the answers need", () => {
  test("someone on the list whose number is free goes straight to the summary", () => {
    const found = answers({ person: candidatePick(candidate()) })
    expect(nextStep(found, STEP.findPerson)).toBe(STEP.summary)
    expect(stepStates(found, STEP.summary).map(({ state }) => state)).toEqual([
      "done",
      "skipped",
      "skipped",
      "current",
    ])
    expect(previousStep(found, STEP.summary)).toBe(STEP.findPerson)
  })

  test("someone on the list whose number another account holds is checked in step 3", () => {
    const found = answers({ person: candidatePick(linkedElsewhere) })
    expect(nextStep(found, STEP.findPerson)).toBe(STEP.checkAccount)
    expect(stepStates(found, STEP.checkAccount).map(({ state }) => state)).toEqual([
      "done",
      "skipped",
      "current",
      "upcoming",
    ])
    expect(previousStep(found, STEP.checkAccount)).toBe(STEP.findPerson)
  })

  test("nobody on the list leads to the enrollment check", () => {
    expect(nextStep(answers({ person: NOBODY }), STEP.findPerson)).toBe(STEP.checkEnrollment)
  })

  test.each(["not_enrolled", "wrong_course", "handled_another_way", "unsure"] as const)(
    "%s skips the account search",
    (enrollment) => {
      const settled = answers({ person: NOBODY, enrollment })
      expect(nextStep(settled, STEP.checkEnrollment)).toBe(STEP.summary)
      expect(stepStates(settled, STEP.summary).map(({ state }) => state)).toEqual([
        "done",
        "done",
        "skipped",
        "current",
      ])
    },
  )

  test("enrolled without a number looks for another account", () => {
    const enrolled = answers({ person: NOBODY, enrollment: "enrolled" })
    expect(nextStep(enrolled, STEP.checkEnrollment)).toBe(STEP.checkAccount)
    expect(previousStep(enrolled, STEP.summary)).toBe(STEP.checkAccount)
  })

  test("a typed number Sisu knows and nobody holds skips straight to the summary", () => {
    const typed = answers({
      person: NOBODY,
      enrollment: "enrolled",
      typedNumber: "014752360",
      typedLookup: check({ holder: null, confidence: null, reason: null }),
    })
    expect(nextStep(typed, STEP.checkEnrollment)).toBe(STEP.summary)
    expect(summaryKind(typed)).toBe("send_linking_email")
  })

  test("a typed number another account holds still goes through step 3", () => {
    const typed = answers({
      person: NOBODY,
      enrollment: "enrolled",
      typedNumber: "014752360",
      typedLookup: check(),
    })
    expect(nextStep(typed, STEP.checkEnrollment)).toBe(STEP.checkAccount)
  })
})

describe("step answers", () => {
  test("say what each passed step settled", () => {
    const settled = answers({
      person: NOBODY,
      enrollment: "enrolled",
      account: {
        kind: "account",
        account: searchResult,
        check: check({ confidence: "staff_judgment" }),
      },
    })
    expect(stepAnswer(settled, STEP.findPerson)).toBe("not_on_the_list")
    expect(stepAnswer(settled, STEP.checkEnrollment)).toBe("enrolled")
    expect(stepAnswer(settled, STEP.checkAccount)).toBe("staff_judgment")
    expect(stepAnswer(answers({ person: candidatePick(candidate()) }), STEP.findPerson)).toBe(
      "found",
    )
    expect(stepAnswer(answers({ account: { kind: "none" } }), STEP.checkAccount)).toBe("none_found")
  })
})

describe("why Next is disabled", () => {
  test("step 1 needs a pick, and a typed number must be a valid one", () => {
    expect(nextBlocker(answers(), STEP.findPerson)).toBe("pick_person")
    expect(nextBlocker(answers({ person: NOBODY, typedNumber: "123" }), STEP.findPerson)).toBe(
      "invalid_number",
    )
    expect(nextBlocker(answers({ person: NOBODY }), STEP.findPerson)).toBeNull()
  })

  test("step 2 needs an answer, and a typed number checked in Sisu", () => {
    expect(nextBlocker(answers({ person: NOBODY }), STEP.checkEnrollment)).toBe("pick_enrollment")
    const typed = answers({ person: NOBODY, enrollment: "enrolled", typedNumber: "014752360" })
    expect(nextBlocker(typed, STEP.checkEnrollment)).toBe("check_number")
    expect(nextBlocker({ ...typed, typedLookup: check() }, STEP.checkEnrollment)).toBeNull()
  })

  test("step 3 needs a pick, its comparison, and under staff judgment the box", () => {
    expect(nextBlocker(answers(), STEP.checkAccount)).toBe("pick_account")
    expect(
      nextBlocker(
        answers({ account: { kind: "account", account: searchResult, check: null } }),
        STEP.checkAccount,
      ),
    ).toBe("checking_account")
    const judged = answers({
      account: {
        kind: "account",
        account: searchResult,
        check: check({ confidence: "staff_judgment", reason: "no_address_matches" }),
      },
    })
    expect(nextBlocker(judged, STEP.checkAccount)).toBe("check_the_box")
    expect(nextBlocker({ ...judged, isJudgedSamePerson: true }, STEP.checkAccount)).toBeNull()
    expect(nextBlocker(answers({ account: { kind: "none" } }), STEP.checkAccount)).toBeNull()
  })

  test("a blocked comparison needs no box: it ends in a note", () => {
    const blocked = answers({
      person: candidatePick(linkedElsewhere),
      account: {
        kind: "account",
        account: searchResult,
        check: check({ confidence: "staff_judgment", other_account_has_completion: true }),
      },
    })
    expect(nextBlocker(blocked, STEP.checkAccount)).toBeNull()
    expect(summaryKind(blocked)).toBe("note")
  })

  test("credits as good on the other account end in cancelling, once judged", () => {
    const registered = answers({
      person: candidatePick(linkedElsewhere),
      account: {
        kind: "account",
        account: searchResult,
        check: check({
          confidence: "staff_judgment",
          other_account_has_completion: true,
          other_account_holds_credit_as_good: true,
        }),
      },
    })
    expect(nextBlocker(registered, STEP.checkAccount)).toBe("check_the_box")
    const judged = { ...registered, isJudgedSamePerson: true }
    expect(nextBlocker(judged, STEP.checkAccount)).toBeNull()
    expect(summaryKind(judged)).toBe("cancel")
  })
})

describe("the outcome each path posts", () => {
  test("found on the list: the linking email to their number", () => {
    expect(lookIntoOutcome(answers({ person: candidatePick(candidate()) }), FIELDS)).toEqual({
      kind: "send_linking_email",
      student_number: "014752360",
    })
  })

  test("found, with the number on an old account: instructions, not typed", () => {
    const settled = answers({
      person: candidatePick(linkedElsewhere),
      account: { kind: "account", account: searchResult, check: check() },
    })
    expect(lookIntoOutcome(settled, FIELDS)).toEqual({
      kind: "old_account_instructions",
      student_number: { student_number: "014752360", is_typed: false },
      is_judged_same_person: false,
    })
  })

  test("a typed number on an old account goes out as typed, with the admin's judgment", () => {
    const settled = answers({
      person: NOBODY,
      enrollment: "enrolled",
      typedNumber: "014752360",
      typedLookup: check(),
      account: { kind: "account", account: searchResult, check: check() },
      isJudgedSamePerson: true,
    })
    expect(lookIntoOutcome(settled, FIELDS)).toEqual({
      kind: "old_account_instructions",
      student_number: { student_number: "014752360", is_typed: true },
      is_judged_same_person: true,
    })
  })

  test("not enrolled: the email toggle and the message, an empty one left out", () => {
    const settled = answers({ person: NOBODY, enrollment: "not_enrolled" })
    expect(lookIntoOutcome(settled, { ...FIELDS, emailStudent: false, message: "  " })).toEqual({
      kind: "not_enrolled",
      email_student: false,
      message: null,
    })
    expect(lookIntoOutcome(settled, { ...FIELDS, message: " See the guide. " })).toEqual({
      kind: "not_enrolled",
      email_student: true,
      message: "See the guide.",
    })
  })

  test("wrong course: the course they enrolled on, trimmed", () => {
    const settled = answers({ person: NOBODY, enrollment: "wrong_course" })
    expect(lookIntoOutcome(settled, { ...FIELDS, wrongCourse: " AYTKT21005 " })).toEqual({
      kind: "wrong_course",
      email_student: true,
      message: null,
      wrong_course: "AYTKT21005",
    })
  })

  test("handled another way and unsure: the reason and the note", () => {
    const fields = { ...FIELDS, reason: " Checked with the teacher. " }
    expect(
      lookIntoOutcome(answers({ person: NOBODY, enrollment: "handled_another_way" }), fields),
    ).toEqual({ kind: "handled_another_way", reason: "Checked with the teacher." })
    expect(lookIntoOutcome(answers({ person: NOBODY, enrollment: "unsure" }), fields)).toEqual({
      kind: "note",
      note: "Checked with the teacher.",
    })
  })

  test("an account picked under Enrolled no longer counts once step 2 says Not enrolled", () => {
    const picked = answers({
      person: NOBODY,
      enrollment: "enrolled",
      account: { kind: "account", account: searchResult, check: check() },
    })
    expect(summaryKind(picked)).toBe("old_account_instructions")
    const changed = { ...picked, enrollment: "not_enrolled" as const }
    expect(summaryKind(changed)).toBe("not_enrolled")
    expect(lookIntoOutcome(changed, FIELDS)).toEqual(notEnrolled(null))
  })

  test("no other account: a linking email after a find, a note otherwise", () => {
    expect(
      summaryKind(answers({ person: candidatePick(linkedElsewhere), account: { kind: "none" } })),
    ).toBe("send_linking_email")
    expect(
      summaryKind(answers({ person: NOBODY, enrollment: "enrolled", account: { kind: "none" } })),
    ).toBe("note")
  })

  test("a refused plan falls back to a note", () => {
    const found = answers({ person: candidatePick(candidate()) })
    expect(lookIntoOutcome(found, { ...FIELDS, reason: "Asked the student." }, "note")).toEqual({
      kind: "note",
      note: "Asked the student.",
    })
  })
})

describe("the summary's action", () => {
  test("is held back until its required text is written", () => {
    expect(actionBlocker("note", FIELDS)).toBe("write_note")
    expect(actionBlocker("handled_another_way", FIELDS)).toBe("write_reason")
    expect(actionBlocker("wrong_course", FIELDS)).toBe("write_wrong_course")
    expect(actionBlocker("not_enrolled", FIELDS)).toBeNull()
  })

  test("is previewed once the server would accept it, but never for a note", () => {
    expect(canPreview("send_linking_email", FIELDS)).toBe(true)
    expect(canPreview("wrong_course", FIELDS)).toBe(false)
    expect(canPreview("note", { ...FIELDS, reason: "x" })).toBe(false)
  })

  test("asks the server again only when a message appears or goes, not on every keystroke", () => {
    expect(previewKeyOf(notEnrolled("a"))).toEqual(previewKeyOf(notEnrolled("ab")))
    expect(previewKeyOf(notEnrolled("a"))).not.toEqual(previewKeyOf(notEnrolled(null)))
  })
})

describe("a cancelling ending", () => {
  test("is one of the two that cancel the registration", () => {
    expect(isCancelKind("cancel")).toBe(true)
    expect(isCancelKind("handled_another_way")).toBe(true)
    expect(isCancelKind("note")).toBe(false)
    expect(isCancelKind("not_enrolled")).toBe(false)
  })
})

describe("a withdrawn completion", () => {
  test("ends in cancelling with the reason written", () => {
    const withdrawn = answers({ isSubjectWithdrawn: true })
    expect(summaryKind(withdrawn)).toBe("cancel")
    expect(lookIntoOutcome(withdrawn, { ...FIELDS, reason: " Registered already " })).toEqual({
      kind: "cancel",
      reason: "Registered already",
    })
  })

  test("still lets the admin only add a note", () => {
    expect(summaryKind(answers({ isSubjectWithdrawn: true, noteOnlyFrom: STEP.summary }))).toBe(
      "note_only",
    )
  })
})

describe("only adding a note", () => {
  const fromFirstStep = answers({
    person: candidatePick(linkedElsewhere),
    noteOnlyFrom: STEP.findPerson,
  })

  test("leads to a note whatever the answers so far, and posts only the note", () => {
    expect(summaryKind(fromFirstStep)).toBe("note_only")
    expect(offeredSummaryKind("note_only", true)).toBe("note_only")
    expect(canPreview("note_only", { ...FIELDS, reason: "x" })).toBe(false)
    expect(actionBlocker("note_only", FIELDS)).toBe("write_note")
    expect(lookIntoOutcome(fromFirstStep, { ...FIELDS, reason: " Called them. " })).toEqual({
      kind: "note",
      note: "Called them.",
    })
  })

  test("shows the steps from where it was chosen as skipped, and Back returns there", () => {
    const fromAccount = answers({
      person: candidatePick(linkedElsewhere),
      noteOnlyFrom: STEP.checkAccount,
    })
    expect(stepStates(fromAccount, STEP.summary)).toEqual([
      { step: STEP.findPerson, state: "done" },
      { step: STEP.checkEnrollment, state: "skipped" },
      { step: STEP.checkAccount, state: "skipped" },
      { step: STEP.summary, state: "current" },
    ])
    expect(isSkippedForNoteOnly(fromAccount, STEP.checkEnrollment)).toBe(false)
    expect(isSkippedForNoteOnly(fromAccount, STEP.checkAccount)).toBe(true)
    expect(previousStep(fromAccount, STEP.summary)).toBe(STEP.checkAccount)
    expect(previousStep(fromFirstStep, STEP.summary)).toBe(STEP.findPerson)
  })
})
