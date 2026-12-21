"use client"

import React, { createContext, useCallback, useContext, useMemo, useState } from "react"

import type { ActionResult } from "./AdminTransitionBlock"

interface AttentionRowResults {
  results: ReadonlyMap<string, ActionResult>
  setResult: (creditRegistrationId: string, result: ActionResult) => void
}

const AttentionRowResultsContext = createContext<AttentionRowResults | null>(null)

/**
 * Holds the last action result of each Needs attention row, by credit registration id. A long
 * table unmounts the rows scrolled away from, and a result kept in the row would go with it.
 */
export const AttentionRowResultsProvider: React.FC<React.PropsWithChildren> = ({ children }) => {
  const [results, setResults] = useState<ReadonlyMap<string, ActionResult>>(new Map())
  const setResult = useCallback(
    (creditRegistrationId: string, result: ActionResult) =>
      setResults((current) => new Map(current).set(creditRegistrationId, result)),
    [],
  )
  const value = useMemo(() => ({ results, setResult }), [results, setResult])
  return (
    <AttentionRowResultsContext.Provider value={value}>
      {children}
    </AttentionRowResultsContext.Provider>
  )
}

/** One row's last action result and its setter; needs an `AttentionRowResultsProvider` above. */
export const useAttentionRowResult = (
  creditRegistrationId: string,
): [ActionResult | null, (result: ActionResult) => void] => {
  const context = useContext(AttentionRowResultsContext)
  if (context === null) {
    throw new Error("useAttentionRowResult needs an AttentionRowResultsProvider")
  }
  const { results, setResult } = context
  return [
    results.get(creditRegistrationId) ?? null,
    (result) => setResult(creditRegistrationId, result),
  ]
}
