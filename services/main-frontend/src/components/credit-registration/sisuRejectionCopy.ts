import type { SisuRejectionReason } from "@/generated/api/types.generated"

import type { CreditRegistrationTFunction } from "./constants"
import { translateKey } from "./labelFrom"

/** A sentence key for every reason we have wording for. */
export type SisuRejectionReasonKeys = Record<
  Exclude<SisuRejectionReason["kind"], "unrecognized">,
  string
>

const SENTENCES = new Intl.Segmenter(undefined, { granularity: "sentence" })

/**
 * What Sisu objected to, one sentence per reason, worded by `keys`. A reason without wording is
 * quoted whole in Sisu's own words through `unrecognizedKey`, which takes `text`. A sentence several
 * worded reasons share, such as who to contact, is said once.
 */
export const sisuRejectionSentences = (
  t: CreditRegistrationTFunction,
  keys: SisuRejectionReasonKeys,
  unrecognizedKey: string,
  reasons: readonly SisuRejectionReason[],
): string => {
  const said = new Set<string>()
  return reasons
    .flatMap((reason) => {
      if (reason.kind === "unrecognized") {
        return [translateKey(t, unrecognizedKey, { text: reason.text })]
      }
      const sentences = Array.from(
        SENTENCES.segment(translateKey(t, keys[reason.kind])),
        ({ segment }) => segment.trim(),
      )
      const unsaid = sentences.filter((sentence) => !said.has(sentence))
      unsaid.forEach((sentence) => said.add(sentence))
      return unsaid
    })
    .join(" ")
}
