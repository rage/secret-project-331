import { useCallback, useState } from "react"

import type { RunResult, TestResult } from "@/tmc/cli"
import type { BrowserTestOutcome } from "@/util/sendGate"
import type { PublicSpec } from "@/util/stateInterfaces"

import { getBrowserTestAdapter, TEST_TIMEOUT_MS } from "../browserTest"
import type { PythonWorker } from "./usePythonWorker"

type TestWorkerResponse =
  | { type: "test_result"; runResult: RunResult }
  | { type: "test_error"; message: string }

/** Why a test run produced no results; `detail` is English, for bug reports. */
export type TestRunProblem =
  | { kind: "unavailable" }
  | { kind: "timed-out" }
  | { kind: "could-not-run"; detail: string }

/** What the latest test run reported, and for which contents. */
export type TestRunReport = { contents: string } & (
  | { results: RunResult; problem: null }
  | { results: null; problem: TestRunProblem }
)

/** The translation key that explains a test run without results. */
export function testProblemMessageKey(
  problem: TestRunProblem,
): "tests-unavailable" | "tests-timed-out" | "tests-could-not-run" {
  return problem.kind === "unavailable"
    ? "tests-unavailable"
    : problem.kind === "timed-out"
      ? "tests-timed-out"
      : "tests-could-not-run"
}

/** How many of `results` passed. */
export function summarizeTestResults(results: TestResult[]) {
  const passed = results.filter((result) => result.successful).length
  return { passed, total: results.length, allPassed: passed === results.length }
}

class TestTimeoutError extends Error {}

/** Runs the spec's browser tests against the student's file in the shared Python worker. */
export function useTestRun(publicSpec: PublicSpec, pythonWorker: PythonWorker) {
  const [report, setReport] = useState<TestRunReport | null>(null)
  const [testInProgress, setTestInProgress] = useState(false)

  /** Resolves with how the run ended once its report is shown. */
  const runTests = useCallback(
    async (filepath: string, contents: string): Promise<BrowserTestOutcome> => {
      const problem = (testProblem: TestRunProblem): BrowserTestOutcome => {
        setReport({ contents, results: null, problem: testProblem })
        return testProblem.kind === "timed-out" ? "timed-out" : "inconclusive"
      }

      const browserTest = publicSpec.browser_test
      const script = browserTest?.script
      const adapter = script ? getBrowserTestAdapter(browserTest.runtime) : null
      if (!script || !adapter || !adapter.canRun(filepath)) {
        return problem({ kind: "unavailable" })
      }

      setTestInProgress(true)
      setReport(null)

      const fullScript = adapter.buildScript(script, contents, filepath)
      // The budget covers the tests only: it starts once Python has loaded. Pyodide runs far slower
      // than the sandbox the exercise's timeout was set for, hence the floor.
      const timeoutMs = Math.max(browserTest.timeout_ms ?? 0, TEST_TIMEOUT_MS)

      const runInWorker = (worker: Worker): Promise<TestWorkerResponse> =>
        new Promise((resolve, reject) => {
          const timeout = setTimeout(() => {
            settle()
            pythonWorker.discard()
            reject(new TestTimeoutError())
          }, timeoutMs)
          const settle = () => {
            clearTimeout(timeout)
            // oxlint-disable-next-line unicorn/prefer-add-event-listener -- handler cleanup; `= null` has no addEventListener form
            worker.onmessage = null
            // oxlint-disable-next-line unicorn/prefer-add-event-listener -- handler cleanup; `= null` has no addEventListener form
            worker.onerror = null
          }
          // oxlint-disable-next-line unicorn/prefer-add-event-listener -- intentional property-handler
          worker.onmessage = (e: MessageEvent<TestWorkerResponse>) => {
            settle()
            resolve(e.data)
          }
          // oxlint-disable-next-line unicorn/prefer-add-event-listener -- intentional property-handler
          worker.onerror = (ev: ErrorEvent) => {
            settle()
            pythonWorker.discard()
            reject(new Error(ev.message?.trim() ? ev.message : "Worker error"))
          }
          // oxlint-disable-next-line unicorn/require-post-message-target-origin -- postMessage has no targetOrigin param
          worker.postMessage({ type: "test", script: fullScript })
        })

      try {
        const response = await runInWorker(await pythonWorker.acquire())
        if (response.type === "test_error") {
          return problem({ kind: "could-not-run", detail: response.message })
        }
        if (response.runResult.testResults.length === 0) {
          const logs = Object.values(response.runResult.logs).join("\n")
          return problem({ kind: "could-not-run", detail: logs || response.runResult.status })
        }
        setReport({ contents, results: response.runResult, problem: null })
        return summarizeTestResults(response.runResult.testResults).allPassed ? "passed" : "failed"
      } catch (err) {
        if (err instanceof TestTimeoutError) {
          return problem({ kind: "timed-out" })
        }
        return problem({
          kind: "could-not-run",
          detail: err instanceof Error ? err.message : String(err),
        })
      } finally {
        setTestInProgress(false)
      }
    },
    [publicSpec.browser_test, pythonWorker],
  )

  const clearReport = useCallback(() => setReport(null), [])

  return { report, testInProgress, runTests, clearReport }
}
