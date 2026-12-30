import type { HandActionAvailability } from "@/generated/api/types.generated"

import type { BulkTransitionRow } from "../admin/bulkTransitionActions"
import {
  bulkAction,
  CANCEL_HANDLED_ANOTHER_WAY,
  countResubmissionRisk,
  groupSelectionByState,
  includesUncertain,
  MARK_NOT_ENROLLED,
  MARK_WRONG_COURSE,
  requiresReason,
  WITHDRAW_VERDICT,
} from "../admin/bulkTransitionActions"
import { CANCELLED, READY_TO_SUBMIT } from "../admin/TransitionTargetSelect"

const REFUSED_RESEND: HandActionAvailability["resubmission"] = {
  kind: "refused",
  refusal: "submission_uncertain",
  available_at: null,
}

const row = (
  state: BulkTransitionRow["state"],
  handActions: Partial<HandActionAvailability> = {},
): BulkTransitionRow => ({
  state,
  hand_actions: {
    resubmission: { kind: "allowed", risk: "normal" },
    cancel_refusal: null,
    check_now: null,
    ...handActions,
  },
})

describe("including uncertain rows", () => {
  test("only a resend the admin opted into sends them", () => {
    expect(includesUncertain(READY_TO_SUBMIT, true)).toBe(true)
    expect(includesUncertain(READY_TO_SUBMIT, false)).toBe(false)
    expect(includesUncertain(CANCELLED, true)).toBe(false)
  })
})

describe("bulk action warnings", () => {
  test("counts resend risks among the rows a resend goes to", () => {
    const selection = [
      row("failed_permanent", { resubmission: { kind: "allowed", risk: "likely_rejected_again" } }),
      row("failed_permanent", { resubmission: { kind: "allowed", risk: "likely_rejected_again" } }),
      row("failed_retryable"),
      row("submission_uncertain", { resubmission: REFUSED_RESEND }),
    ]
    expect(countResubmissionRisk("likely_rejected_again", selection)).toBe(2)
    expect(countResubmissionRisk("possible_duplicate", selection)).toBe(0)
  })
})

describe("summarising a selection", () => {
  test("groups by state, commonest first", () => {
    expect(
      groupSelectionByState([
        row("blocked"),
        row("failed_permanent"),
        row("blocked"),
        row("blocked"),
      ]),
    ).toEqual([
      { state: "blocked", count: 3 },
      { state: "failed_permanent", count: 1 },
    ])
  })
})

describe("the action sent to the bulk endpoint", () => {
  const verdict = { message: "  ", emailStudent: true, wrongCourse: " TKT20001 " }

  test("sends a blank message as none and trims the wrong course", () => {
    expect(bulkAction(MARK_NOT_ENROLLED, verdict)).toEqual({
      kind: "mark_not_enrolled",
      message: null,
      email_student: true,
    })
    expect(bulkAction(MARK_WRONG_COURSE, { ...verdict, message: "See the guide" })).toEqual({
      kind: "mark_wrong_course",
      wrong_course: "TKT20001",
      message: "See the guide",
      email_student: true,
    })
  })

  test("keeps the state moves in the shape the endpoint already took", () => {
    expect(bulkAction(READY_TO_SUBMIT, verdict)).toEqual({
      kind: "state_move",
      to_state: "ready_to_submit",
    })
    expect(bulkAction(WITHDRAW_VERDICT, verdict)).toEqual({ kind: "withdraw_enrolment_verdict" })
  })

  test("asks for a reason except on the verdicts and their withdrawal", () => {
    expect(requiresReason(CANCELLED)).toBe(true)
    expect(requiresReason(CANCEL_HANDLED_ANOTHER_WAY)).toBe(true)
    expect(requiresReason(MARK_NOT_ENROLLED)).toBe(false)
    expect(requiresReason(MARK_WRONG_COURSE)).toBe(false)
    expect(requiresReason(WITHDRAW_VERDICT)).toBe(false)
  })
})
