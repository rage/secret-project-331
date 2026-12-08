import { useState } from "react"

import { PasteError, type PasteLink } from "@/util/paste"

/** Why the last attempt failed, as the host worded it; empty when it gave no reason. */
export interface PasteFailure {
  /** Which action failed, which decides the heading. */
  action: "create" | "remove"
  reason: string
  retryAfterSeconds: number | null
}

/** The student's share link and what was last done with it. */
export interface PasteLinkControls {
  link: PasteLink | null
  isBusy: boolean
  wasRemoved: boolean
  failure: PasteFailure | null
  create: () => Promise<void>
  remove: () => Promise<void>
}

function failureOf(action: PasteFailure["action"], error: unknown): PasteFailure {
  return {
    action,
    reason: error instanceof Error ? error.message : "",
    retryAfterSeconds: error instanceof PasteError ? error.retryAfterSeconds : null,
  }
}

/**
 * The share link made through `createPaste`. Owned above the views that show it, which come and go
 * with test runs and edits while the link stays live.
 *
 * @param sharedAnswer Identifies what a link shares; when it changes, the link and its outcome are
 *   forgotten, since they belong to the answer shown before.
 */
export function usePasteLink(
  createPaste: () => Promise<PasteLink>,
  removePaste: (pasteId: string) => Promise<void>,
  sharedAnswer: string | null = null,
): PasteLinkControls {
  const [isBusy, setIsBusy] = useState(false)
  const [link, setLink] = useState<PasteLink | null>(null)
  const [wasRemoved, setWasRemoved] = useState(false)
  const [failure, setFailure] = useState<PasteFailure | null>(null)
  const [linkedAnswer, setLinkedAnswer] = useState(sharedAnswer)
  if (linkedAnswer !== sharedAnswer) {
    setLinkedAnswer(sharedAnswer)
    setLink(null)
    setWasRemoved(false)
    setFailure(null)
  }

  const create = async () => {
    setIsBusy(true)
    setFailure(null)
    setWasRemoved(false)
    try {
      setLink(await createPaste())
    } catch (error) {
      setFailure(failureOf("create", error))
    } finally {
      setIsBusy(false)
    }
  }

  const remove = async () => {
    if (link === null) {
      return
    }
    setIsBusy(true)
    setFailure(null)
    try {
      await removePaste(link.pasteId)
      setLink(null)
      setWasRemoved(true)
    } catch (error) {
      setFailure(failureOf("remove", error))
    } finally {
      setIsBusy(false)
    }
  }

  return { link, isBusy, wasRemoved, failure, create, remove }
}
