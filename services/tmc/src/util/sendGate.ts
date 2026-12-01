import isEqual from "lodash/isEqual"

import { extensionToLanguage } from "@/components/AnswerBrowserExercise/utils/extensionToLanguage"
import type { AnswerExerciseState, ExerciseFile, PublicSpec } from "@/util/stateInterfaces"

/** How a browser test run ended: "inconclusive" when it produced no test results at all. */
export type BrowserTestOutcome = "passed" | "failed" | "inconclusive"

/** The latest browser test run: the files it tested and how it ended. */
export interface BrowserTestRun {
  files: ExerciseFile[]
  outcome: BrowserTestOutcome
}

/**
 * Whether the editor's current files may be sent: "open", or why not yet. Only the browser tests
 * gate sending; the archive upload is checked separately.
 */
export type SendGateStatus = "open" | "untested" | "tests-failed"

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
  return browserTest.runtime === "python" && extensionToLanguage(filepath) === "python"
}

/**
 * Sending needs the browser tests to pass on exactly the files being sent, or the student's choice
 * to send them anyway. A run that produced no results does not block: the server still grades.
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
  return run.outcome === "failed" ? "tests-failed" : "open"
}
