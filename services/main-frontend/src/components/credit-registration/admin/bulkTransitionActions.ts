import type {
  AdminCreditRegistrationAction,
  CreditRegistrationState,
  HandActionAvailability,
  ResubmissionRisk,
} from "@/generated/api/types.generated"

import type { CreditRegistrationTFunction } from "../constants"
import { adminLedgerStateLabel } from "./adminCreditRegistrationCopy"
import type { VerdictMessageValues } from "./enrollmentVerdicts"
import { VERDICT_KIND, verdictAction } from "./enrollmentVerdicts"
import type { TransitionChoice } from "./TransitionTargetSelect"
import {
  CANCELLED,
  CHECK_NOW,
  CLEAR_ATTENTION,
  READY_TO_SUBMIT,
  transitionAction,
} from "./TransitionTargetSelect"

export const MARK_NOT_ENROLLED = "mark_not_enrolled" as const
export const MARK_WRONG_COURSE = "mark_wrong_course" as const
export const WITHDRAW_VERDICT = "withdraw_enrolment_verdict" as const
export const CANCEL_HANDLED_ANOTHER_WAY = "cancel_handled_another_way" as const

/** Every action the bulk endpoint takes, as one flat dropdown value. */
export type BulkActionChoice =
  | TransitionChoice
  | typeof MARK_NOT_ENROLLED
  | typeof MARK_WRONG_COURSE
  | typeof WITHDRAW_VERDICT
  | typeof CANCEL_HANDLED_ANOTHER_WAY

/** In the order the dialog offers them: the usual moves, then the hand-check verdicts. */
export const BULK_ACTIONS: readonly BulkActionChoice[] = [
  READY_TO_SUBMIT,
  CHECK_NOW,
  CLEAR_ATTENTION,
  CANCELLED,
  MARK_NOT_ENROLLED,
  MARK_WRONG_COURSE,
  WITHDRAW_VERDICT,
  CANCEL_HANDLED_ANOTHER_WAY,
]

/** Whether the action is a verdict the students are told about. */
export const isVerdictChoice = (
  choice: BulkActionChoice,
): choice is typeof MARK_NOT_ENROLLED | typeof MARK_WRONG_COURSE =>
  choice === MARK_NOT_ENROLLED || choice === MARK_WRONG_COURSE

/** Whether the server needs an audit reason; the verdicts carry their message instead. */
export const requiresReason = (choice: BulkActionChoice): boolean =>
  !isVerdictChoice(choice) && choice !== WITHDRAW_VERDICT

/** The tagged action the endpoint takes. A blank message is sent as none. */
export const bulkAction = (
  choice: BulkActionChoice,
  verdict: VerdictMessageValues,
): AdminCreditRegistrationAction => {
  switch (choice) {
    case MARK_NOT_ENROLLED:
      return verdictAction(VERDICT_KIND.notEnrolled, verdict)
    case MARK_WRONG_COURSE:
      return verdictAction(VERDICT_KIND.wrongCourse, verdict)
    case WITHDRAW_VERDICT:
    case CANCEL_HANDLED_ANOTHER_WAY:
      return { kind: choice }
    default:
      return transitionAction(choice)
  }
}

/** Whether a run sends the `submission_uncertain` rows too; only a resend can, and only when asked. */
export const includesUncertain = (choice: BulkActionChoice, includeUncertain: boolean): boolean =>
  choice === READY_TO_SUBMIT && includeUncertain

/** The part of a queue row a bulk action's warnings depend on. */
export interface BulkTransitionRow {
  state: CreditRegistrationState
  hand_actions: HandActionAvailability
}

/** One state's share of a selection: what a bulk move is about to touch. */
export interface SelectionGroup {
  state: CreditRegistrationState
  count: number
}

/** How many of the rows a resend would go to carry this risk. */
export const countResubmissionRisk = (
  risk: ResubmissionRisk,
  rows: readonly BulkTransitionRow[],
): number =>
  rows.filter(
    (row) =>
      row.hand_actions.resubmission.kind === "allowed" &&
      row.hand_actions.resubmission.risk === risk,
  ).length

/** The selection by state, commonest first, so a dialog leads with what most of it is. */
export const groupSelectionByState = (rows: readonly BulkTransitionRow[]): SelectionGroup[] => {
  const counts = new Map<CreditRegistrationState, number>()
  for (const row of rows) {
    counts.set(row.state, (counts.get(row.state) ?? 0) + 1)
  }
  return Array.from(counts, ([state, count]) => ({ state, count })).toSorted(
    (a, b) => b.count - a.count,
  )
}

/** The selection in words: "18 waiting for Sisu to confirm", one entry per state. */
export const selectionSummary = (
  t: CreditRegistrationTFunction,
  groups: readonly SelectionGroup[],
): string[] =>
  groups.map((group) =>
    t("credit-registration-admin-bulk-state-count", {
      count: group.count,
      state: adminLedgerStateLabel(t, group.state),
    }),
  )
