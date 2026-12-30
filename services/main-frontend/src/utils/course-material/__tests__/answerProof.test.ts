import type { AnswerChallenge } from "@/generated/course-material-api/types.generated"
import { zAnswerChallenge } from "@/generated/course-material-api/zod.generated"
import { AppApiError } from "@/shared-module/common/errors/AppApiError"

import {
  ANSWER_PROOF_HEADER,
  AnswerProofOutOfTimeError,
  AnswerProofSolver,
  sendWithAnswerProof,
  uploadWithAnswerProof,
} from "../answerProof"

jest.mock("altcha", () => ({}))
jest.mock("altcha/lib", () => ({
  solveChallengeWorkers: jest.fn(() => Promise.resolve({ counter: 7, derivedKey: "ab" })),
}))

const challengeFor = (
  nonce: string,
  overrides: Partial<AnswerChallenge> = {},
): AnswerChallenge => ({
  challenge: { parameters: { algorithm: "PBKDF2/SHA-256", nonce }, signature: "s" },
  expected_work: 1000,
  expires_at: new Date(Date.now() + 5 * 60 * 1000).toISOString(),
  expires_in_seconds: 5 * 60,
  slowdown: "none",
  reason: null,
  ...overrides,
})

const nonceOf = (proof: string | undefined): string =>
  JSON.parse(atob(proof ?? "")).challenge.parameters.nonce

const refused = (messageKey: string) => new AppApiError({ kind: "api", status: 409, messageKey })

const setSecureContext = (isSecure: boolean) =>
  Object.defineProperty(window, "isSecureContext", { value: isSecure, configurable: true })

