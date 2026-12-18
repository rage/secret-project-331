import { chunk } from "lodash"

import type {
  AdminBulkTransitionResult,
  AdminBulkTransitionSkipCount,
} from "@/generated/api/types.generated"

/** The server's cap on ids per bulk transition call, also how many rows load by id per request. */
export const BULK_BATCH_SIZE = 500

/** What every batch of one run did, summed. */
export interface BulkRunTotals {
  appliedIds: string[]
  /** Asked to resubmit, cancelled instead: their completions are withdrawn. */
  cancelledWithdrawnIds: string[]
  /** Most skipped first, as one call reports them. */
  skipped: AdminBulkTransitionSkipCount[]
  notFoundCount: number
}

export const EMPTY_TOTALS: BulkRunTotals = {
  appliedIds: [],
  cancelledWithdrawnIds: [],
  skipped: [],
  notFoundCount: 0,
}

/** The rows a run changes: those it applies the action to, and those it cancels instead. */
export const actedOnIds = (totals: BulkRunTotals): string[] => [
  ...totals.appliedIds,
  ...totals.cancelledWithdrawnIds,
]

/** Adds one batch's result to the totals so far. */
export const addBatchResult = (
  totals: BulkRunTotals,
  result: AdminBulkTransitionResult,
): BulkRunTotals => {
  const skipped = new Map(totals.skipped.map((skip) => [skip.refusal, skip]))
  for (const skip of result.skipped) {
    const earlier = skipped.get(skip.refusal)
    skipped.set(
      skip.refusal,
      earlier
        ? {
            refusal: skip.refusal,
            count: earlier.count + skip.count,
            credit_registration_ids: [
              ...earlier.credit_registration_ids,
              ...skip.credit_registration_ids,
            ],
          }
        : skip,
    )
  }
  return {
    appliedIds: [...totals.appliedIds, ...result.applied_credit_registration_ids],
    cancelledWithdrawnIds: [
      ...totals.cancelledWithdrawnIds,
      ...result.cancelled_withdrawn_credit_registration_ids,
    ],
    skipped: [...skipped.values()].toSorted((a, b) => b.count - a.count),
    notFoundCount: totals.notFoundCount + result.not_found_count,
  }
}

/** How a run of batches ended. */
type BulkRunOutcome =
  | { kind: "finished"; totals: BulkRunTotals; sentIds: string[] }
  /** A batch failed; `sentIds` are those of the batches before it, which went through. */
  | { kind: "failed"; totals: BulkRunTotals; sentIds: string[]; error: unknown }

interface RunInBatchesOptions {
  ids: readonly string[]
  /** Ids an earlier, stopped run already sent: skipped, so Continue never sends a row twice. */
  alreadySentIds?: ReadonlySet<string>
  /** Totals of that earlier run, carried on. */
  earlierTotals?: BulkRunTotals
  send: (batchIds: string[]) => Promise<AdminBulkTransitionResult>
  /** After each batch that went through, with how many of `ids` are sent in all. */
  onProgress?: (sentCount: number, totalCount: number) => void
}

/**
 * Sends `ids` in batches, one after another, and stops at the first batch that fails.
 *
 * A failed batch is all or nothing on the server, so every id in it counts as unsent and a later
 * run from the returned `sentIds` picks up exactly where this one stopped.
 */
export const runInBatches = async ({
  ids,
  alreadySentIds = new Set(),
  earlierTotals = EMPTY_TOTALS,
  send,
  onProgress,
}: RunInBatchesOptions): Promise<BulkRunOutcome> => {
  const sentIds = ids.filter((id) => alreadySentIds.has(id))
  let totals = earlierTotals
  const remaining = ids.filter((id) => !alreadySentIds.has(id))
  for (const batch of chunk(remaining, BULK_BATCH_SIZE)) {
    try {
      totals = addBatchResult(totals, await send(batch))
    } catch (error) {
      return { kind: "failed", totals, sentIds, error }
    }
    sentIds.push(...batch)
    onProgress?.(sentIds.length, ids.length)
  }
  return { kind: "finished", totals, sentIds }
}
