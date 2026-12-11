import type { SisuRejectionReason } from "@/generated/api/types.generated"

import type { CreditRegistrationTFunction } from "./constants"
import { translateKey } from "./labelFrom"

/** A sentence key for every reason we have wording for. */
export type SisuRejectionReasonKeys = Record<
  Exclude<SisuRejectionReason["kind"], "unrecognized">,
  string
>

/**
 * What Sisu objected to, one sentence per reason, worded by `keys`. A reason without wording is
 * quoted in Sisu's own words through `unrecognizedKey`, which takes `text`.
 */
export const sisuRejectionSentences = (
  t: CreditRegistrationTFunction,
  keys: SisuRejectionReasonKeys,
  unrecognizedKey: string,
  reasons: readonly SisuRejectionReason[],
): string =>
  reasons
    .map((reason) =>
      reason.kind === "unrecognized"
        ? translateKey(t, unrecognizedKey, { text: reason.text })
        : translateKey(t, keys[reason.kind]),
    )
    .join(" ")
