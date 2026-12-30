import { act, fireEvent, render, screen, within } from "@testing-library/react"
import { describe, expect, it, vi } from "vitest"

import type { ExerciseTaskGradingResult } from "@/util/exerciseServiceApi"
import type { ViewSubmissionState } from "@/util/stateInterfaces"

import ViewSubmission from "./ViewSubmission"

const PYTHON = "def sum(a, b):\n    return a + b\n"

function viewSubmissionState(overrides: Partial<ViewSubmissionState> = {}): ViewSubmissionState {
  return {
    view_type: "view-submission",
    exercise_task_id: "task",
    grading: null,
    submitted_files: {
      status: "read",
      files: [
        { filepath: "src/arithfuncs.py", contents: PYTHON },
        { filepath: "test/test_arithfuncs.py", contents: "import unittest\n" },
      ],
    },
    submitted_archive_url: "http://files.example/submission.tar.zst",
    submitted_archive_download_url: "http://host.example/api/v0/files/answers/archive-1",
    submitted_archive_id: "archive-1",
    can_create_paste: false,
    public_spec: {
      type: "editor",
      archive_name: "python3_simple.tar.zst",
      stub_download_url: "http://files.example/stub.tar.zst",
      student_file_paths: ["src/arithfuncs.py"],
      checksum: "abc",
    },
    model_solution_spec: null,
    model_solution_files: { status: "loading" },
    ...overrides,
  }
}

const renderView = (
  state: ViewSubmissionState,
  modelSolutionLoadFailed = false,
  onRetryModelSolution = vi.fn(),
  createPaste = vi.fn(),
  removePaste = vi.fn(),
  downloadAnswer = vi.fn(),
) =>
  render(
    <ViewSubmission
      state={state}
      modelSolutionLoadFailed={modelSolutionLoadFailed}
      onRetryModelSolution={onRetryModelSolution}
      createPaste={createPaste}
      removePaste={removePaste}
      downloadAnswer={downloadAnswer}
    />,
  )

/** The text of a numbered code line, without its number. */
const codeLine = (text: string) =>
  screen.getByText(
    (_, element) =>
      element?.tagName === "SPAN" &&
      element.getAttribute("aria-hidden") === null &&
      element.parentElement?.parentElement?.tagName === "CODE" &&
      element.textContent === text,
  )

describe("<ViewSubmission /> files", () => {
  it("lists the student's files, each open with its code, keeping indentation", () => {
    renderView(viewSubmissionState())
    const files = screen.getByRole("list", { name: "answer-files" })
    const row = within(files).getByRole("button", { name: /arithfuncs\.py/ })
    expect(row).toHaveAttribute("aria-expanded", "true")
    expect(codeLine("    return a + b")).toBeInTheDocument()
    expect(codeLine("    return a + b").closest("pre")).not.toBeNull()
    expect(screen.queryByText("test_arithfuncs.py")).toBeNull()
  })

  it("closes a file's code from its row", () => {
    renderView(viewSubmissionState())
    fireEvent.click(screen.getByRole("button", { name: /arithfuncs\.py/ }))
    expect(screen.queryByText("def")).toBeNull()
    expect(screen.getByRole("button", { name: /arithfuncs\.py/ })).toHaveAttribute(
      "aria-expanded",
      "false",
    )
  })

  it("shows every file when the spec names no student files", () => {
    const state = viewSubmissionState({
      submitted_files: {
        status: "read",
        files: [
          { filepath: "src/Main.java", contents: "class Main {}\n" },
          { filepath: "notes.txt", contents: "hi\n" },
        ],
      },
    })
    renderView({ ...state, public_spec: { ...state.public_spec, student_file_paths: [] } })
    expect(screen.getByRole("button", { name: /Main\.java/ })).toBeInTheDocument()
    expect(screen.getByRole("button", { name: /notes\.txt/ })).toBeInTheDocument()
  })

  it("shows that the answer is loading while its archive is read", async () => {
    renderView(viewSubmissionState({ submitted_files: { status: "loading" } }))
    expect(await screen.findByRole("status", { name: "submission-loading" })).toBeInTheDocument()
  })

  it("offers the download beside the files of an answer sent from either editor", () => {
    for (const type of ["editor", "browser"] as const) {
      const state = viewSubmissionState()
      const { unmount } = renderView({ ...state, public_spec: { ...state.public_spec, type } })
      expect(screen.getByRole("button", { name: "download-answer-files" })).toBeInTheDocument()
      unmount()
    }
  })

  it("asks the parent to download the answer's archive", () => {
    const downloadAnswer = vi.fn()
    renderView(viewSubmissionState(), false, vi.fn(), vi.fn(), vi.fn(), downloadAnswer)
    fireEvent.click(screen.getByRole("button", { name: "download-answer-files" }))
    expect(downloadAnswer).toHaveBeenCalledWith("archive-1")
  })

  it("offers no download where the viewer may not download the answer", () => {
    renderView(
      viewSubmissionState({
        submitted_files: { status: "unreadable" },
        submitted_archive_download_url: null,
      }),
    )
    expect(screen.queryByRole("button", { name: "download-answer-files" })).not.toBeInTheDocument()
    expect(screen.queryByText(/submission-download-instead/)).not.toBeInTheDocument()
  })

  it("points at the download when the answer cannot be opened", () => {
    renderView(viewSubmissionState({ submitted_files: { status: "unreadable" } }))
    expect(screen.getByText(/submission-unreadable/)).toBeInTheDocument()
    expect(screen.getByRole("button", { name: "download-answer-files" })).toBeInTheDocument()
  })
})

