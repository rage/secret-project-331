import type { AltchaGlobal } from "altcha/lib"

import { getCourseMaterialAnswerChallenge } from "@/generated/course-material-api/sdk.generated"
import type {
  AnswerChallenge,
  Slowdown,
  SlowdownReason,
} from "@/generated/course-material-api/types.generated"
import { AppApiError } from "@/shared-module/common/errors/AppApiError"

/** Request header the host reads the solved answer challenge from. */
export const ANSWER_PROOF_HEADER = "X-Answer-Proof"

/** Refetched this long before the server-side expiry, so a solution is never sent expired. */
const EXPIRY_MARGIN_MS = 30 * 1000

const SPEED_STORAGE_KEY = "answer-proof-work-per-second"

/** Expected work per solving worker; starting more costs longer than a small solve takes. */
const WORK_PER_WORKER = 400

/** Work units per second assumed until this browser has solved a challenge. */
const DEFAULT_WORK_PER_SECOND = 2000

/**
 * The slowest speed a measurement may leave behind. A solve timed while the tab was frozen would
 * otherwise make every later challenge look unsolvable, and one never attempted is never re-timed.
 */
const MIN_WORK_PER_SECOND = 200

export interface AnswerProofStatus {
  slowdown: Slowdown
  reason: SlowdownReason | null
  /** While solving at the strong tier, roughly how long the solve takes in total. */
  estimatedSeconds: number | null
  isSolving: boolean
  /** The last challenge could not have been solved before it expired, so it was not attempted. */
  isOutOfTime: boolean
}

const IDLE_STATUS: AnswerProofStatus = {
  slowdown: "none",
  reason: null,
  estimatedSeconds: null,
  isSolving: false,
  isOutOfTime: false,
}

interface Solve {
  /** By this browser's clock, which may disagree with the host's. Null until fetched. */
  expiresAt: number | null
  /** Uploads were bound to this solution, so only an answer sending it can name them. */
  hasUploads: boolean
  /** Null until solved. */
  solution: string | null
  payload: Promise<string>
}

/**
 * Thrown instead of solving a challenge this browser cannot finish before it expires. The required
 * work falls as the user's recent answers age out, so waiting is the remedy.
 */
export class AnswerProofOutOfTimeError extends Error {
  public constructor() {
    super("The answer challenge cannot be solved before it expires")
    this.name = "AnswerProofOutOfTimeError"
  }
}

/**
 * The proof of work one exercise's answers need. Uploads and the answer that names them must send
 * the same solution, so [use] hands out the current one and only [spend] moves on to the next.
 */
export class AnswerProofSolver {
  private readonly fetchChallenge: () => Promise<AnswerChallenge>
  private solve: Solve | null = null
  /** The latest solve to have fetched its challenge; only it may change the status. */
  private statusOwner: Solve | null = null
  private status: AnswerProofStatus = IDLE_STATUS
  private readonly listeners = new Set<() => void>()

  public constructor(fetchChallenge: () => Promise<AnswerChallenge>) {
    this.fetchChallenge = fetchChallenge
  }

  /** Starts solving in the background if no solution is ready or in progress. */
  public prepare(): void {
    void this.use().catch(() => {
      // use() tries again when an answer needs it.
    })
  }

  /**
   * The solution for the next answer, solving first if needed. Resolves to null on a plain-HTTP
   * development host, where browsers cannot solve and the host needs no proof.
   */
  public use(): Promise<string | null> {
    return this.currentSolve()?.payload ?? Promise.resolve(null)
  }

  /** Like [use], for an upload: the answer naming the uploaded files must send the same solution. */
  public useForUpload(): Promise<string | null> {
    const solve = this.currentSolve()
    if (!solve) {
      return Promise.resolve(null)
    }
    solve.hasUploads = true
    return solve.payload
  }

