import type { BlockViewStatus } from "@/generated/course-material-api/types.generated"

interface ActiveBlock {
  pageId: string
  startedAt: number
}
/**
 * A class that keeps track of active content blocks and their viewing time. Active blocks are blocks that have their timers on.
 * Viewstatuses have all blocks and their statuses per page.
 */
export class BlockTimeTracker {
  #blockIdToActiveBlock = new Map<string, ActiveBlock>()
  #pageIdToViewStatuses = new Map<string, Record<string, BlockViewStatus>>()

  /**
   * Gets the content blocks with actively running timers
   */
  public get blockIdToActiveBlock(): Map<string, ActiveBlock> {
    return this.#blockIdToActiveBlock
  }

  /**
   * Gets the all the block view statuses per page
   */
  public get pageIdToViewStatuses(): Map<string, Record<string, BlockViewStatus>> {
    return this.#pageIdToViewStatuses
  }

  public startTime = (clientId: string, pageId: string) => {
    if (this.#blockIdToActiveBlock.has(clientId)) {
      return
    }

    this.#blockIdToActiveBlock.set(clientId, {
      pageId,
      startedAt: performance.now(),
    })
  }

  public updateTime = (clientId: string) => {
    const active = this.#blockIdToActiveBlock.get(clientId)
    if (!active) {
      return
    }

    const now = performance.now()
    const timestamp = new Date().toISOString()

    const pageStatuses = this.#pageIdToViewStatuses.get(active.pageId) ?? {}

    const status = (pageStatuses[clientId] ??= {
      read_units: 0,
      last_seen: timestamp,
    })

    status.read_units += (now - active.startedAt) / 1000
    status.last_seen = timestamp

    this.#pageIdToViewStatuses.set(active.pageId, pageStatuses)

    active.startedAt = now
  }

  public stopTime = (clientId: string) => {
    this.updateTime(clientId)
    this.#blockIdToActiveBlock.delete(clientId)
  }
}
