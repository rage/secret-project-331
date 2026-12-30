import type {
  AdminAccountSearchResult,
  AdminLinkingCandidate,
  AdminLookIntoOutcome,
  AdminSamePersonCheck,
  SamePersonConfidence,
} from "@/generated/api/types.generated"
import type { StepState } from "@/shared-module/components"

import { studentNumberProblem } from "../studentNumber"
import { verdictMessage } from "./enrollmentVerdicts"

/** The dialog's steps, in order. */
export const STEP = {
  findPerson: 0,
  checkEnrollment: 1,
  checkAccount: 2,
  summary: 3,
} as const

export type Step = (typeof STEP)[keyof typeof STEP]

const STEP_ORDER: readonly Step[] = [
  STEP.findPerson,
  STEP.checkEnrollment,
  STEP.checkAccount,
  STEP.summary,
]

/** Step 2's five answers. */
const ENROLLMENT_ANSWERS = [
  "enrolled",
  "not_enrolled",
  "wrong_course",
  "handled_another_way",
  "unsure",
] as const

type EnrollmentAnswer = (typeof ENROLLMENT_ANSWERS)[number]

/** Step 1: someone on the enrollment list, or nobody there. */
export type PersonAnswer =
  | { kind: "candidate"; candidate: AdminLinkingCandidate }
  | { kind: "nobody" }

/** Step 3: an account found by the search, with its comparison once loaded, or none of them. */
type AccountAnswer =
  | {
      kind: "account"
      account: AdminAccountSearchResult
      /** `null` while the comparison loads. */
      check: AdminSamePersonCheck | null
    }
  | { kind: "none" }

/** Everything the admin has settled so far. */
export interface LookIntoAnswers {
  person: PersonAnswer | null
  /** The student number the admin typed in step 1 or step 2, trimmed; empty when none. */
  typedNumber: string
  /** The lookup of `typedNumber`, once "Check in Sisu" has run for exactly that number. */
  typedLookup: AdminSamePersonCheck | null
  enrollment: EnrollmentAnswer | null
  account: AccountAnswer | null
  isJudgedSamePerson: boolean
  /** The row's completion is no longer ours to register: cancelling is the only way out. */
  isSubjectWithdrawn: boolean
  /**
   * The step the admin chose to only add a note on: the summary then offers nothing else, the
   * steps in between count as skipped, and Back returns there. `null` on the usual path.
   */
  noteOnlyFrom: Step | null
}

/** What a step's answer line says, for the stepper; the dialog turns each into its own words. */
export type StepAnswer =
  | "found"
  | "not_on_the_list"
  | EnrollmentAnswer
  | SamePersonConfidence
  | "none_found"

/** Why Next can't be pressed yet. */
export type NextBlocker =
  | "pick_person"
  | "invalid_number"
  | "pick_enrollment"
  | "check_number"
  | "pick_account"
  | "checking_account"
  | "check_the_box"

/**
 * Which ending the summary offers. `note` is where the answers lead when nothing else can be done;
 * `note_only` is the admin's own choice to skip the rest.
 */
export type SummaryKind =
  | "send_linking_email"
  | "likely_ignoring_linking_emails"
  | "old_account_instructions"
  | "not_enrolled"
  | "wrong_course"
  | "handled_another_way"
  | "cancel"
  | "note"
  | "note_only"

/** What the admin picks on a summary that offers both ways of dealing with a waiting number. */
export type LinkingAction = "send_linking_email" | "likely_ignoring_linking_emails"

/** The summary's free-text and toggle fields. */
export interface SummaryFields {
  linkingAction: LinkingAction
  emailStudent: boolean
  message: string
  wrongCourse: string
  /** The note, or for `handled_another_way` and `cancel` the audit reason. */
  reason: string
}

/** Why the summary's action can't be taken yet. */
export type ActionBlocker = "write_note" | "write_reason" | "write_wrong_course"

const isNumberTyped = (answers: LookIntoAnswers) => answers.typedNumber !== ""

const hasCheckedTypedNumber = (answers: LookIntoAnswers) =>
  answers.typedLookup !== null && answers.typedLookup.student_number === answers.typedNumber

