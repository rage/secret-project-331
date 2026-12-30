import type {
  AdminLookIntoEmailKind,
  AdminLookIntoRecipientRole,
  AdminLookIntoRefusal,
  EmailRevelation,
  LikelyIgnoringLinkingMailKind,
  MatchConfidence,
  SamePersonConfidence,
  SamePersonReason,
} from "@/generated/api/types.generated"

import type { CreditRegistrationTFunction } from "../constants"
import { labelFrom, translateKey } from "../labelFrom"
import { refusalSentence } from "../resubmissionRefusal"
import type { ActionBlocker, NextBlocker, StepAnswer } from "./lookIntoFlow"

const STEP_ANSWER_KEYS = {
  found: "credit-registration-look-into-answer-found",
  not_on_the_list: "credit-registration-look-into-answer-not-on-the-list",
  enrolled: "credit-registration-look-into-answer-enrolled",
  not_enrolled: "credit-registration-look-into-answer-not-enrolled",
  wrong_course: "credit-registration-look-into-answer-wrong-course",
  handled_another_way: "credit-registration-look-into-answer-handled-another-way",
  unsure: "credit-registration-look-into-answer-unsure",
  confirmed: "credit-registration-look-into-confidence-confirmed",
  staff_judgment: "credit-registration-look-into-confidence-staff-judgment",
  none_found: "credit-registration-look-into-answer-none-found",
} as const satisfies Record<StepAnswer, string>

/** A step's short answer under its stepper label. */
export const stepAnswerLabel = (t: CreditRegistrationTFunction, answer: StepAnswer): string =>
  translateKey(t, STEP_ANSWER_KEYS[answer])

const NEXT_BLOCKER_KEYS = {
  pick_person: "credit-registration-look-into-blocker-pick-person",
  invalid_number: "credit-registration-look-into-blocker-invalid-number",
  pick_enrollment: "credit-registration-look-into-blocker-pick-enrollment",
  check_number: "credit-registration-look-into-blocker-check-number",
  pick_account: "credit-registration-look-into-blocker-pick-account",
  checking_account: "credit-registration-look-into-blocker-checking-account",
  check_the_box: "credit-registration-look-into-blocker-check-the-box",
} as const satisfies Record<NextBlocker, string>

const ACTION_BLOCKER_KEYS = {
  write_note: "credit-registration-look-into-blocker-write-note",
  write_reason: "credit-registration-look-into-blocker-write-reason",
  write_wrong_course: "credit-registration-look-into-blocker-write-wrong-course",
} as const satisfies Record<ActionBlocker, string>

const BLOCKER_KEYS = {
  ...NEXT_BLOCKER_KEYS,
  ...ACTION_BLOCKER_KEYS,
} as const

/** Why a disabled Next or action button can't be pressed yet, shown beside it. */
export const blockerLabel = (
  t: CreditRegistrationTFunction,
  blocker: NextBlocker | ActionBlocker,
): string => translateKey(t, BLOCKER_KEYS[blocker])

const CONFIDENCE_UNKNOWN_KEY = "credit-registration-look-into-confidence-unknown"
const CONFIDENCE_KEYS = {
  confirmed: "credit-registration-look-into-confidence-confirmed",
  staff_judgment: "credit-registration-look-into-confidence-staff-judgment",
  unknown: CONFIDENCE_UNKNOWN_KEY,
} as const satisfies Record<SamePersonConfidence | "unknown", string>

/** The label for how sure the same-person check is. */
export const confidenceLabel = (
  t: CreditRegistrationTFunction,
  confidence: SamePersonConfidence,
): string => labelFrom(t, CONFIDENCE_KEYS, confidence, CONFIDENCE_UNKNOWN_KEY)

const REASON_UNKNOWN_KEY = "credit-registration-look-into-reason-unknown"
const REASON_KEYS = {
  primary_sisu_address_is_this_accounts: "credit-registration-look-into-reason-primary-this",
  secondary_sisu_address_is_this_accounts: "credit-registration-look-into-reason-secondary-this",
  primary_sisu_address_is_other_accounts: "credit-registration-look-into-reason-primary-other",
  secondary_sisu_address_is_other_accounts: "credit-registration-look-into-reason-secondary-other",
  typed_student_number: "credit-registration-look-into-reason-typed",
  no_address_matches: "credit-registration-look-into-reason-no-match",
  unknown: REASON_UNKNOWN_KEY,
} as const satisfies Record<SamePersonReason | "unknown", string>

/** The evidence behind a confidence level, as one sentence. */
export const samePersonReasonSentence = (
  t: CreditRegistrationTFunction,
  reason: SamePersonReason,
): string => labelFrom(t, REASON_KEYS, reason, REASON_UNKNOWN_KEY)

const EMAIL_KIND_UNKNOWN_KEY = "credit-registration-look-into-email-unknown"
const EMAIL_KIND_KEYS = {
  linking_email: "credit-registration-look-into-email-linking",
  not_enrolled: "credit-registration-look-into-email-not-enrolled",
  wrong_course: "credit-registration-look-into-email-wrong-course",
  old_account_sisu_address: "credit-registration-look-into-email-old-account-sisu-address",
  old_account_holder_address: "credit-registration-look-into-email-old-account-holder-address",
  old_account_confirmed: "credit-registration-look-into-email-old-account-this-account",
  old_account_unconfirmed: "credit-registration-look-into-email-old-account-this-account",
  likely_ignoring_link: "credit-registration-look-into-email-likely-ignoring-link",
  likely_ignoring_notice: "credit-registration-look-into-email-likely-ignoring-notice",
  unknown: EMAIL_KIND_UNKNOWN_KEY,
} as const satisfies Record<AdminLookIntoEmailKind | "unknown", string>

