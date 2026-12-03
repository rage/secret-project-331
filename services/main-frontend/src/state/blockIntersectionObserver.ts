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
  const inFlightBatches = new Map<string, PendingBatch>()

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

  const unregister = (clientId: string) => {
    visibleBlocks.delete(clientId)
    updateTime(clientId, true)
  }

  const flushStatuses = async () => {
    activeBlocks.forEach((_value, clientId) => {
      updateTime(clientId)
    })

    const pageIds = new Set([...viewStatuses.keys(), ...inFlightBatches.keys()])

    for (const pageId of pageIds) {
      let batch = inFlightBatches.get(pageId)

      if (!batch) {
        const statuses = viewStatuses.get(pageId)
        if (!statuses) {
          continue
        }

        batch = {
          batch_id: v4(),
          statuses,
        }

        inFlightBatches.set(pageId, batch)
        viewStatuses.delete(pageId)
      }

      try {
        await SendBlockStatuses(pageId, batch.statuses, batch.batch_id)
        if (inFlightBatches.get(pageId) === batch) {
          inFlightBatches.delete(pageId)
        }
      } catch (error) {
        console.error("Failed to send block statuses", error)
      }
    }
  }

  const flushOnPageExit = () => {
    activeBlocks.forEach((_value, clientId) => {
      updateTime(clientId, true)
    })

    const pageIds = new Set([...viewStatuses.keys(), ...inFlightBatches.keys()])

    for (const pageId of pageIds) {
      const existingBatch = inFlightBatches.get(pageId)
      const statuses = viewStatuses.get(pageId)

      if (existingBatch) {
        sendExitBatch(pageId, existingBatch)
      }

      if (statuses) {
        const newBatch = {
          batch_id: v4(),
          statuses,
        }

        viewStatuses.delete(pageId)

        if (!existingBatch) {
          inFlightBatches.set(pageId, newBatch)
        }

        sendExitBatch(pageId, newBatch)
      }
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
        if (inFlightBatches.get(pageId)?.batch_id === batch.batch_id) {
          inFlightBatches.delete(pageId)
        }
      })
      .catch(() => {})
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
