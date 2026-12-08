"use client"

import React, { createContext, useContext, useEffect, useMemo, useRef } from "react"

/**
 * Outcomes of saving unsaved edits. `INVALID`: the valid fields were saved, but at least one field
 * has an invalid value that stays unsaved until it is fixed. `CONFLICT`: someone else saved the form
 * first, and saving cannot succeed until the latest version is loaded.
 */
export const PENDING_SAVE_RESULT = {
  SAVED: "saved",
  INVALID: "invalid",
  FAILED: "failed",
  CONFLICT: "conflict",
} as const

const UNSAVED_RESULTS_WORST_FIRST = [
  PENDING_SAVE_RESULT.CONFLICT,
  PENDING_SAVE_RESULT.FAILED,
  PENDING_SAVE_RESULT.INVALID,
] as const

/** Outcome of saving unsaved edits; see `PENDING_SAVE_RESULT`. */
export type PendingSaveResult = (typeof PENDING_SAVE_RESULT)[keyof typeof PENDING_SAVE_RESULT]

/** Saves a form's unsaved edits now. */
type SavePendingEdits = () => Promise<PendingSaveResult>

interface PendingSaves {
  /** Saves the unsaved edits of every autosaving form on the plan's pages; the worst result wins. */
  saveAll: () => Promise<PendingSaveResult>
  register: (save: SavePendingEdits) => () => void
}

const PendingSavesContext = createContext<PendingSaves | null>(null)

/**
 * Lets code outside the plan's autosaving forms, such as the assistant applying a change, save
 * their unsaved edits first: a form with unsaved edits does not take in server changes, and its
 * next save would overwrite them.
 */
export function PendingSavesProvider({ children }: { children: React.ReactNode }) {
  const savesRef = useRef(new Set<SavePendingEdits>())
  const pendingSaves = useMemo<PendingSaves>(
    () => ({
      saveAll: async () => {
        const results = await Promise.all(Array.from(savesRef.current, (save) => save()))
        return (
          UNSAVED_RESULTS_WORST_FIRST.find((result) => results.includes(result)) ??
          PENDING_SAVE_RESULT.SAVED
        )
      },
      register: (save) => {
        savesRef.current.add(save)
        return () => {
          savesRef.current.delete(save)
        }
      },
    }),
    [],
  )
  return <PendingSavesContext value={pendingSaves}>{children}</PendingSavesContext>
}

/** The plan's pending saves, or null outside a plan page. */
export function usePendingSaves(): PendingSaves | null {
  return useContext(PendingSavesContext)
}

/** Includes `save` in `saveAll` while the calling form is mounted. */
export function useRegisterPendingSave(save: SavePendingEdits) {
  const pendingSaves = usePendingSaves()
  useEffect(() => pendingSaves?.register(save), [pendingSaves, save])
}
