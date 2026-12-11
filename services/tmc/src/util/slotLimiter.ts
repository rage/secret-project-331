/**
 * Runs tasks with at most `max` of them at once; the rest wait their turn in order.
 *
 * A waiting task whose `signal` aborts leaves the queue and rejects with the abort reason.
 */
export function createSlotLimiter(max: number) {
  let running = 0
  const waiting: (() => void)[] = []

  return async function withSlot<T>(task: () => Promise<T>, signal?: AbortSignal): Promise<T> {
    if (running >= max) {
      await new Promise<void>((resolve, reject) => {
        const onAbort = () => {
          waiting.splice(waiting.indexOf(start), 1)
          reject(signal?.reason)
        }
        const start = () => {
          signal?.removeEventListener("abort", onAbort)
          resolve()
        }
        waiting.push(start)
        signal?.addEventListener("abort", onAbort, { once: true })
      })
    } else {
      running++
    }
    try {
      return await task()
    } finally {
      // A freed slot passes straight to the next waiter, so `running` stays the same.
      const next = waiting.shift()
      if (next) {
        next()
      } else {
        running--
      }
    }
  }
}