  private currentSolve(): Solve | null {
    if (!window.isSecureContext) {
      return null
    }
    const current = this.solve
    // A proof with uploads bound to it is kept until it fails or the host refuses it: the answer
    // must send it to name them, and the host judges expiry.
    if (
      current &&
      (current.hasUploads ||
        current.expiresAt === null ||
        current.expiresAt - Date.now() > EXPIRY_MARGIN_MS)
    ) {
      return current
    }
    const next = this.startSolve()
    this.solve = next
    next.payload.catch(() => {
      if (this.solve === next) {
        this.solve = null
      }
    })
    return next
  }

  /**
   * Forgets the solution `sent` once an answer has sent it or the host has refused it. A newer
   * solution another request already moved on to stays.
   */
  public spend(sent: string | null): void {
    if (sent !== null && this.solve?.solution === sent) {
      this.solve = null
    }
  }

  public getStatus = (): AnswerProofStatus => this.status

  public subscribe = (listener: () => void): (() => void) => {
    this.listeners.add(listener)
    return () => this.listeners.delete(listener)
  }

  private setStatus(status: AnswerProofStatus) {
    this.status = status
    this.listeners.forEach((listener) => listener())
  }

  private startSolve(): Solve {
    const solve: Solve = {
      expiresAt: null,
      hasUploads: false,
      solution: null,
      payload: Promise.resolve(""),
    }
    solve.payload = (async () => {
      const requestedAt = Date.now()
      const challenge = await this.fetchChallenge()
      const expiresAt = requestedAt + challenge.expires_in_seconds * 1000
      solve.expiresAt = expiresAt
      const workPerSecond = readWorkPerSecond()
      const estimatedSeconds = challenge.expected_work / workPerSecond
      const isOutOfTime = estimatedSeconds * 1000 > expiresAt - Date.now()
      this.statusOwner = solve
      this.setStatus({
        slowdown: challenge.slowdown,
        reason: challenge.reason ?? null,
        estimatedSeconds:
          challenge.slowdown === "strong" && !isOutOfTime
            ? Math.max(1, Math.ceil(estimatedSeconds))
            : null,
        isSolving: !isOutOfTime,
        isOutOfTime,
      })
      if (isOutOfTime) {
        throw new AnswerProofOutOfTimeError()
      }
      const startedAt = performance.now()
      try {
        const payload = await solveInWorkers(challenge, expiresAt)
        const elapsedSeconds = (performance.now() - startedAt) / 1000
        // Shorter solves mostly measure worker startup.
        if (elapsedSeconds > 0.2) {
          storeWorkPerSecond(challenge.expected_work / elapsedSeconds)
        }
        solve.solution = payload
        return payload
      } catch (error) {
        if (error instanceof AnswerProofOutOfTimeError && this.statusOwner === solve) {
          this.setStatus({ ...this.status, isOutOfTime: true })
        }
        throw error
      } finally {
        if (this.statusOwner === solve) {
          this.setStatus({ ...this.status, estimatedSeconds: null, isSolving: false })
        }
      }
    })()
    return solve
  }
}

const solvers = new Map<string, AnswerProofSolver>()

/** The one solver per exercise, shared by the exercise's answer form and its iframes. */
export function answerProofSolverFor(exerciseId: string): AnswerProofSolver {
  let solver = solvers.get(exerciseId)
  if (!solver) {
    solver = new AnswerProofSolver(() =>
      getCourseMaterialAnswerChallenge({ path: { exercise_id: exerciseId } }),
    )
    solvers.set(exerciseId, solver)
  }
  return solver
}

/**
 * Sends an answer with the solver's solution, and once more with a new one when the host refuses
 * the first as stale or already used. Pass the same solver the answer's uploads used.
 */
export async function sendWithAnswerProof<T>(
  solver: AnswerProofSolver,
  send: (headers: Record<string, string>) => Promise<T>,
): Promise<T> {
  // Other failures keep the solution: the host may not have spent it, and the uploads bound to it
  // stay unusable with any other. If it was spent, the next send is refused and retried.
  const { result, proof } = await retryOnRefusedProof(
    solver,
    () => solver.use(),
    (sent) => send(answerProofHeaders(sent)),
  )
  solver.spend(proof)
  return result
}

/**
 * Uploads an answer's files with the solver's solution, and once more with a new one when the host
 * refuses the first, for instance because an answer already spent it.
 */
