import type { CreditRegistrationAttentionItem } from "@/generated/api/types.generated"

import { withdrawalToCancel } from "./subjectWithdrawal"

/** Where a Needs attention row offers "Look into this": its lead button, More, or nowhere. */
export type LookIntoPlacement = "lead" | "menu" | null

/**
 * A row stuck on a student number leads with "Look into this", so every row with that reason
 * leads alike. A row whose student pressed "I have enrolled" offers it in More, unless the
 * account's number is linked and a usable enrollment was found: then no outcome of the dialog
 * applies that More does not already offer. A row to cancel because its completion is withdrawn
 * leads with it too: the dialog says why the row can never be sent and cancels it.
 */
export const lookIntoPlacement = (
  item: Pick<
    CreditRegistrationAttentionItem,
    "reasons" | "state" | "pressed_at" | "has_linked_number_and_enrolment" | "subject_withdrawal"
  >,
): LookIntoPlacement => {
  if (withdrawalToCancel(item) || item.reasons.includes("student_number_stuck")) {
    return "lead"
  }
  if (item.pressed_at && !item.has_linked_number_and_enrolment) {
    return "menu"
  }
  return null
}
