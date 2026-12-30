import type {
  AdminLikelyIgnoringBatchGroup,
  AdminLikelyIgnoringHandCheckReason,
  MatchConfidence,
} from "@/generated/api/types.generated"

import type { CreditRegistrationTFunction } from "../constants"
import type { BatchRow } from "./likelyIgnoringBatch"

const LEVEL_KEYS = {
  same_address: "credit-registration-match-level-same-address",
  same_name_and_email_username: "credit-registration-match-level-same-name-and-email-username",
  same_full_name: "credit-registration-match-level-same-full-name",
} as const satisfies Record<MatchConfidence, string>

const LEVEL_DESCRIPTION_KEYS = {
  same_address: "credit-registration-likely-ignoring-batch-level-same-address-description",
  same_name_and_email_username:
    "credit-registration-likely-ignoring-batch-level-same-name-and-email-username-description",
  same_full_name: "credit-registration-likely-ignoring-batch-level-same-full-name-description",
} as const satisfies Record<MatchConfidence, string>

const GROUP_KEYS = {
  matched: "credit-registration-likely-ignoring-batch-group-matched",
  not_enrolled: "credit-registration-likely-ignoring-batch-group-not-enrolled",
  several_possible: "credit-registration-likely-ignoring-batch-group-several",
  hand_check: "credit-registration-likely-ignoring-batch-group-hand-check",
} as const satisfies Record<AdminLikelyIgnoringBatchGroup, string>

const HAND_CHECK_REASON_KEYS = {
  linked_to_another_account:
    "credit-registration-likely-ignoring-batch-reason-linked-to-another-account",
  below_chosen_level: "credit-registration-likely-ignoring-batch-reason-below-level",
  no_confident_match: "credit-registration-likely-ignoring-batch-reason-no-confident-match",
  nobody_similar: "credit-registration-likely-ignoring-batch-reason-nobody-similar",
  no_course_code: "credit-registration-likely-ignoring-batch-reason-no-course-code",
  study_registry_unavailable:
    "credit-registration-likely-ignoring-batch-reason-registry-unavailable",
} as const satisfies Record<AdminLikelyIgnoringHandCheckReason, string>

export const matchLevelLabel = (t: CreditRegistrationTFunction, level: MatchConfidence): string =>
  t(LEVEL_KEYS[level])

export const matchLevelDescription = (
  t: CreditRegistrationTFunction,
  level: MatchConfidence,
): string => t(LEVEL_DESCRIPTION_KEYS[level])

export const batchGroupLabel = (
  t: CreditRegistrationTFunction,
  group: AdminLikelyIgnoringBatchGroup,
): string => t(GROUP_KEYS[group])

const evidence = (t: CreditRegistrationTFunction, row: BatchRow): string => {
  if (row.group === "not_enrolled") {
    return t("credit-registration-likely-ignoring-batch-evidence-not-enrolled")
  }
  switch (row.confidence) {
    case "same_address":
      return row.matched_sisu_address === "secondary"
        ? t("credit-registration-look-into-recipient-sisu-secondary")
        : t("credit-registration-look-into-recipient-sisu-primary")
    case "same_name_and_email_username":
      return t("credit-registration-likely-ignoring-batch-evidence-names-email-username")
    case "same_full_name":
      return t("credit-registration-likely-ignoring-batch-evidence-names")
    default:
      return t("credit-registration-likely-ignoring-batch-evidence-none")
  }
}

/** How it will be emailed, or why it is not acted on. */
const note = (t: CreditRegistrationTFunction, row: BatchRow): string | null => {
  switch (row.group) {
    case "matched":
      return row.earlier_linking_email_count > 0
        ? t("credit-registration-likely-ignoring-batch-emailed-earlier", {
            count: row.earlier_linking_email_count,
          })
        : t("credit-registration-likely-ignoring-batch-emailed-never")
    case "several_possible":
      return row.has_several_possible_people
        ? t("credit-registration-likely-ignoring-batch-reason-several-people")
        : t("credit-registration-likely-ignoring-batch-reason-another-student")
    case "hand_check":
      return row.hand_check_reason ? t(HAND_CHECK_REASON_KEYS[row.hand_check_reason]) : null
    case "not_enrolled":
      return null
  }
}

/**
 * The evidence cell of a row: on a matched row, what the match rests on over how it will be
 * emailed; on any other, one line saying why the row is in its group.
 */
export const rowEvidenceLines = (
  t: CreditRegistrationTFunction,
  row: BatchRow,
): { evidence: string; note: string | null } =>
  row.group === "matched"
    ? { evidence: evidence(t, row), note: note(t, row) }
    : { evidence: note(t, row) ?? evidence(t, row), note: null }
