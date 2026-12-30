import { AnswerPreparations, prepareSlideAnswers } from "../answerPreparation"

const failure = () => new Error("not prepared")

/** Starts a request that is delivered, and returns its id with the promise. */
const startDelivered = (preparations: AnswerPreparations, timeoutMs?: number) => {
  let requestId = ""
  const prepared = preparations.prepare(
    (id) => {
      requestId = id
      return true
    },
    failure,
    timeoutMs,
  )
  return { prepared, requestId }
}

describe("AnswerPreparations", () => {
  afterEach(() => {
    jest.useRealTimers()
  })

  it("allows no upload while nothing is being prepared", () => {
    expect(new AnswerPreparations().takeUploadAllowance()).toBe(false)
  })

  it("allows one upload per request, and none once it is settled", async () => {
    const preparations = new AnswerPreparations()
    const { prepared, requestId } = startDelivered(preparations)

    expect(preparations.takeUploadAllowance()).toBe(true)
    expect(preparations.takeUploadAllowance()).toBe(false)

    preparations.settle(requestId, null)
    await expect(prepared).resolves.toBeUndefined()
    expect(preparations.takeUploadAllowance()).toBe(false)
  })

  it("takes back an unspent allowance when a request ends", async () => {
    const preparations = new AnswerPreparations()
    const { prepared, requestId } = startDelivered(preparations)

    preparations.settle(requestId, null)
    await prepared

    expect(preparations.takeUploadAllowance()).toBe(false)
  })

  it("joins a request already running instead of sending another, so allowances do not pool", async () => {
    const preparations = new AnswerPreparations()
    const post = jest.fn((_requestId: string) => true)
    const first = preparations.prepare(post, failure)
    const second = preparations.prepare(post, failure)

    expect(post).toHaveBeenCalledTimes(1)
    expect(preparations.takeUploadAllowance()).toBe(true)
    expect(preparations.takeUploadAllowance()).toBe(false)

    preparations.settle(post.mock.calls[0]?.[0] ?? "", null)
    await expect(first).resolves.toBeUndefined()
    await expect(second).resolves.toBeUndefined()
  })

  it("sends a new request once the previous one has ended", async () => {
    const preparations = new AnswerPreparations()
    const first = startDelivered(preparations)
    preparations.settle(first.requestId, null)
    await first.prepared

    const second = startDelivered(preparations)

    expect(second.requestId).not.toBe(first.requestId)
    expect(preparations.takeUploadAllowance()).toBe(true)
  })

  it("fails at once, with no allowance left, when the iframe is not connected", async () => {
    const preparations = new AnswerPreparations()

    await expect(preparations.prepare(() => false, failure)).rejects.toThrow("not prepared")
    expect(preparations.takeUploadAllowance()).toBe(false)
  })

  it("rejects with the iframe's reason", async () => {
    const preparations = new AnswerPreparations()
    const { prepared, requestId } = startDelivered(preparations)

    preparations.settle(requestId, new Error("storage full"))

    await expect(prepared).rejects.toThrow("storage full")
  })

  it("ignores a reply to a request it did not make, or already settled", async () => {
    const preparations = new AnswerPreparations()
    const { prepared, requestId } = startDelivered(preparations)

    preparations.settle("unknown", new Error("ignored"))
    preparations.settle(requestId, null)
    preparations.settle(requestId, new Error("too late"))

    await expect(prepared).resolves.toBeUndefined()
  })

  it("ignores a late reply to an earlier request once a newer one runs", async () => {
    const preparations = new AnswerPreparations()
    const first = startDelivered(preparations, 1000)
    preparations.fail(new Error("reloaded"))
    await expect(first.prepared).rejects.toThrow("reloaded")
    const second = startDelivered(preparations)

    preparations.settle(first.requestId, null)

    expect(preparations.takeUploadAllowance()).toBe(true)
    preparations.settle(second.requestId, null)
    await expect(second.prepared).resolves.toBeUndefined()
  })

  it("fails a request the iframe does not answer in time, and its allowance with it", async () => {
    jest.useFakeTimers()
    const preparations = new AnswerPreparations()
    const { prepared } = startDelivered(preparations, 1000)

    jest.advanceTimersByTime(1000)

    await expect(prepared).rejects.toThrow("not prepared")
    expect(preparations.takeUploadAllowance()).toBe(false)
  })

  it("does not time out a request that was answered", async () => {
    jest.useFakeTimers()
    const preparations = new AnswerPreparations()
    const { prepared, requestId } = startDelivered(preparations, 1000)
    preparations.settle(requestId, null)

    jest.advanceTimersByTime(1000)

    await expect(prepared).resolves.toBeUndefined()
  })

  it("fails the running request when the iframe reloads or goes away", async () => {
    const preparations = new AnswerPreparations()
    const { prepared } = startDelivered(preparations)

    preparations.fail(new Error("gone"))

    await expect(prepared).rejects.toThrow("gone")
    expect(preparations.takeUploadAllowance()).toBe(false)
  })
})

const answer = (files: string[]) => ({ data: null, valid: true, files })
const missing = () => new Error("missing")

describe("prepareSlideAnswers", () => {
  it("prepares only the tasks that ask for it, keeping the others' latest answers", async () => {
    const prepare = jest.fn(() => Promise.resolve(answer(["prepared"])))
    const latest = new Map([
      ["a", answer(["old"])],
      ["b", answer(["quiz"])],
    ])

    const answers = await prepareSlideAnswers(
      [
        { id: "a", prepares_answers: true },
        { id: "b", prepares_answers: false },
      ],
      (taskId) => (taskId === "a" ? { prepareAnswer: prepare } : undefined),
      () => latest,
      missing,
    )

    expect(prepare).toHaveBeenCalledTimes(1)
    expect(answers.get("a")?.files).toEqual(["prepared"])
    expect(answers.get("b")?.files).toEqual(["quiz"])
    expect(latest.get("a")?.files).toEqual(["old"])
  })

  it("keeps the latest answer when a task prepared nothing new", async () => {
    const answers = await prepareSlideAnswers(
      [{ id: "a", prepares_answers: true }],
      () => ({ prepareAnswer: () => Promise.resolve(null) }),
      () => new Map([["a", answer(["old"])]]),
      missing,
    )

    expect(answers.get("a")?.files).toEqual(["old"])
  })

  it("waits for every task before rejecting with the first failure", async () => {
    const second = Promise.withResolvers<null>()
    let settled = false
    const prepared = prepareSlideAnswers(
      [
        { id: "a", prepares_answers: true },
        { id: "b", prepares_answers: true },
      ],
      (taskId) => ({
        prepareAnswer: () =>
          taskId === "a" ? Promise.reject(new Error("upload failed")) : second.promise,
      }),
      () => new Map(),
      missing,
    ).finally(() => {
      settled = true
    })
    await Promise.resolve()
    await Promise.resolve()
    expect(settled).toBe(false)

    second.resolve(null)

    await expect(prepared).rejects.toThrow("upload failed")
  })

  it("fails a preparing task that shows no iframe", async () => {
    await expect(
      prepareSlideAnswers(
        [{ id: "a", prepares_answers: true }],
        () => undefined,
        () => new Map(),
        missing,
      ),
    ).rejects.toThrow("missing")
  })
})