/** The name of an email the action sends, for the recipients table. */
export const emailKindLabel = (
  t: CreditRegistrationTFunction,
  kind: AdminLookIntoEmailKind,
): string => labelFrom(t, EMAIL_KIND_KEYS, kind, EMAIL_KIND_UNKNOWN_KEY)

const revelationPart = (t: CreditRegistrationTFunction, revelation: EmailRevelation): string => {
  switch (revelation.kind) {
    case "course_name":
      return t("credit-registration-look-into-reveals-course-name")
    case "old_address_in_full":
      return t("credit-registration-look-into-reveals-old-address")
    case "old_address_masked":
      return t("credit-registration-look-into-reveals-old-address-masked", {
        masked: revelation.masked,
      })
    case "new_address_in_full":
      return t("credit-registration-look-into-reveals-new-address")
    case "new_address_masked":
      return t("credit-registration-look-into-reveals-new-address-masked", {
        masked: revelation.masked,
      })
    case "student_number":
      return t("credit-registration-look-into-reveals-student-number")
    case "team_message":
      return t("credit-registration-look-into-reveals-team-message")
    case "wrong_course":
      return t("credit-registration-look-into-reveals-wrong-course")
    case "fresh_link":
      return t("credit-registration-look-into-reveals-fresh-link")
    case "sisu_address_masked":
      return t("credit-registration-look-into-reveals-sisu-address-masked", {
        masked: revelation.masked,
      })
  }
}

/** What an email tells its reader beyond the standard text, one item per line. */
export const revealsLines = (
  t: CreditRegistrationTFunction,
  reveals: readonly EmailRevelation[],
): string[] =>
  reveals.length === 0
    ? [t("credit-registration-look-into-reveals-nothing")]
    : reveals.map((revelation) => revelationPart(t, revelation))

/** Why the server would not take the outcome, as a sentence the admin can act on. */
export const lookIntoRefusalSentence = (
  t: CreditRegistrationTFunction,
  refusal: AdminLookIntoRefusal,
  courseCode: string,
): string => {
  switch (refusal.kind) {
    case "transition":
      return refusalSentence(t, refusal.refusal)
    case "study_registry_unavailable":
      return t("credit-registration-admin-linking-candidates-unavailable")
    case "not_on_enrollment_list":
      return t("credit-registration-look-into-refusal-not-on-list", { code: courseCode })
    case "no_sisu_address":
      return t("credit-registration-look-into-refusal-no-sisu-address")
    case "student_number_already_linked":
      return t("credit-registration-look-into-refusal-already-linked")
    case "student_number_not_linked":
      return t("credit-registration-look-into-refusal-not-linked")
    case "student_number_on_this_account":
      return t("credit-registration-look-into-refusal-on-this-account")
    case "this_account_has_student_number":
      return t("credit-registration-look-into-refusal-this-account-has-number")
    case "other_account_has_completion":
      return t("credit-registration-look-into-blocked-title", { code: courseCode })
    case "judgment_required":
      return t("credit-registration-look-into-refusal-judgment-required")
    case "not_waiting_for_student_number":
      return t("credit-registration-look-into-refusal-not-waiting")
    case "standing_verdict":
      return t("credit-registration-look-into-refusal-standing-verdict")
    case "not_similar_enough":
      return t("credit-registration-look-into-refusal-not-similar")
    case "just_sent":
      return t("credit-registration-look-into-refusal-just-sent")
  }
}

const MAIL_KIND_KEYS = {
  after_earlier_emails: "credit-registration-look-into-mail-kind-after-earlier-emails",
  first_contact: "credit-registration-look-into-mail-kind-first-contact",
  reminder: "credit-registration-look-into-mail-kind-reminder",
} as const satisfies Record<LikelyIgnoringLinkingMailKind, string>

/** Which of the explanation's texts an email uses. */
export const likelyIgnoringMailKindLabel = (
  t: CreditRegistrationTFunction,
  kind: LikelyIgnoringLinkingMailKind,
): string => t(MAIL_KIND_KEYS[kind])

const LIKELIHOOD_KEYS = {
  same_address: "credit-registration-look-into-likelihood-very-likely",
  same_name_and_email_username: "credit-registration-look-into-likelihood-likely",
  same_full_name: "credit-registration-look-into-likelihood-possible",
} as const satisfies Record<MatchConfidence, string>

const EVIDENCE_KEYS = {
  same_address: "credit-registration-look-into-evidence-same-address",
  same_name_and_email_username:
    "credit-registration-look-into-evidence-same-name-and-email-username",
  same_full_name: "credit-registration-look-into-evidence-same-full-name",
} as const satisfies Record<MatchConfidence, string>

/** How likely the person is the student, for the "Same person" line. */
export const matchLikelihoodLabel = (
  t: CreditRegistrationTFunction,
  confidence: MatchConfidence,
): string => t(LIKELIHOOD_KEYS[confidence])

/** What the person and the account share, as one sentence. */
export const matchEvidenceSentence = (
  t: CreditRegistrationTFunction,
  confidence: MatchConfidence,
): string => t(EVIDENCE_KEYS[confidence])

const RECIPIENT_ROLE_KEYS = {
  sisu_primary: "credit-registration-look-into-recipient-sisu-primary",
  sisu_secondary: "credit-registration-look-into-recipient-sisu-secondary",
  account: "credit-registration-look-into-recipient-account",
} as const satisfies Record<AdminLookIntoRecipientRole, string>

/** Whose address an email goes to. */
export const recipientRoleLabel = (
  t: CreditRegistrationTFunction,
  role: AdminLookIntoRecipientRole,
): string => t(RECIPIENT_ROLE_KEYS[role])
