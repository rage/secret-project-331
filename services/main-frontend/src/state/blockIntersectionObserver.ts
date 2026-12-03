import { atom } from "jotai"
import { v4 } from "uuid"

import { updateBlockStatus } from "@/generated/api/sdk.generated"
import { sendWithBeacon } from "@/shared-module/common/utils/sendWithBeacon"

interface ActiveBlock {
  pageId: string
  startedAt: number
}

interface BlockViewStatus {
  read_units: number
  last_seen: string
}

interface PendingBatch {
  batch_id: string
  statuses: Record<string, BlockViewStatus>
}

export const SendBlockStatuses = async (
  pageId: string,
  statuses: Record<string, BlockViewStatus>,
  batch_id: string,
  keepalive = false,
) => {
  return await updateBlockStatus({
    path: {
      page_id: pageId,
    },
    body: {
      block_statuses: statuses,
      batch_id,
    },
    keepalive,
  })
}

interface BlockTracker {
  observer: IntersectionObserver
  unregister: (clientId: string) => void
}

export const blockIntersectionObserverAtom = atom<BlockTracker | null>(null)

blockIntersectionObserverAtom.onMount = (setAtom) => {
  const visibleBlocks = new Set<string>()
  const activeBlocks = new Map<string, ActiveBlock>()
  const viewStatuses = new Map<string, Record<string, BlockViewStatus>>()
  const inFlightBatches = new Map<string, PendingBatch[]>()
  const sendingBatches = new Set<string>()

  const startTime = (clientId: string, pageId: string) => {
    if (activeBlocks.has(clientId)) {
      return
    }

    activeBlocks.set(clientId, {
      pageId,
      startedAt: performance.now(),
    })
  }

  const updateTime = (clientId: string, stop = false) => {
    const active = activeBlocks.get(clientId)
    if (!active) {
      return
    }

    const now = performance.now()
    const timestamp = new Date().toISOString()

    const pageStatuses = viewStatuses.get(active.pageId) ?? {}

    const status = (pageStatuses[clientId] ??= {
      read_units: 0,
      last_seen: timestamp,
    })

    status.read_units += (now - active.startedAt) / 1000
    status.last_seen = timestamp

    viewStatuses.set(active.pageId, pageStatuses)

    if (stop) {
      activeBlocks.delete(clientId)
    } else {
      active.startedAt = now
    }
  }

  const addPendingBatch = (pageId: string, batch: PendingBatch) => {
    const batches = inFlightBatches.get(pageId) ?? []
    batches.push(batch)
    inFlightBatches.set(pageId, batches)
  }

  const removePendingBatch = (pageId: string, batchId: string) => {
    const batches = inFlightBatches.get(pageId) ?? []
    const remaining = batches.filter((batch) => batch.batch_id !== batchId)

    if (remaining.length > 0) {
      inFlightBatches.set(pageId, remaining)
    } else {
      inFlightBatches.delete(pageId)
    }
  }

  const flushStatuses = () => {
    activeBlocks.forEach((_value, clientId) => {
      updateTime(clientId)
    })

    for (const [pageId, statuses] of viewStatuses) {
      addPendingBatch(pageId, {
        batch_id: v4(),
        statuses,
      })

      viewStatuses.delete(pageId)
    }

    for (const [pageId, batches] of inFlightBatches) {
      batches.forEach((batch) => {
        sendBatch(pageId, batch)
      })
    }
  }

  const flushOnPageExit = () => {
    activeBlocks.forEach((_value, clientId) => {
      updateTime(clientId, true)
    })

    for (const [pageId, statuses] of viewStatuses) {
      addPendingBatch(pageId, {
        batch_id: v4(),
        statuses,
      })

      viewStatuses.delete(pageId)
    }

    for (const [pageId, batches] of inFlightBatches) {
      batches.forEach((batch) => {
        sendExitBatch(pageId, batch)
      })
    }
  }

  const sendBatch = async (pageId: string, batch: PendingBatch) => {
    if (sendingBatches.has(batch.batch_id)) {
      return
    }

    sendingBatches.add(batch.batch_id)

    try {
      await SendBlockStatuses(pageId, batch.statuses, batch.batch_id)
      removePendingBatch(pageId, batch.batch_id)
    } catch (error) {
      console.error("Failed to send block statuses", error)
    } finally {
      sendingBatches.delete(batch.batch_id)
    }
  }

  const sendExitBatch = (pageId: string, batch: PendingBatch) => {
    const body = JSON.stringify({
      block_statuses: batch.statuses,
      batch_id: batch.batch_id,
    })

    const url = `/api/v0/main-frontend/pages/${pageId}/update-block-status`

    if (sendWithBeacon(url, body)) {
      return
    }

    SendBlockStatuses(pageId, batch.statuses, batch.batch_id, true)
      .then(() => {
        removePendingBatch(pageId, batch.batch_id)
      })
      .catch(() => {})
  }

  const unregister = (clientId: string) => {
    visibleBlocks.delete(clientId)
    updateTime(clientId, true)
  }

  const handleVisibilityChange = () => {
    if (document.hidden) {
      visibleBlocks.forEach((id) => updateTime(id, true))
      flushStatuses()
    } else {
      visibleBlocks.forEach((id) => {
        // oxlint-disable-next-line unicorn/prefer-query-selector -- id is a raw UUID; querySelector("#"+id) may throw, getElementById is safe
        const element = document.getElementById(id)
        const pageId = element?.getAttribute("data-page-id")

        if (pageId) {
          startTime(id, pageId)
        }
      })
    }
  }

  const intersectionCallback: IntersectionObserverCallback = (entries) => {
    entries.forEach((entry) => {
      const element = entry.target
      const clientId = element.id

      if (entry.isIntersecting && !document.hidden) {
        const pageId = element.getAttribute("data-page-id")
        if (!pageId) {
          return
        }

        visibleBlocks.add(clientId)
        startTime(clientId, pageId)
      } else {
        visibleBlocks.delete(clientId)
        updateTime(clientId, true)
      }
    })
  }

  const observer = new IntersectionObserver(intersectionCallback, {
    root: null,
    rootMargin: "0px",
    threshold: 0.5,
  })

  const interval = window.setInterval(() => {
    flushStatuses()
  }, 60_000)

  document.addEventListener("visibilitychange", handleVisibilityChange)
  window.addEventListener("pagehide", flushOnPageExit)

  setAtom({ observer, unregister })

  return () => {
    flushOnPageExit()

    observer.disconnect()
    window.clearInterval(interval)

    document.removeEventListener("visibilitychange", handleVisibilityChange)
    window.removeEventListener("pagehide", flushOnPageExit)

    setAtom(null)
  }
}
