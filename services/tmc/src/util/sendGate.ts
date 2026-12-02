import isEqual from "lodash/isEqual"

import { getBrowserTestAdapter } from "@/components/AnswerBrowserExercise/browserTest"
import type { AnswerExerciseState, ExerciseFile, PublicSpec } from "@/util/stateInterfaces"

/**
 * How a browser test run ended: "inconclusive" when it produced no test results at all for a
 * reason that is not the student's code, "timed-out" when the tests did not finish in time.
 */
export type BrowserTestOutcome = "passed" | "failed" | "timed-out" | "inconclusive"

/** The latest browser test run: the files it tested and how it ended. */
export interface BrowserTestRun {
  files: ExerciseFile[]
  outcome: BrowserTestOutcome
}

/**
 * Whether the editor's current files may be sent: "open", or why not yet. Only the browser tests
 * gate sending; the archive upload is checked separately.
 */
export type SendGateStatus = "open" | "untested" | "tests-failed" | "timed-out"

const GATE_BY_OUTCOME: Record<BrowserTestOutcome, SendGateStatus> = {
  passed: "open",
  inconclusive: "open",
  failed: "tests-failed",
  "timed-out": "timed-out",
}

/** Whether `publicSpec` has browser tests that can run on the file at `filepath`. */
export function hasRunnableBrowserTest(
  publicSpec: PublicSpec,
  filepath: string | undefined,
): boolean {
  const browserTest = publicSpec.browser_test
  if (
    publicSpec.type !== "browser" ||
    browserTest === undefined ||
    browserTest.script.length === 0 ||
    browserTest.error !== undefined ||
    filepath === undefined
  ) {
    return false
  }
  return getBrowserTestAdapter(browserTest.runtime)?.canRun(filepath) ?? false
}

/**
 * Sending needs the browser tests to pass on exactly the files being sent, or the student's choice
 * to send them anyway. A timeout blocks like failed tests, since it usually means an infinite loop;
 * a run that produced no results for any other reason does not block: the server still grades.
 */
export function sendGateStatus(state: AnswerExerciseState): SendGateStatus {
  if (!hasRunnableBrowserTest(state.public_spec, state.editor_files[0]?.filepath)) {
    return "open"
  }
  if (isEqual(state.send_anyway_files, state.editor_files)) {
    return "open"
  }
  const run = state.browser_test_run
  if (run === null || !isEqual(run.files, state.editor_files)) {
    return "untested"
  }
  return GATE_BY_OUTCOME[run.outcome]
}
