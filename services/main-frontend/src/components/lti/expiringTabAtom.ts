"use client"

import { atom } from "jotai"
import { atomWithStorage, createJSONStorage } from "jotai/utils"

/** Session storage, so the value belongs to the tab the platform opened and ends with it. */
export function expiringTabAtom<T extends object>(storageKey: string, lifetimeMs: number) {
  const storedAtom = atomWithStorage<(T & { expires_at: number }) | null>(
    storageKey,
    null,
    createJSONStorage(() => window.sessionStorage),
  )
  return atom(
    (get): T | null => {
      const stored = get(storedAtom)
      return stored && stored.expires_at > Date.now() ? stored : null
    },
    (_get, set, value: T | null) => {
      set(storedAtom, value && { ...value, expires_at: Date.now() + lifetimeMs })
    },
  )
}