describe("<ViewSubmission /> files read but empty", () => {
  it("tells that there is nothing to show, with the download", () => {
    renderView(viewSubmissionState({ submitted_files: { status: "read", files: [] } }))
    expect(screen.getByText("submission-no-files")).toBeInTheDocument()
    expect(screen.getByRole("button", { name: "download-answer-files" })).toBeInTheDocument()
  })

  it("tells the same when none of the read files are student files", () => {
    renderView(
      viewSubmissionState({
        submitted_files: { status: "read", files: [{ filepath: "tmc/utils.py", contents: "" }] },
      }),
    )
    expect(screen.getByText("submission-no-files")).toBeInTheDocument()
  })
})

const GRADING: ExerciseTaskGradingResult = {
  grading_progress: "FullyGraded",
  score_given: 1,
  score_maximum: 2,
  feedback_text: "The code style check failed, so no points were given",
  feedback_json: {
    status: "TESTS_FAILED",
    testResults: [
      { name: "TestSum.test_adds", successful: true, points: ["1.1"], message: "", exception: [] },
      {
        name: "SumTest: test_2_negative",
        successful: false,
        points: ["1.2"],
        message: "expected -1",
        exception: ["Traceback line one", "AssertionError"],
      },
    ],
    logs: { stdout: "building…", stderr: "" },
    feedback_key: "style_check_failed",
    validations: {
      strategy: "FAIL",
      validation_errors: {
        "src/arithfuncs.py": [{ line: 2, column: 7, message: "Missing space", source_name: "x" }],
      },
    },
  },
}

