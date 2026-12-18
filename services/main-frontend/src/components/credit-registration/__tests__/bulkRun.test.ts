import type { AdminBulkTransitionResult } from "@/generated/api/types.generated"

import { addBatchResult, EMPTY_TOTALS, runInBatches } from "../admin/bulkRun"

const ids = (count: number, prefix = "id") =>
  Array.from({ length: count }, (_, index) => `${prefix}-${index}`)

/** A result that applies every id but those named as skipped. */
const resultFor = (
  batchIds: string[],
  skippedIds: string[] = [],
  refusal: AdminBulkTransitionResult["skipped"][number]["refusal"] = "no_standing_press",
): AdminBulkTransitionResult => ({
  applied_count: batchIds.length - skippedIds.length,
  applied_credit_registration_ids: batchIds.filter((id) => !skippedIds.includes(id)),
  cancelled_withdrawn_credit_registration_ids: [],
  skipped:
    skippedIds.length > 0
      ? [{ refusal, count: skippedIds.length, credit_registration_ids: skippedIds }]
      : [],
  not_found_count: 0,
  max_rows_per_call: 500,
  is_dry_run: false,
})

describe("adding up the batches", () => {
  test("merges skips by refusal, most skipped first", () => {
    const first = addBatchResult(EMPTY_TOTALS, resultFor(["a", "b"], ["b"], "submission_uncertain"))
    const totals = addBatchResult(first, {
      ...resultFor(["c", "d", "e"], ["d", "e"], "no_standing_press"),
      not_found_count: 1,
    })
    expect(totals.appliedIds).toEqual(["a", "c"])
    expect(totals.notFoundCount).toBe(1)
    expect(totals.skipped.map((skip) => [skip.refusal, skip.count])).toEqual([
      ["no_standing_press", 2],
      ["submission_uncertain", 1],
    ])
  })

  test("sums the same refusal across batches", () => {
    const totals = addBatchResult(
      addBatchResult(EMPTY_TOTALS, resultFor(["a"], ["a"])),
      resultFor(["b"], ["b"]),
    )
    expect(totals.skipped).toEqual([
      { refusal: "no_standing_press", count: 2, credit_registration_ids: ["a", "b"] },
    ])
  })
})

describe("running the batches", () => {
  test("sends every batch in turn and reports progress after each", async () => {
    const send = jest.fn((batch: string[]) => Promise.resolve(resultFor(batch)))
    const progress: [number, number][] = []
    const outcome = await runInBatches({
      ids: ids(1200),
      send,
      onProgress: (sent, total) => progress.push([sent, total]),
    })
    expect(send).toHaveBeenCalledTimes(3)
    expect(progress).toEqual([
      [500, 1200],
      [1000, 1200],
      [1200, 1200],
    ])
    expect(outcome.kind).toBe("finished")
    expect(outcome.totals.appliedIds).toHaveLength(1200)
  })

  test("stops at a failed batch and keeps what the earlier ones did", async () => {
    const error = new Error("Gateway timeout")
    const send = jest
      .fn<Promise<AdminBulkTransitionResult>, [string[]]>()
      .mockImplementationOnce((batch) => Promise.resolve(resultFor(batch)))
      .mockRejectedValueOnce(error)
    const outcome = await runInBatches({ ids: ids(1200), send })
    expect(send).toHaveBeenCalledTimes(2)
    expect(outcome).toMatchObject({ kind: "failed", error })
    expect(outcome.sentIds).toHaveLength(500)
    expect(outcome.totals.appliedIds).toHaveLength(500)
  })

  test("continues from where it stopped without sending a row twice", async () => {
    const all = ids(1200)
    const failing = jest
      .fn<Promise<AdminBulkTransitionResult>, [string[]]>()
      .mockImplementationOnce((batch) => Promise.resolve(resultFor(batch)))
      .mockRejectedValueOnce(new Error("Gateway timeout"))
    const stopped = await runInBatches({ ids: all, send: failing })

    const send = jest.fn((batch: string[]) => Promise.resolve(resultFor(batch)))
    const progress: number[] = []
    const continued = await runInBatches({
      ids: all,
      alreadySentIds: new Set(stopped.sentIds),
      earlierTotals: stopped.totals,
      send,
      onProgress: (sent) => progress.push(sent),
    })

    const sentAgain = send.mock.calls.flatMap(([batch]) => batch)
    expect(sentAgain).toHaveLength(700)
    expect(sentAgain.some((id) => stopped.sentIds.includes(id))).toBe(false)
    expect(progress).toEqual([1000, 1200])
    expect(continued.kind).toBe("finished")
    expect(new Set(continued.totals.appliedIds)).toEqual(new Set(all))
  })
})