/** A typed number Sisu knows and no account holds: nothing to look for in step 3. */
const isTypedNumberFree = (answers: LookIntoAnswers) =>
  isNumberTyped(answers) &&
  hasCheckedTypedNumber(answers) &&
  Boolean(answers.typedLookup?.sisu_person) &&
  !answers.typedLookup?.holder

/** Whether step 2 applies: only when step 1 found nobody on the list. */
const isEnrollmentStepNeeded = (answers: LookIntoAnswers): boolean =>
  answers.person?.kind === "nobody"

/**
 * Whether step 3 applies: a person on the list whose number another account holds, or an enrolled
 * student found some other way, unless their typed number is already known to be free.
 */
const isAccountStepNeeded = (answers: LookIntoAnswers): boolean => {
  const { person } = answers
  if (person === null) {
    return false
  }
  if (person.kind === "candidate") {
    const linked = person.candidate.linked_account
    return Boolean(linked) && !linked?.is_this_account
  }
  return answers.enrollment === "enrolled" && !isTypedNumberFree(answers)
}

const isStepNeeded = (answers: LookIntoAnswers, step: Step): boolean => {
  switch (step) {
    case STEP.checkEnrollment:
      return isEnrollmentStepNeeded(answers)
    case STEP.checkAccount:
      return isAccountStepNeeded(answers)
    default:
      return true
  }
}

/** The step Next leads to from `current`, passing over steps the answers make unnecessary. */
export const nextStep = (answers: LookIntoAnswers, current: Step): Step =>
  STEP_ORDER.find((step) => step > current && isStepNeeded(answers, step)) ?? STEP.summary

/** The step Back returns to from `current`. */
export const previousStep = (answers: LookIntoAnswers, current: Step): Step => {
  if (current === STEP.summary && answers.noteOnlyFrom !== null) {
    return answers.noteOnlyFrom
  }
  return (
    STEP_ORDER.findLast((step) => step < current && isStepNeeded(answers, step)) ?? STEP.findPerson
  )
}

/** Whether `step` was passed over by choosing to only add a note. */
export const isSkippedForNoteOnly = (answers: LookIntoAnswers, step: Step): boolean =>
  answers.noteOnlyFrom !== null && step >= answers.noteOnlyFrom && step < STEP.summary

/** Each step with its state for the stepper: steps behind the current one are done or skipped. */
export const stepStates = (
  answers: LookIntoAnswers,
  current: Step,
): { step: Step; state: StepState }[] =>
  STEP_ORDER.map((step) => {
    if (step === current) {
      return { step, state: "current" }
    }
    if (step > current) {
      return { step, state: "upcoming" }
    }
    return {
      step,
      state:
        isStepNeeded(answers, step) && !isSkippedForNoteOnly(answers, step) ? "done" : "skipped",
    }
  })

/** The answer line under a passed step, or `null` for one without an answer. */
export const stepAnswer = (answers: LookIntoAnswers, step: Step): StepAnswer | null => {
  switch (step) {
    case STEP.findPerson:
      if (answers.person === null) {
        return null
      }
      return answers.person.kind === "candidate" ? "found" : "not_on_the_list"
    case STEP.checkEnrollment:
      return answers.enrollment
    case STEP.checkAccount:
      if (answers.account === null) {
        return null
      }
      if (answers.account.kind === "none") {
        return "none_found"
      }
      return answers.account.check?.confidence ?? null
    default:
      return null
  }
}

const typedNumberBlocker = (answers: LookIntoAnswers): NextBlocker | null =>
  isNumberTyped(answers) && studentNumberProblem(answers.typedNumber) !== null
    ? "invalid_number"
    : null

