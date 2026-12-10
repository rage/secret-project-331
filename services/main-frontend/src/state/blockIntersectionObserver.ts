import { atom } from "jotai"
import { v4 } from "uuid"

import { updateBlockStatus } from "@/generated/course-material-api/sdk.generated"
import type {
  BlockStatusUpdate,
  BlockViewStatus,
} from "@/generated/course-material-api/types.generated"
import { sendWithBeacon } from "@/shared-module/common/utils/sendWithBeacon"

interface ActiveBlock {
  pageId: string
  startedAt: number
}

export const sendBlockStatuses = async (
  pageId: string,
  statuses: Record<string, BlockViewStatus>,
  idempotency_key: string,
  keepalive = false,
) => {
  return await updateBlockStatus({
    path: {
      page_id: pageId,
    },
    body: {
      block_statuses: statuses,
      idempotency_key,
    },
    keepalive,
  })
}

class PendingBatchSender {
  private pageIdToInFlightBatches = new Map<string, BlockStatusUpdate[]>()
  private sendingBatchIdempotencyKeys = new Set<string>()

  public addPendingBatch = (pageId: string, batch: BlockStatusUpdate): void => {
    const batches = this.pageIdToInFlightBatches.get(pageId) ?? []
    batches.push(batch)
    this.pageIdToInFlightBatches.set(pageId, batches)
  }

  public sendPendingBatches = (): void => {
    for (const [pageId, batches] of this.pageIdToInFlightBatches) {
      batches.forEach((batch) => {
        this.sendBatch(pageId, batch)
      })
    }
  }

  public sendPendingBatchesBeacon = (): void => {
    for (const [pageId, batches] of this.pageIdToInFlightBatches) {
      batches.forEach((batch) => {
        this.sendExitBatch(pageId, batch)
      })
    }
  }

  public clearBatches = (): void => {
    this.pageIdToInFlightBatches.clear()
  }

  private removePendingBatch = (pageId: string, batchId: string): void => {
    const batches = this.pageIdToInFlightBatches.get(pageId) ?? []
    const remaining = batches.filter((batch) => batch.idempotency_key !== batchId)

    if (remaining.length > 0) {
      this.pageIdToInFlightBatches.set(pageId, remaining)
    } else {
      this.pageIdToInFlightBatches.delete(pageId)
    }
  }

  private sendBatch = async (pageId: string, batch: BlockStatusUpdate): Promise<void> => {
    if (this.sendingBatchIdempotencyKeys.has(batch.idempotency_key)) {
      return
    }

    this.sendingBatchIdempotencyKeys.add(batch.idempotency_key)

    try {
      await sendBlockStatuses(pageId, batch.block_statuses, batch.idempotency_key)
      this.removePendingBatch(pageId, batch.idempotency_key)
    } catch (error) {
      console.error("Failed to send block statuses", error)
      if (this.isPermanentClientError(error)) {
        this.sendingBatchIdempotencyKeys.delete(batch.idempotency_key)
      }
    } finally {
      this.sendingBatchIdempotencyKeys.delete(batch.idempotency_key)
    }
  }

  private sendExitBatch = (pageId: string, batch: BlockStatusUpdate): void => {
    const body = JSON.stringify(batch)
    const url = `/api/v0/course-material/pages/${pageId}/update-block-status`

    if (sendWithBeacon(url, body)) {
      return
    }

    sendBlockStatuses(pageId, batch.block_statuses, batch.idempotency_key, true)
      .then(() => {
        this.removePendingBatch(pageId, batch.idempotency_key)
      })
      .catch(() => {})
  }

  private isPermanentClientError = (error: unknown): boolean => {
    if (
      typeof error !== "object" ||
      error === null ||
      !("status" in error) ||
      typeof error.status !== "number"
    ) {
      return false
    }

    return error.status >= 400 && error.status < 500 && error.status !== 408 && error.status !== 429
  }
}

class BlockTimeTracker {
  public blockIdToActiveBlock = new Map<string, ActiveBlock>()
  public pageIdToViewStatuses = new Map<string, Record<string, BlockViewStatus>>()

