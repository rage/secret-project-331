import { describe, expect, it } from "vitest"

import { answerSaveStatus } from "./sendBlocker"
import { sendGateStatus } from "./sendGate"
import type { AnswerExerciseState, ExerciseFile } from "./stateInterfaces"

const FILES: ExerciseFile[] = [{ filepath: "src/main.py", contents: "print(1)" }]

const answer = (overrides: Partial<AnswerExerciseState>): AnswerExerciseState => ({
  view_type: "answer-exercise",
  public_spec: {
    type: "browser",
    archive_name: "part01-ex01.tar.zst",
    stub_download_url: "http://files.example/stub.tar.zst",
    student_file_paths: [],
    checksum: "abc",
    browser_test: { runtime: "python", script: "print('tests')" },
  },
  editor_files: FILES,
  starting_files: FILES,
  draft: null,
  uploaded_archive_id: null,
  previous_submission: null,
  browser_test_run: null,
  send_anyway_files: null,
  activity: null,
  can_create_paste: false,
  ...overrides,
})

describe("sendGateStatus", () => {
  it("waits for a test run on the current files", () => {
    expect(sendGateStatus(answer({}))).toBe("untested")
    expect(
      sendGateStatus(
        answer({
          browser_test_run: { files: [{ ...FILES[0]!, contents: "" }], outcome: "passed" },
        }),
      ),
    ).toBe("untested")
  })

  it("blocks a timed-out run, which usually means an infinite loop", () => {
    expect(
      sendGateStatus(answer({ browser_test_run: { files: FILES, outcome: "timed-out" } })),
    ).toBe("timed-out")
  })

  it("opens for passed tests and for a run that produced no results", () => {
    for (const outcome of ["passed", "inconclusive"] as const) {
      expect(sendGateStatus(answer({ browser_test_run: { files: FILES, outcome } }))).toBe("open")
    }
  })

  it("opens for failed or timed-out files the student chose to send anyway", () => {
    for (const outcome of ["failed", "timed-out"] as const) {
      expect(
        sendGateStatus(
          answer({ browser_test_run: { files: FILES, outcome }, send_anyway_files: FILES }),
        ),
      ).toBe("open")
    }
  })
})

describe("answerSaveStatus", () => {
  const editedAnswer = answer({ editor_files: [{ ...FILES[0]!, contents: "print(2)" }] })

  it("does not call an answer whose files failed to load one being saved", () => {
    expect(answerSaveStatus(answer({}), "load")).toBe("load-failed")
    expect(answerSaveStatus(answer({}), null)).toBe("unchanged")
    expect(answerSaveStatus(editedAnswer, null)).toBe("saving")
    expect(answerSaveStatus(answer({ uploaded_archive_id: "upload-1" }), "load")).toBe("saved")
  })
})
