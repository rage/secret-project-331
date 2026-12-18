import type { SubjectWithdrawal, SubjectWithdrawalReason } from "@/generated/api/types.generated"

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

/** The row's withdrawal when the row is one to cancel, else `null`. */
export const withdrawalToCancel = (row: {
  subject_withdrawal?: SubjectWithdrawal | null
}): SubjectWithdrawal | null =>
  row.subject_withdrawal?.is_cancellable ? row.subject_withdrawal : null
