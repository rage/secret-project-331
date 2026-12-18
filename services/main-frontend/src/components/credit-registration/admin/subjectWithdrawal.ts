import type {
  CreditRegistrationState,
  SubjectWithdrawal,
  SubjectWithdrawalReason,
} from "@/generated/api/types.generated"

import type { CreditRegistrationTFunction } from "../constants"

const REASON_KEYS = {
  completion_deleted: "credit-registration-withdrawal-reason-completion-deleted",
  missing_upstream: "credit-registration-withdrawal-reason-missing-upstream",
  registered_upstream: "credit-registration-withdrawal-reason-registered-upstream",
  registered_equivalent: "credit-registration-withdrawal-reason-registered-equivalent",
  registered_under_our_organization:
    "credit-registration-withdrawal-reason-registered-under-our-organization",
  not_taken_over: "credit-registration-withdrawal-reason-not-taken-over",
  target_deleted: "credit-registration-withdrawal-reason-target-deleted",
  code_deleted: "credit-registration-withdrawal-reason-code-deleted",
  tier_below_minimum: "credit-registration-withdrawal-reason-tier-below-minimum",
} as const satisfies Record<SubjectWithdrawalReason, string>

/** Why the completion can no longer be registered, as one sentence. */
export const withdrawalReasonSentence = (
  t: CreditRegistrationTFunction,
  withdrawal: SubjectWithdrawal,
): string =>
  t(
    withdrawal.reason
      ? REASON_KEYS[withdrawal.reason]
      : "credit-registration-withdrawal-reason-unknown",
  )

/** Settled, or sent with the outcome still to come: not a row to cancel. */
const STATES_NOT_TO_CANCEL: readonly CreditRegistrationState[] = [
  "registered",
  "duplicate",
  "not_improved",
  "cancelled",
  "submitting",
  "submission_uncertain",
  "awaiting_verification",
  "partially_registered",
]

/** The row's withdrawal when it is one to cancel, else `null`. */
export const withdrawalToCancel = (row: {
  state: CreditRegistrationState
  subject_withdrawal?: SubjectWithdrawal | null
}): SubjectWithdrawal | null =>
  STATES_NOT_TO_CANCEL.includes(row.state) ? null : (row.subject_withdrawal ?? null)