describe("<ViewSubmission /> grading", () => {
  it("shows the result with Visual Studio Code advice for an answer sent from there", () => {
    renderView(viewSubmissionState({ grading: GRADING }))
    const summary = screen.getAllByRole("alert")[0]
    expect(summary).toHaveTextContent("result-style-failed result-points advice-style-vscode")
    expect(screen.getByText("vscode-try-again-note")).toBeInTheDocument()
  })

  it("advises Try again for an answer sent from the browser", () => {
    const state = viewSubmissionState({ grading: { ...GRADING, feedback_json: null } })
    renderView({ ...state, public_spec: { ...state.public_spec, type: "browser" } })
    expect(screen.getByRole("alert")).toHaveTextContent(
      "result-some-failed result-points advice-try-again",
    )
    expect(screen.queryByText("vscode-try-again-note")).toBeNull()
  })

  it("shows that grading is in progress, and not the Try again note yet", () => {
    renderView(
      viewSubmissionState({
        grading: { ...GRADING, grading_progress: "Pending", feedback_json: null },
      }),
    )
    expect(screen.getByRole("status")).toHaveTextContent("grading-pending")
    expect(screen.queryByText("vscode-try-again-note")).toBeNull()
  })

  it("does not repeat the English feedback text, which the host shows", () => {
    renderView(
      viewSubmissionState({
        grading: { ...GRADING, feedback_text: "Test timed out", feedback_json: null },
      }),
    )
    expect(screen.queryByText("Test timed out")).toBeNull()
  })

  it("shows each test's result with its message, and its traceback on request", () => {
    renderView(viewSubmissionState({ grading: GRADING }))
    expect(screen.getByText("TestSum.test_adds")).toBeInTheDocument()
    expect(screen.getByText("Sum: negative")).toBeInTheDocument()
    expect(screen.getByText("expected -1")).toBeInTheDocument()
    expect(screen.queryByText(/AssertionError/)).toBeNull()
    fireEvent.click(screen.getByRole("button", { name: "show-traceback" }))
    expect(screen.getByText(/AssertionError/)).toBeInTheDocument()
  })

  it("lists the style errors with their position and marks the cited line", () => {
    renderView(viewSubmissionState({ grading: GRADING }))
    expect(screen.getByText("style-error-position Missing space")).toBeInTheDocument()
    // Line 2 is cited, line 1 is not.
    expect(codeLine("    return a + b").parentElement?.className).not.toBe(
      codeLine("def sum(a, b):").parentElement?.className,
    )
    fireEvent.click(screen.getByRole("button", { name: "test-logs" }))
    expect(screen.getByText(/building…/)).toBeInTheDocument()
  })

  it("shows nothing extra for an ungraded submission", () => {
    renderView(viewSubmissionState())
    expect(screen.queryByText("test-results")).toBeNull()
    expect(screen.queryByRole("alert")).toBeNull()
  })
})

describe("<ViewSubmission /> model solution", () => {
  const solutionUrl = "http://files.example/solution.tar.zst"
  const revealed = (overrides: Partial<ViewSubmissionState> = {}) =>
    viewSubmissionState({
      model_solution_spec: { type: "editor", solution_download_url: solutionUrl },
      model_solution_files: {
        status: "read",
        files: [
          { filepath: "src/arithfuncs.py", contents: "def sum(a, b):\n    return b + a\n" },
          { filepath: "tmc/utils.py", contents: "" },
        ],
      },
      ...overrides,
    })

  it("has no tabs until the solution is revealed", () => {
    renderView(viewSubmissionState())
    expect(screen.queryByRole("tablist")).toBeNull()
  })

  it("shows the answer first and the model solution's student files in its own tab", () => {
    renderView(revealed())
    const answerTab = screen.getByRole("tab", { name: "your-answer" })
    expect(answerTab).toHaveAttribute("aria-selected", "true")
    expect(codeLine("    return a + b")).toBeInTheDocument()

    fireEvent.click(screen.getByRole("tab", { name: "model-solution" }))
    expect(screen.getByRole("tab", { name: "model-solution" })).toHaveAttribute(
      "aria-selected",
      "true",
    )
    expect(screen.getByRole("list", { name: "model-solution-files" })).toBeInTheDocument()
    expect(codeLine("    return b + a")).toBeInTheDocument()
    expect(screen.queryByText("utils.py")).toBeNull()
  })

  it("says a successfully read model solution has no files to show", () => {
    renderView(revealed({ model_solution_files: { status: "read", files: [] } }))
    fireEvent.click(screen.getByRole("tab", { name: "model-solution" }))
    expect(screen.getByText("model-solution-no-files")).toBeInTheDocument()
    expect(screen.queryByRole("status", { name: "model-solution-loading" })).toBeNull()
  })

  it("shows loading and a load failure inside the model solution's tab", async () => {
    const onRetry = vi.fn()
    const loading: Partial<ViewSubmissionState> = {
      model_solution_files: { status: "loading" },
    }
    const { unmount } = renderView(revealed(loading))
    fireEvent.click(screen.getByRole("tab", { name: "model-solution" }))
    expect(
      await screen.findByRole("status", { name: "model-solution-loading" }),
    ).toBeInTheDocument()
    unmount()

    renderView(revealed(loading), true, onRetry)
    fireEvent.click(screen.getByRole("tab", { name: "model-solution" }))
    fireEvent.click(screen.getByRole("button", { name: "retry-load-model-solution" }))
    expect(onRetry).toHaveBeenCalled()
  })
})

const grading = (score_given: number, grading_progress: "FullyGraded" | "Pending" | "Failed") =>
  ({
    grading_progress,
    score_given,
    score_maximum: 1,
    feedback_text: null,
    feedback_json: null,
  }) as ExerciseTaskGradingResult