export async function uploadWithAnswerProof<T>(
  solver: AnswerProofSolver | undefined,
  upload: (proof: string | null) => Promise<T>,
): Promise<T> {
  const { result } = await retryOnRefusedProof(
    solver,
    async () => (await solver?.useForUpload()) ?? null,
    upload,
  )
  return result
}

/**
 * Runs `attempt` with a solution from `nextProof`, and once more with a new one if the host refused
 * the first. Returns the solution the successful attempt sent.
 */
async function retryOnRefusedProof<T>(
  solver: AnswerProofSolver | undefined,
  nextProof: () => Promise<string | null>,
  attempt: (proof: string | null) => Promise<T>,
): Promise<{ result: T; proof: string | null }> {
  const firstProof = await nextProof()
  try {
    return { result: await attempt(firstProof), proof: firstProof }
  } catch (error) {
    if (!solver || !isRefusedProof(error)) {
      throw error
    }
    solver.spend(firstProof)
  }
  const secondProof = await nextProof()
  try {
    return { result: await attempt(secondProof), proof: secondProof }
  } catch (error) {
    if (isRefusedProof(error)) {
      solver.spend(secondProof)
    }
    throw error
  }
}

/** Whether the host refused the solution itself, so only a new one can succeed. */
function isRefusedProof(error: unknown): boolean {
  return (
    error instanceof AppApiError &&
    (error.messageKey === "answer_proof_stale" || error.messageKey === "answer_proof_invalid")
  )
}

/** Headers carrying `proof`, or none when there is no proof to send. */
export function answerProofHeaders(proof: string | null): Record<string, string> {
  return proof ? { [ANSWER_PROOF_HEADER]: proof } : {}
}

/** Throws [AnswerProofOutOfTimeError] at `expiresAt`: a later solution would only be refused. */
async function solveInWorkers(
  answerChallenge: AnswerChallenge,
  expiresAt: number,
): Promise<string> {
  // The widget bundle registers the worker factories; it touches `window`, so it loads lazily.
  await import("altcha")
  const { solveChallengeWorkers } = await import("altcha/lib")
  const challenge = answerChallenge.challenge as Parameters<
    typeof solveChallengeWorkers
  >[0]["challenge"]
  const createWorker = (globalThis as { $altcha?: AltchaGlobal }).$altcha?.algorithms.get(
    challenge.parameters.algorithm,
  )
  if (!createWorker) {
    throw new Error(`Unsupported algorithm ${challenge.parameters.algorithm}`)
  }
  const controller = new AbortController()
  const deadline = setTimeout(() => controller.abort(), Math.max(0, expiresAt - Date.now()))
  let solution
  try {
    solution = await solveChallengeWorkers({
      challenge,
      concurrency: Math.min(
        8,
        navigator.hardwareConcurrency || 4,
        Math.max(1, Math.ceil(answerChallenge.expected_work / WORK_PER_WORKER)),
      ),
      controller,
      createWorker,
      timeout: 0,
    })
  } finally {
    clearTimeout(deadline)
  }
  if (controller.signal.aborted || Date.now() >= expiresAt) {
    throw new AnswerProofOutOfTimeError()
  }
  if (!solution) {
    throw new Error("No solution found")
  }
  return btoa(
    JSON.stringify({
      challenge: { parameters: challenge.parameters, signature: challenge.signature },
      solution,
    }),
  )
}

function readWorkPerSecond(): number {
  try {
    const stored = Number(localStorage.getItem(SPEED_STORAGE_KEY))
    return Number.isFinite(stored) && stored > 0
      ? Math.max(stored, MIN_WORK_PER_SECOND)
      : DEFAULT_WORK_PER_SECOND
  } catch {
    return DEFAULT_WORK_PER_SECOND
  }
}

function storeWorkPerSecond(workPerSecond: number) {
  try {
    localStorage.setItem(SPEED_STORAGE_KEY, String(Math.round(workPerSecond)))
  } catch {
    // Storage may be unavailable; the estimate then uses the default.
  }
}