/** Why Next is disabled on `step`, or `null` when it may be pressed. */
export const nextBlocker = (answers: LookIntoAnswers, step: Step): NextBlocker | null => {
  switch (step) {
    case STEP.findPerson:
      if (answers.person === null) {
        return "pick_person"
      }
      return answers.person.kind === "nobody" ? typedNumberBlocker(answers) : null
    case STEP.checkEnrollment: {
      if (answers.enrollment === null) {
        return "pick_enrollment"
      }
      if (answers.enrollment !== "enrolled") {
        return null
      }
      const invalid = typedNumberBlocker(answers)
      if (invalid) {
        return invalid
      }
      return isNumberTyped(answers) && !hasCheckedTypedNumber(answers) ? "check_number" : null
    }
    case STEP.checkAccount: {
      const { account } = answers
      if (account === null) {
        return "pick_account"
      }
      if (account.kind === "none") {
        return null
      }
      if (account.check === null) {
        return "checking_account"
      }
      return needsSamePersonJudgment(account.check) && !answers.isJudgedSamePerson
        ? "check_the_box"
        : null
    }
    default:
      return null
  }
}

/**
 * Step 3's answer while the other answers still lead through step 3; a pick left over from an
 * earlier path does not count.
 */
export const settledAccount = (answers: LookIntoAnswers): AccountAnswer | null =>
  isAccountStepNeeded(answers) ? answers.account : null

/** The number a linking email or the instructions would be about. */
export const settledStudentNumber = (answers: LookIntoAnswers): string | null => {
  const account = settledAccount(answers)
  if (account?.kind === "account") {
    return account.account.student_number ?? null
  }
  if (answers.person?.kind === "candidate") {
    return answers.person.candidate.student_number
  }
  return isNumberTyped(answers) ? answers.typedNumber : null
}

/**
 * The other account has its own completion of the course: the instructions are not offered, and
 * the case is for a human.
 */
export const isBlockedByOtherCompletion = (answers: LookIntoAnswers): boolean => {
  const account = settledAccount(answers)
  return account?.kind === "account" && account.check?.other_account_has_completion === true
}

/**
 * Whether the admin must judge the accounts to be one person before going on. Not when the other
 * account's own completion only leads to a note, but always before cancelling on its credits.
 */
export const needsSamePersonJudgment = (check: AdminSamePersonCheck): boolean =>
  check.confidence === "staff_judgment" &&
  (check.other_account_holds_credit_as_good || !check.other_account_has_completion)

/**
 * The other account holds the course code's credits with a grade this completion would not
 * improve on, so this registration can never be sent and the summary offers cancelling it.
 */
export const isRegisteredOnOtherAccount = (answers: LookIntoAnswers): boolean => {
  const account = settledAccount(answers)
  return account?.kind === "account" && account.check?.other_account_holds_credit_as_good === true
}

/** Whether the ending cancels the registration. */
export const isCancelKind = (kind: SummaryKind): kind is "handled_another_way" | "cancel" =>
  kind === "handled_another_way" || kind === "cancel"

/** Which ending the answers lead to. */
export const summaryKind = (answers: LookIntoAnswers): SummaryKind => {
  if (answers.noteOnlyFrom !== null) {
    return "note_only"
  }
  if (answers.isSubjectWithdrawn || isRegisteredOnOtherAccount(answers)) {
    return "cancel"
  }
  if (settledAccount(answers)?.kind === "account") {
    return isBlockedByOtherCompletion(answers) ? "note" : "old_account_instructions"
  }
  if (answers.person?.kind === "candidate") {
    return "send_linking_email"
  }
  switch (answers.enrollment) {
    case "not_enrolled":
    case "wrong_course":
    case "handled_another_way":
      return answers.enrollment
    case "enrolled":
      return isTypedNumberFree(answers) ? "send_linking_email" : "note"
    default:
      return "note"
  }
}

/**
 * The person picked in step 1 when they look like the student and their number is linked to no
 * account: the only case where marking the student as likely ignoring linking emails is offered.
 */
export const likelyIgnoringCandidate = (answers: LookIntoAnswers) => {
  if (summaryKind(answers) !== "send_linking_email" || answers.person?.kind !== "candidate") {
    return null
  }
  const { candidate } = answers.person
  return candidate.linked_account || !candidate.match_confidence ? null : candidate
}

/** `kind` with the admin's choice between the linking email and marking the student applied. */
export const chosenSummaryKind = (answers: LookIntoAnswers, fields: SummaryFields): SummaryKind =>
  likelyIgnoringCandidate(answers) && fields.linkingAction === "likely_ignoring_linking_emails"
    ? "likely_ignoring_linking_emails"
    : summaryKind(answers)