describe("<ViewSubmission /> asking for help", () => {
  it("offers a link to the submission when the answer did not pass", async () => {
    const createPaste = vi.fn(() =>
      Promise.resolve({ url: "https://courses.example/shared-submissions/x", pasteId: "x" }),
    )
    renderView(
      viewSubmissionState({ can_create_paste: true, grading: grading(0, "FullyGraded") }),
      false,
      vi.fn(),
      createPaste,
    )
    fireEvent.click(screen.getByRole("button", { name: "need-help" }))
    fireEvent.click(screen.getByRole("button", { name: "paste-create-link" }))
    expect(await screen.findByText("https://courses.example/shared-submissions/x")).toBeVisible()
    expect(createPaste).toHaveBeenCalledWith()
  })

  it("keeps the link through regrading but not beside another submission", async () => {
    const createPaste = vi.fn(() =>
      Promise.resolve({ url: "https://courses.example/shared-submissions/x", pasteId: "x" }),
    )
    const failed = viewSubmissionState({
      can_create_paste: true,
      grading: grading(0, "FullyGraded"),
    })
    const view = (state: ViewSubmissionState) => (
      <ViewSubmission
        state={state}
        modelSolutionLoadFailed={false}
        onRetryModelSolution={vi.fn()}
        createPaste={createPaste}
        removePaste={vi.fn()}
        downloadAnswer={vi.fn()}
      />
    )
    const { rerender } = render(view(failed))
    fireEvent.click(screen.getByRole("button", { name: "need-help" }))
    fireEvent.click(screen.getByRole("button", { name: "paste-create-link" }))
    expect(await screen.findByText("https://courses.example/shared-submissions/x")).toBeVisible()

    rerender(view({ ...failed, grading: { ...grading(0, "FullyGraded"), feedback_text: "again" } }))
    expect(screen.getByText("https://courses.example/shared-submissions/x")).toBeVisible()

    rerender(view({ ...failed, submitted_archive_id: "archive-2" }))
    expect(screen.queryByText("https://courses.example/shared-submissions/x")).toBeNull()
  })

  it("does not show a link that arrives after another submission is shown", async () => {
    let resolveCreate: ((link: { url: string; pasteId: string }) => void) | undefined
    const createPaste = vi.fn(
      () =>
        new Promise<{ url: string; pasteId: string }>((resolve) => {
          resolveCreate = resolve
        }),
    )
    const failed = viewSubmissionState({
      can_create_paste: true,
      grading: grading(0, "FullyGraded"),
    })
    const view = (state: ViewSubmissionState) => (
      <ViewSubmission
        state={state}
        modelSolutionLoadFailed={false}
        onRetryModelSolution={vi.fn()}
        createPaste={createPaste}
        removePaste={vi.fn()}
        downloadAnswer={vi.fn()}
      />
    )
    const { rerender } = render(view(failed))
    fireEvent.click(screen.getByRole("button", { name: "need-help" }))
    fireEvent.click(screen.getByRole("button", { name: "paste-create-link" }))
    rerender(view({ ...failed, submitted_archive_id: "archive-2" }))
    await act(() =>
      Promise.resolve().then(() =>
        resolveCreate?.({ url: "https://courses.example/shared-submissions/x", pasteId: "x" }),
      ),
    )
    expect(screen.queryByText("https://courses.example/shared-submissions/x")).toBeNull()
    expect(screen.getByRole("button", { name: "paste-create-link" })).toBeEnabled()
  })

  it.each([
    ["a passed answer", { can_create_paste: true, grading: grading(1, "FullyGraded") }],
    ["a grading still going on", { can_create_paste: true, grading: grading(0, "Pending") }],
    ["a grading that could not run", { can_create_paste: true, grading: grading(0, "Failed") }],
    [
      "a host that cannot make pastes",
      { can_create_paste: false, grading: grading(0, "FullyGraded") },
    ],
    ["a submission not graded yet", { can_create_paste: true, grading: null }],
  ])("does not offer it for %s", (_, overrides) => {
    renderView(viewSubmissionState(overrides))
    expect(screen.queryByRole("button", { name: "need-help" })).toBeNull()
  })
})
