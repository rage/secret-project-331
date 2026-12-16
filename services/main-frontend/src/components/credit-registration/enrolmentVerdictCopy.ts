import type { CreditRegistrationVerdictKind } from "@/generated/api/types.generated"
import { humanReadableDate } from "@/shared-module/common/utils/time"

import type { CreditRegistrationTFunction } from "./constants"

/** A verdict as staff views list it: what the hand check found, and on which day. */
export const verdictStatusLine = (
  t: CreditRegistrationTFunction,
  kind: CreditRegistrationVerdictKind,
  checkedAt: string,
  locale: string,
): string => {
  const date = humanReadableDate(checkedAt, locale) ?? ""
  switch (kind) {
    case "not_enrolled":
      return t("credit-registration-verdict-checked-not-enrolled", { date })
    case "wrong_course":
      return t("credit-registration-verdict-checked-wrong-course", { date })
    case "handled_another_way":
      return t("credit-registration-verdict-handled-another-way", { date })
  }
}
