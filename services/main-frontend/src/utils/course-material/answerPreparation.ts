import type { CapturedExerciseTaskAnswer } from "./exerciseTaskAnswer"

/** Generous: packing and uploading a large answer over a slow connection takes a while. */
export const PREPARE_ANSWER_TIMEOUT_MS = 2 * 60 * 1000

interface PendingPreparation {
  requestId: string
  promise: Promise<void>
  settle: (error: Error | null) => void
  /** The one upload this request lets the iframe make; spent by its first `file-upload`. */
  isUploadAllowed: boolean
}

/**
 * The `prepare-answer` request an answer iframe has not replied to yet, and the upload it allows.
 * One request runs at a time and allows one `file-upload`; outside a request the iframe may not
 * upload. The server's answer upload limit is what bounds an iframe that keeps asking for pastes.
 */
export class AnswerPreparations {
  private pending: PendingPreparation | null = null

  /**
   * Sends a request with `post`, or joins the running one. Resolves when the iframe replies;
   * rejects with its reason, with `failure()` when `post` reports no connected iframe, or after
   * `timeoutMs`.
   */
  public prepare(
    post: (requestId: string) => boolean,
    failure: () => Error,
    timeoutMs = PREPARE_ANSWER_TIMEOUT_MS,
  ): Promise<void> {
    if (this.pending) {
      return this.pending.promise
    }
    const requestId = crypto.randomUUID()
    const { promise, resolve, reject } = Promise.withResolvers<void>()
    const timeout = setTimeout(() => this.settle(requestId, failure()), timeoutMs)
    this.pending = {
      requestId,
      promise,
      isUploadAllowed: true,
      settle: (error) => {
        clearTimeout(timeout)
        if (this.pending?.requestId === requestId) {
          this.pending = null
        }
        if (error === null) {
          resolve()
        } else {
          reject(error)
        }
      },
    }
    if (!post(requestId)) {
      this.settle(requestId, failure())
    }
    return promise
  }

  /** Ends `requestId`, failed when `error` is set; ignores a request that is not running. */
  public settle(requestId: string, error: Error | null) {
    if (this.pending?.requestId === requestId) {
      this.pending.settle(error)
    }
  }

  /** Fails the running request, as when the iframe reloads or goes away and cannot reply. */
  public fail(error: Error) {
    this.pending?.settle(error)
  }

  /** Whether an upload may start now; spends the running request's allowance. */
  public takeUploadAllowance(): boolean {
    if (!this.pending?.isUploadAllowed) {
      return false
    }
    this.pending.isUploadAllowed = false
    return true
  }
}

/**
 * The slide's answers to store: tasks that `prepares_answers` as their iframes prepared them,
 * uploads included; the rest from `latest`, read after preparation so edits made meanwhile count.
 * Waits for every task so none is left mid-upload, then rejects with the first failure; a task
 * without a handle fails with `missing()`.
 */
export async function prepareSlideAnswers(
  tasks: readonly { id: string; prepares_answers: boolean }[],
  handleOf: (
    taskId: string,
  ) => { prepareAnswer: () => Promise<CapturedExerciseTaskAnswer | null> } | undefined,
  latest: () => ReadonlyMap<string, CapturedExerciseTaskAnswer>,
  missing: () => Error,
): Promise<Map<string, CapturedExerciseTaskAnswer>> {
  const preparing = tasks.filter((task) => task.prepares_answers)
  const outcomes = await Promise.allSettled(
    preparing.map((task) => handleOf(task.id)?.prepareAnswer() ?? Promise.reject(missing())),
  )
  const answers = new Map(latest())
  outcomes.forEach((outcome, index) => {
    if (outcome.status === "rejected") {
      throw outcome.reason
    }
    const taskId = preparing[index]?.id
    if (taskId !== undefined && outcome.value !== null) {
      answers.set(taskId, outcome.value)
    }
  })
  return answers
}