/** Why the summary's action is disabled, or `null` when it may be taken. */
export const actionBlocker = (kind: SummaryKind, fields: SummaryFields): ActionBlocker | null => {
  switch (kind) {
    case "note":
    case "note_only":
      return fields.reason.trim() === "" ? "write_note" : null
    case "handled_another_way":
    case "cancel":
      return fields.reason.trim() === "" ? "write_reason" : null
    case "wrong_course":
      return fields.wrongCourse.trim() === "" ? "write_wrong_course" : null
    default:
      return null
  }
}

/** The ending actually offered: a note whenever the server refuses the planned one. */
export const offeredSummaryKind = (kind: SummaryKind, isRefused: boolean): SummaryKind =>
  isRefused && kind !== "note_only" ? "note" : kind

/**
 * The outcome the summary's action posts for `kind`. A typed number is never proof that the
 * accounts are one person, so it goes out flagged as typed.
 */
export const lookIntoOutcome = (
  answers: LookIntoAnswers,
  fields: SummaryFields,
  kind: SummaryKind = summaryKind(answers),
): AdminLookIntoOutcome => {
  const studentNumber = settledStudentNumber(answers) ?? ""
  switch (kind) {
    case "send_linking_email":
    case "likely_ignoring_linking_emails":
      return { kind, student_number: studentNumber }
    case "old_account_instructions":
      return {
        kind,
        student_number: {
          student_number: studentNumber,
          is_typed: isTypedChoice(answers, studentNumber, answers.typedNumber),
        },
        is_judged_same_person: answers.isJudgedSamePerson,
      }
    case "not_enrolled":
      return {
        kind,
        email_student: fields.emailStudent,
        message: verdictMessage(fields.message),
      }
    case "wrong_course":
      return {
        kind,
        email_student: fields.emailStudent,
        message: verdictMessage(fields.message),
        wrong_course: fields.wrongCourse.trim(),
      }
    case "handled_another_way":
    case "cancel":
      return { kind, reason: fields.reason.trim() }
    case "note":
    case "note_only":
      return { kind: "note", note: fields.reason.trim() }
  }
}

/**
 * Whether the summary can ask the server what the action would send: every outcome but the note,
 * once its required text is written, as the server refuses an empty one even on a dry run.
 */
export const canPreview = (kind: SummaryKind, fields: SummaryFields): boolean =>
  kind !== "note" && kind !== "note_only" && actionBlocker(kind, fields) === null

/** The dialog's react-hook-form fields; the picks in its tables live outside the form. */
export interface LookIntoFormFields extends SummaryFields {
  typedNumber: string
  enrollment: EnrollmentAnswer | ""
  searchQuery: string
  isJudgedSamePerson: boolean
}

/** The form's student number field, for `trigger`. */
export const TYPED_NUMBER_FIELD = "typedNumber" as const

/** Step 1's "Nobody on the list is this student". */
export const NOBODY: PersonAnswer = { kind: "nobody" }

/** Step 1's pick of someone on the list. */
export const candidatePick = (candidate: AdminLinkingCandidate): PersonAnswer => ({
  kind: "candidate",
  candidate,
})

/** Step 3's answer from what is picked: an account with its comparison so far, none, or nothing. */
export const accountAnswer = (
  isNonePicked: boolean,
  account: AdminAccountSearchResult | undefined,
  check: AdminSamePersonCheck | null,
): AccountAnswer | null => {
  if (isNonePicked) {
    return { kind: "none" }
  }
  return account ? { kind: "account", account, check } : null
}

/**
 * What of `outcome` changes a dry run's answer. Free text does not, apart from whether a message
 * is there at all, so typing does not ask the server again.
 */
export const previewKeyOf = (outcome: AdminLookIntoOutcome): unknown => ({
  ...outcome,
  ...("message" in outcome && { message: Boolean(outcome.message) }),
  ...("wrong_course" in outcome && { wrong_course: true }),
  ...("reason" in outcome && { reason: true }),
})

/** Whether `number` is the one the admin typed, which the server never takes as proof of identity. */
export const isTypedChoice = (
  answers: Pick<LookIntoAnswers, "person">,
  number: string,
  typed: string,
) => answers.person?.kind === "nobody" && number === typed
