import { describe, expect, it } from "vitest"

import { createSlotLimiter } from "./slotLimiter"

function deferred() {
  let resolve!: () => void
  const promise = new Promise<void>((r) => {
    resolve = r
  })
  return { promise, resolve }
}

describe("createSlotLimiter", () => {
  it("starts a waiting task once a slot frees, in order", async () => {
    const withSlot = createSlotLimiter(1)
    const first = deferred()
    const started: number[] = []
    const runs = [1, 2, 3].map((n) =>
      withSlot(async () => {
        started.push(n)
        if (n === 1) {
          await first.promise
        }
      }),
    )
    await Promise.resolve()
    expect(started).toEqual([1])

    first.resolve()
    await Promise.all(runs)
    expect(started).toEqual([1, 2, 3])
  })

  it("drops an aborted waiter without taking its slot", async () => {
    const withSlot = createSlotLimiter(1)
    const first = deferred()
    const running = withSlot(() => first.promise)
    const controller = new AbortController()
    const aborted = withSlot(() => Promise.resolve("ran"), controller.signal)
    const next = withSlot(() => Promise.resolve("next"))

    controller.abort(new Error("gave up"))
    await expect(aborted).rejects.toThrow("gave up")
    first.resolve()
    await running
    await expect(next).resolves.toBe("next")
  })
})
