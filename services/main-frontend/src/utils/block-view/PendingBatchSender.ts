import { updateBlockStatus } from "@/generated/course-material-api/sdk.generated"
import type {
  BlockStatusUpdate,
  BlockViewStatus,
} from "@/generated/course-material-api/types.generated"
import { sendWithBeacon } from "@/shared-module/common/utils/sendWithBeacon"

/**
 * Handels sending page content block view statuses to the backend.
 * Failed batches are kept for retrying unless the server responds with a permanent error.
 */
export class PendingBatchSender {
  /// Stores pending block batches by page. Batches remain pending until successfully received or permanently rejected
  #pageIdToPendingBatches = new Map<string, BlockStatusUpdate[]>()
  /// Stores batch idemptency keys to prevent the same batch being sent multiple times simultaneously.
  #sendingBatchIdempotencyKeys = new Set<string>()

  public addPendingBatch = (pageId: string, batch: BlockStatusUpdate): void => {
    const pendingBatches = this.#pageIdToPendingBatches.get(pageId) ?? []
    pendingBatches.push(batch)
    this.#pageIdToPendingBatches.set(pageId, pendingBatches)
  }

  public sendPendingBatches = (): void => {
    for (const [pageId, batches] of this.#pageIdToPendingBatches) {
      batches.forEach((batch) => {
        this.sendBatch(pageId, batch)
      })
    }
  }

  public sendPendingBatchesBeacon = (): void => {
    for (const [pageId, batches] of this.#pageIdToPendingBatches) {
      batches.forEach((batch) => {
        this.sendExitBatch(pageId, batch)
      })
    }
  }

  public clearBatches = (): void => {
    this.#pageIdToPendingBatches.clear()
  }

  private removePendingBatch = (pageId: string, idempotencyKey: string): void => {
    const batches = this.#pageIdToPendingBatches.get(pageId) ?? []
    const remaining = batches.filter((batch) => batch.idempotency_key !== idempotencyKey)

    if (remaining.length > 0) {
      this.#pageIdToPendingBatches.set(pageId, remaining)
    } else {
      this.#pageIdToPendingBatches.delete(pageId)
    }
  }

  private sendBatch = async (pageId: string, batch: BlockStatusUpdate): Promise<void> => {
    /// Making sure a batch is not unnecessarily sent multiple times
    if (this.#sendingBatchIdempotencyKeys.has(batch.idempotency_key)) {
      return
    }

    this.#sendingBatchIdempotencyKeys.add(batch.idempotency_key)

    try {
      await this.sendBlockStatuses(pageId, batch.block_statuses, batch.idempotency_key)
      this.removePendingBatch(pageId, batch.idempotency_key)
    } catch (error) {
      console.error("Failed to send block statuses", error)
      if (this.isPermanentClientError(error)) {
        this.removePendingBatch(pageId, batch.idempotency_key)
      }
    } finally {
      this.#sendingBatchIdempotencyKeys.delete(batch.idempotency_key)
    }
  }

  private sendExitBatch = (pageId: string, batch: BlockStatusUpdate): void => {
    const body = JSON.stringify(batch)
    const url = `/api/v0/course-material/pages/${pageId}/update-block-status`

    if (sendWithBeacon(url, body)) {
      return
    }

    /// Goes here if sendBeacon is not available in the user's browser
    this.sendBlockStatuses(pageId, batch.block_statuses, batch.idempotency_key, true)
      .then(() => {
        this.removePendingBatch(pageId, batch.idempotency_key)
      })
      .catch(() => {})
  }

  private sendBlockStatuses = async (
    pageId: string,
    statuses: Record<string, BlockViewStatus>,
    idempotencyKey: string,
    keepalive = false,
  ) => {
    return await updateBlockStatus({
      path: {
        page_id: pageId,
      },
      body: {
        block_statuses: statuses,
        idempotency_key: idempotencyKey,
      },
      keepalive,
    })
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
