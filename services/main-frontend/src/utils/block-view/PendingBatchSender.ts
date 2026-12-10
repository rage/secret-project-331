import { updateBlockStatus } from "@/generated/course-material-api/sdk.generated"
import type {
  BlockStatusUpdate,
  BlockViewStatus,
} from "@/generated/course-material-api/types.generated"
import { sendWithBeacon } from "@/shared-module/common/utils/sendWithBeacon"

export const sendBlockStatuses = async (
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

export class PendingBatchSender {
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

  private removePendingBatch = (pageId: string, idempotencyKey: string): void => {
    const batches = this.pageIdToInFlightBatches.get(pageId) ?? []
    const remaining = batches.filter((batch) => batch.idempotency_key !== idempotencyKey)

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