  public startTime = (clientId: string, pageId: string) => {
    if (this.blockIdToActiveBlock.has(clientId)) {
      return
    }

    this.blockIdToActiveBlock.set(clientId, {
      pageId,
      startedAt: performance.now(),
    })
  }

  public updateTime = (clientId: string) => {
    const active = this.blockIdToActiveBlock.get(clientId)
    if (!active) {
      return
    }

    const now = performance.now()
    const timestamp = new Date().toISOString()

    const pageStatuses = this.pageIdToViewStatuses.get(active.pageId) ?? {}

    const status = (pageStatuses[clientId] ??= {
      read_units: 0,
      last_seen: timestamp,
    })

    status.read_units += (now - active.startedAt) / 1000
    status.last_seen = timestamp

    this.pageIdToViewStatuses.set(active.pageId, pageStatuses)

    active.startedAt = now
  }

  public stopTime = (clientId: string) => {
    this.updateTime(clientId)
    this.blockIdToActiveBlock.delete(clientId)
  }
}

interface BlockTracker {
  observer: IntersectionObserver
  unobserveBlock: (element: Element) => void
  clearAllBatches: () => void
}

export const blockIntersectionObserverAtom = atom<BlockTracker | null>(null)

blockIntersectionObserverAtom.onMount = (setAtom) => {
  const visibleBlocks = new Set<string>()
  const timeTracker = new BlockTimeTracker()
  const batchSender = new PendingBatchSender()

  const flushStatuses = () => {
    timeTracker.blockIdToActiveBlock.forEach((_value, clientId) => {
      timeTracker.updateTime(clientId)
    })

    for (const [pageId, statuses] of timeTracker.pageIdToViewStatuses) {
      batchSender.addPendingBatch(pageId, {
        idempotency_key: v4(),
        block_statuses: statuses,
      })

      timeTracker.pageIdToViewStatuses.delete(pageId)
    }

    batchSender.sendPendingBatches()
  }

  const flushOnPageExit = () => {
    timeTracker.blockIdToActiveBlock.forEach((_value, clientId) => {
      timeTracker.stopTime(clientId)
    })

    for (const [pageId, statuses] of timeTracker.pageIdToViewStatuses) {
      batchSender.addPendingBatch(pageId, {
        idempotency_key: v4(),
        block_statuses: statuses,
      })

      timeTracker.pageIdToViewStatuses.delete(pageId)
    }

    batchSender.sendPendingBatchesBeacon()
  }

  const unobserveBlock = (element: Element) => {
    observer.unobserve(element)
    visibleBlocks.delete(element.id)
    timeTracker.stopTime(element.id)
  }

  const clearAllBatches = () => {
    batchSender.clearBatches()
  }

  const handleVisibilityChange = () => {
    if (document.hidden) {
      visibleBlocks.forEach((id) => {
        timeTracker.stopTime(id)
      })
      flushStatuses()
    } else {
      visibleBlocks.forEach((id) => {
        // oxlint-disable-next-line unicorn/prefer-query-selector -- id is a raw UUID; querySelector("#"+id) may throw, getElementById is safe
        const element = document.getElementById(id)
        const pageId = element?.getAttribute("data-page-id")

        if (pageId) {
          timeTracker.startTime(id, pageId)
        }
      })
    }
  }

  const intersectionCallback: IntersectionObserverCallback = (entries) => {
    entries.forEach((entry) => {
      const element = entry.target
      const clientId = element.id

      if (entry.isIntersecting) {
        visibleBlocks.add(clientId)
        if (!document.hidden) {
          const pageId = element.getAttribute("data-page-id")
          if (!pageId) {
            return
          }
          timeTracker.startTime(clientId, pageId)
        }
      } else {
        visibleBlocks.delete(clientId)
        timeTracker.stopTime(clientId)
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

  setAtom({ observer, unobserveBlock, clearAllBatches })

  return () => {
    flushOnPageExit()

    observer.disconnect()
    window.clearInterval(interval)

    document.removeEventListener("visibilitychange", handleVisibilityChange)
    window.removeEventListener("pagehide", flushOnPageExit)

    setAtom(null)
  }
}
