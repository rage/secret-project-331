"use client"

import { useCallback, useEffect, useRef, useState } from "react"

import type { AdminBulkTransitionResult } from "@/generated/api/types.generated"

import type { BulkRunTotals } from "./bulkRun"
import { EMPTY_TOTALS, runInBatches } from "./bulkRun"

/** Where a bulk run is. */
export type BulkRunState =
  | { kind: "idle" }
  | { kind: "running"; sentCount: number; totalCount: number }
  | { kind: "finished"; totalCount: number; totals: BulkRunTotals }
  | {
      kind: "stopped"
      sentCount: number
      totalCount: number
      totals: BulkRunTotals
      error: unknown
    }

const IDLE: BulkRunState = { kind: "idle" }

/**
 * Runs one action over many ids, a batch at a time, and keeps the browser from leaving mid-run.
 *
 * After a failed batch, `continueRun` sends only the ids not sent yet, adding to the same totals.
 */
export const useBulkRun = (send: (batchIds: string[]) => Promise<AdminBulkTransitionResult>) => {
  const [state, setState] = useState<BulkRunState>(IDLE)
  const sentIdsRef = useRef<ReadonlySet<string>>(new Set())
  const idsRef = useRef<readonly string[]>([])

  const isRunning = state.kind === "running"
  useEffect(() => {
    if (!isRunning) {
      return
    }
    const warn = (event: BeforeUnloadEvent) => {
      event.preventDefault()
    }
    window.addEventListener("beforeunload", warn)
    return () => window.removeEventListener("beforeunload", warn)
  }, [isRunning])

  const run = useCallback(
    async (ids: readonly string[], earlierTotals: BulkRunTotals) => {
      idsRef.current = ids
      const alreadySentIds = sentIdsRef.current
      setState({ kind: "running", sentCount: alreadySentIds.size, totalCount: ids.length })
      const outcome = await runInBatches({
        ids,
        alreadySentIds,
        earlierTotals,
        send,
        onProgress: (sentCount, totalCount) => setState({ kind: "running", sentCount, totalCount }),
      })
      sentIdsRef.current = new Set(outcome.sentIds)
      setState(
        outcome.kind === "finished"
          ? { kind: "finished", totalCount: ids.length, totals: outcome.totals }
          : {
              kind: "stopped",
              sentCount: outcome.sentIds.length,
              totalCount: ids.length,
              totals: outcome.totals,
              error: outcome.error,
            },
      )
      return outcome
    },
    [send],
  )

  const start = useCallback(
    (ids: readonly string[]) => {
      sentIdsRef.current = new Set()
      return run(ids, EMPTY_TOTALS)
    },
    [run],
  )

  const continueRun = useCallback(() => {
    if (state.kind !== "stopped") {
      return Promise.resolve(null)
    }
    return run(idsRef.current, state.totals)
  }, [run, state])

  const reset = useCallback(() => {
    sentIdsRef.current = new Set()
    setState(IDLE)
  }, [])

  return { state, start, continueRun, reset }
}
