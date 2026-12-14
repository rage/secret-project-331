import { isEqual } from "lodash"

import type { AnswerArchiveError } from "@/hooks/useIframeProtocol"
import { sendGateStatus } from "@/util/sendGate"
import type { AnswerExerciseState } from "@/util/stateInterfaces"

/** Translation keys of the reasons an answer cannot be sent yet. */
export type SendBlockerKey =
  | "send-blocked-load-failed"
  | "send-blocked-no-files"
  | "send-blocked-vscode"
  | "send-blocked-editor-loading"
  | "send-blocked-testing"
  | "send-blocked-running"
  | "send-blocked-unchanged"
  | "send-blocked-untested"
  | "send-blocked-tests-failed"
  | "send-blocked-timed-out"
  | "send-blocked-save-failed"
  | "send-blocked-saving"

/**
 * Whether the answer is still the stub the student has neither edited nor tested. Its upload waits
 * for either: every stored answer costs the student proof of work, which a page view should not.
 */
export function isUntouchedStub(state: AnswerExerciseState): boolean {
  return (
    state.uploaded_archive_id === null &&
    state.browser_test_run === null &&
    isEqual(state.editor_files, state.starting_files)
  )
}

/** Why the answer's archive keeps it from being sent, apart from its browser tests; null when stored. */
export function archiveSendBlocker(
  state: AnswerExerciseState,
  archiveError: AnswerArchiveError | null,
): SendBlockerKey | null {
  if (archiveError === "load") {
    return "send-blocked-load-failed"
  }
  if (archiveError === "save") {
    return "send-blocked-save-failed"
  }
  return state.uploaded_archive_id === null ? "send-blocked-saving" : null
}

/**
 * Whether the answer's archive is stored, still being stored, or failed to store; `load-failed`
 * when the exercise files did not load, which no upload will follow until they do; `unchanged`
 * when the student has not edited or tested the stub, which is not uploaded.
 */
export type AnswerSaveStatus = "saved" | "saving" | "failed" | "load-failed" | "unchanged"

/** How far storing the answer's archive has got; a paste made before it is stored would miss it. */
export function answerSaveStatus(
  state: AnswerExerciseState,
  archiveError: AnswerArchiveError | null,
): AnswerSaveStatus {
  if (state.uploaded_archive_id !== null) {
    return "saved"
  }
  if (archiveError === "load") {
    return "load-failed"
  }
  if (archiveError === "save") {
    return "failed"
  }
  return isUntouchedStub(state) ? "unchanged" : "saving"
}

/**
 * Why the answer in `state` cannot be sent, or null when it can. The parent shows only this
 * reason, so it says what has to happen before sending rather than repeating what the view shows.
 */
export function sendBlocker(
  state: AnswerExerciseState | null,
  archiveError: AnswerArchiveError | null,
): SendBlockerKey | null {
  if (archiveError === "load") {
    return "send-blocked-load-failed"
  }
  if (state === null) {
    return null
  }
  if (state.public_spec.type === "editor") {
    return "send-blocked-vscode"
  }
  if (state.editor_files.length === 0) {
    return "send-blocked-no-files"
  }
  const gate = sendGateStatus(state)
  if (gate !== "open" && state.activity === "testing") {
    return "send-blocked-testing"
  }
  if (gate === "untested") {
    if (state.activity === "running") {
      return "send-blocked-running"
    }
    if (state.activity === "editor-loading") {
      return "send-blocked-editor-loading"
    }
    return "send-blocked-untested"
  }
  if (gate === "tests-failed") {
    return "send-blocked-tests-failed"
  }
  if (gate === "timed-out") {
    return "send-blocked-timed-out"
  }
  if (isUntouchedStub(state)) {
    return "send-blocked-unchanged"
  }
  return archiveSendBlocker(state, archiveError)
}
