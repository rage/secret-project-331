import { atom } from "jotai"
import { v4 } from "uuid"

import { BlockTimeTracker } from "@/utils/block-view/BlockTimeTracker"
import { PendingBatchSender } from "@/utils/block-view/PendingBatchSender"

interface BlockTracker {
  observeBlock: (element: Element) => void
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

  const observeBlock = (element: Element) => {
    observer.observe(element)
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

  setAtom({ observeBlock, unobserveBlock, clearAllBatches })

  return () => {
    flushOnPageExit()

    observer.disconnect()
    window.clearInterval(interval)

    document.removeEventListener("visibilitychange", handleVisibilityChange)
    window.removeEventListener("pagehide", flushOnPageExit)

    setAtom(null)
  }
}