describe("AnswerProofSolver", () => {
  let fetchCount: number
  let fetchChallenge: jest.Mock<Promise<AnswerChallenge>>

  beforeEach(() => {
    setSecureContext(true)
    ;(globalThis as { $altcha?: unknown }).$altcha = {
      algorithms: new Map([["PBKDF2/SHA-256", () => ({})]]),
    }
    fetchCount = 0
    fetchChallenge = jest.fn(() => {
      fetchCount += 1
      return Promise.resolve(challengeFor(`n${fetchCount}`))
    })
  })

  it("needs no proof outside a secure context", async () => {
    setSecureContext(false)
    const solver = new AnswerProofSolver(fetchChallenge)
    expect(await solver.use()).toBeNull()
    expect(fetchChallenge).not.toHaveBeenCalled()
  })

  it("hands uploads and their answer the same solution until it is spent", async () => {
    const pendingFetch: { resolve?: (challenge: AnswerChallenge) => void } = {}
    const fetched = new Promise<AnswerChallenge>((resolve) => {
      pendingFetch.resolve = resolve
    })
    fetchChallenge.mockImplementationOnce(() => {
      fetchCount += 1
      return fetched
    })
    const solver = new AnswerProofSolver(fetchChallenge)
    const answer = solver.use()
    const upload = solver.useForUpload()
    pendingFetch.resolve?.(challengeFor("n1"))
    const [answerProof, uploadProof] = await Promise.all([answer, upload])
    expect(nonceOf(uploadProof ?? undefined)).toBe("n1")
    expect(answerProof).toBe(uploadProof)
    expect(fetchChallenge).toHaveBeenCalledTimes(1)
    solver.spend(answerProof)
    expect(nonceOf((await solver.use()) ?? undefined)).toBe("n2")
  })

  it("does not forget a newer solution when an older one is spent", async () => {
    const solver = new AnswerProofSolver(fetchChallenge)
    const older = await solver.use()
    solver.spend(older)
    const newer = await solver.use()
    solver.spend(older)
    expect(await solver.use()).toBe(newer)
  })

  it("gives up a solve that outlasts its challenge", async () => {
    const { solveChallengeWorkers } = jest.requireMock("altcha/lib")
    solveChallengeWorkers.mockImplementationOnce(
      ({ controller }: { controller: AbortController }) =>
        new Promise((resolve) => {
          controller.signal.addEventListener("abort", () => resolve(null))
        }),
    )
    fetchChallenge.mockImplementationOnce(() =>
      Promise.resolve(
        challengeFor("n1", {
          expected_work: 1,
          expires_in_seconds: 0.05,
        }),
      ),
    )
    const solver = new AnswerProofSolver(fetchChallenge)
    await expect(solver.use()).rejects.toBeInstanceOf(AnswerProofOutOfTimeError)
    expect(solver.getStatus()).toMatchObject({ isOutOfTime: true, isSolving: false })
  })

  it("estimates the wait only at the strong tier", async () => {
    // Through the SDK's response validator, as the page fetches it.
    fetchChallenge.mockImplementationOnce(() =>
      zAnswerChallenge
        .parseAsync(challengeFor("n1", { slowdown: "strong", reason: "user", expected_work: 6000 }))
        .then((challenge) => challenge as AnswerChallenge),
    )
    const solver = new AnswerProofSolver(fetchChallenge)
    const statuses: (number | null)[] = []
    solver.subscribe(() => statuses.push(solver.getStatus().estimatedSeconds))
    await solver.use()
    expect(statuses[0]).toBeGreaterThan(0)
    expect(solver.getStatus()).toMatchObject({ isSolving: false, slowdown: "strong" })
  })

  it("times the challenge by its lifetime when the clock runs ahead of the host's", async () => {
    fetchChallenge.mockImplementationOnce(() =>
      Promise.resolve(
        challengeFor("n1", { expires_at: new Date(Date.now() - 60 * 60 * 1000).toISOString() }),
      ),
    )
    const solver = new AnswerProofSolver(fetchChallenge)
    expect(nonceOf((await solver.use()) ?? undefined)).toBe("n1")
    expect(nonceOf((await solver.use()) ?? undefined)).toBe("n1")
  })

  it("does not let one slow solve make later challenges look unsolvable", async () => {
    localStorage.setItem("answer-proof-work-per-second", "1")
    fetchChallenge.mockImplementationOnce(() =>
      Promise.resolve(challengeFor("n1", { expected_work: 1600 })),
    )
    const solver = new AnswerProofSolver(fetchChallenge)
    expect(nonceOf((await solver.use()) ?? undefined)).toBe("n1")
    localStorage.clear()
  })

  it("sends once more with a new solution when the first is refused as stale", async () => {
    const solver = new AnswerProofSolver(fetchChallenge)
    const sent: string[] = []
    const result = await sendWithAnswerProof(solver, (headers) => {
      sent.push(nonceOf(headers[ANSWER_PROOF_HEADER]))
      return sent.length === 1
        ? Promise.reject(refused("answer_proof_stale"))
        : Promise.resolve("ok")
    })
    expect(result).toBe("ok")
    expect(sent).toEqual(["n1", "n2"])
    expect(nonceOf((await solver.use()) ?? undefined)).toBe("n3")
  })

  it("keeps the solution after an answer failing for another reason", async () => {
    const solver = new AnswerProofSolver(fetchChallenge)
    const send = jest.fn(() => Promise.reject(refused("deadline_passed")))
    await expect(sendWithAnswerProof(solver, send)).rejects.toBeInstanceOf(AppApiError)
    expect(send).toHaveBeenCalledTimes(1)
    expect(nonceOf((await solver.use()) ?? undefined)).toBe("n1")
  })

  it("forgets a solution refused on both sends", async () => {
    const solver = new AnswerProofSolver(fetchChallenge)
    const send = jest.fn(() => Promise.reject(refused("answer_proof_invalid")))
    await expect(sendWithAnswerProof(solver, send)).rejects.toBeInstanceOf(AppApiError)
    expect(send).toHaveBeenCalledTimes(2)
    expect(nonceOf((await solver.use()) ?? undefined)).toBe("n3")
  })

  it("keeps a solution its uploads used until it expires", async () => {
    fetchChallenge.mockImplementation(() => {
      fetchCount += 1
      return Promise.resolve(
        challengeFor(`n${fetchCount}`, {
          expires_in_seconds: 10,
        }),
      )
    })
    const solver = new AnswerProofSolver(fetchChallenge)
    expect(nonceOf((await solver.use()) ?? undefined)).toBe("n1")
    expect(nonceOf((await solver.use()) ?? undefined)).toBe("n2")
    expect(nonceOf((await solver.useForUpload()) ?? undefined)).toBe("n3")
    expect(nonceOf((await solver.use()) ?? undefined)).toBe("n3")
  })

  it("uploads once more with a new solution when the first is refused", async () => {
    const solver = new AnswerProofSolver(fetchChallenge)
    const sent: string[] = []
    const result = await uploadWithAnswerProof(solver, (proof) => {
      sent.push(nonceOf(proof ?? undefined))
      return sent.length === 1
        ? Promise.reject(refused("answer_proof_invalid"))
        : Promise.resolve("ok")
    })
    expect(result).toBe("ok")
    expect(sent).toEqual(["n1", "n2"])
    expect(nonceOf((await solver.use()) ?? undefined)).toBe("n2")
  })

  it("does not start a solve that cannot finish before the challenge expires", async () => {
    const { solveChallengeWorkers } = jest.requireMock("altcha/lib")
    solveChallengeWorkers.mockClear()
    fetchChallenge.mockImplementationOnce(() =>
      Promise.resolve(
        challengeFor("slow", { slowdown: "strong", reason: "user", expected_work: 2_000_000_000 }),
      ),
    )
    const solver = new AnswerProofSolver(fetchChallenge)
    await expect(solver.use()).rejects.toBeInstanceOf(AnswerProofOutOfTimeError)
    expect(solveChallengeWorkers).not.toHaveBeenCalled()
    expect(solver.getStatus()).toMatchObject({ isOutOfTime: true, isSolving: false })
    expect(nonceOf((await solver.use()) ?? undefined)).toBe("n1")
    expect(solver.getStatus().isOutOfTime).toBe(false)
  })
})
