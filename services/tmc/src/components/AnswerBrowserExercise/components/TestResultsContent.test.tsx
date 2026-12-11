import { fireEvent, render, screen } from "@testing-library/react"
import { describe, expect, it, vi } from "vitest"

import type { PasteHelpProps } from "@/components/PasteHelp"
import type { PasteLinkControls } from "@/hooks/usePasteLink"
import type { SendGateStatus } from "@/util/sendGate"

import type { TestRunReport } from "../hooks/useTestRun"
import { TestResultsContent } from "./TestResultsContent"

const FAILED_REPORT: TestRunReport = {
  contents: "print(1)",
  problem: null,
  results: {
    status: "TESTS_FAILED",
    testResults: [
      {
        name: "NimiKahdestiTest: test_1_kysyy_nimea",
        successful: true,
        points: [],
        message: "",
        exception: [],
      },
      {
        name: "NimiKahdestiTest: test_2_syote_pekka",
        successful: false,
        points: [],
        message:
          "Syötteellä Pekka ohjelman pitäisi tulostaa 2 riviä, mutta se tulosti 1 rivin:\nPekka",
        exception: ['  File "/app/test/test_nimi.py", line 41, in test_2\n'],
      },
    ],
    logs: {},
  },
}

const PASSED_REPORT: TestRunReport = {
  ...FAILED_REPORT,
  results: {
    status: "PASSED",
    testResults: [
      { name: "HelloTest: test_hello", successful: true, points: [], message: "", exception: [] },
    ],
    logs: {},
  },
}

const TIMED_OUT_REPORT: TestRunReport = {
  contents: "while True: pass",
  results: null,
  problem: { kind: "timed-out" },
}

const COULD_NOT_RUN_REPORT: TestRunReport = {
  contents: "def broken(:",
  results: null,
  problem: { kind: "could-not-run", detail: "SyntaxError" },
}

const renderReport = (
  report: TestRunReport,
  sendGate: SendGateStatus,
  overrides: {
    isOutdated?: boolean
    isSubmitAvailable?: boolean
    pasteHelp?: PasteHelpProps | null
  } = {},
) =>
  render(
    <TestResultsContent
      report={report}
      isOutdated={overrides.isOutdated ?? false}
      sendGate={sendGate}
      isSubmitAvailable={overrides.isSubmitAvailable ?? true}
      onAllowSendingAnyway={vi.fn()}
      pasteHelp={overrides.pasteHelp ?? null}
    />,
  )

describe("<TestResultsContent />", () => {
  it("offers sending the unfinished answer after failed tests, saying what it does", () => {
    renderReport(FAILED_REPORT, "tests-failed")
    expect(screen.getByRole("button", { name: "allow-sending-unfinished" })).toBeInTheDocument()
    expect(screen.getByText("allow-sending-unfinished-hint")).toBeInTheDocument()
    expect(screen.getByText("tests-some-failed")).toBeInTheDocument()
  })

  it("confirms the choice in place of the advice to fix the code", () => {
    renderReport(FAILED_REPORT, "open")
    expect(screen.getByText("sending-unfinished-allowed")).toBeInTheDocument()
    expect(screen.queryByText("tests-some-failed")).toBeNull()
    expect(screen.queryByRole("button", { name: "allow-sending-unfinished" })).toBeNull()
  })

  it("neither offers nor allows sending while the host still asks for a test run", () => {
    renderReport(FAILED_REPORT, "untested")
    expect(screen.queryByText("sending-unfinished-allowed")).toBeNull()
    expect(screen.queryByRole("button", { name: "allow-sending-unfinished" })).toBeNull()
  })

  it("moves focus to the confirmation once sending is allowed", () => {
    const onAllow = vi.fn()
    const { rerender } = render(
      <TestResultsContent
        report={FAILED_REPORT}
        isOutdated={false}
        sendGate="tests-failed"
        isSubmitAvailable
        onAllowSendingAnyway={onAllow}
      />,
    )
    fireEvent.click(screen.getByRole("button", { name: "allow-sending-unfinished" }))
    expect(onAllow).toHaveBeenCalled()
    rerender(
      <TestResultsContent
        report={FAILED_REPORT}
        isOutdated={false}
        sendGate="open"
        isSubmitAvailable
        onAllowSendingAnyway={onAllow}
      />,
    )
    const confirmation = screen.getByText("sending-unfinished-allowed").closest("[tabindex]")
    expect(confirmation).toHaveFocus()
  })

  it("offers sending anyway after a timeout, which blocks like failed tests", () => {
    renderReport(TIMED_OUT_REPORT, "timed-out")
    expect(screen.getByText("tests-timed-out")).toBeInTheDocument()
    expect(screen.getByRole("button", { name: "allow-sending-unfinished" })).toBeInTheDocument()
  })

  it("marks a timeout as outdated once the code has changed, without offering to send", () => {
    renderReport(TIMED_OUT_REPORT, "untested", { isOutdated: true })
    expect(screen.getByText("tests-outdated")).toBeInTheDocument()
    expect(screen.getByRole("button", { name: "previous-test-results" })).toBeInTheDocument()
    expect(screen.queryByRole("button", { name: "allow-sending-unfinished" })).toBeNull()
  })

  it("shows each test's readable name, its message, and its traceback on request", () => {
    renderReport(FAILED_REPORT, "tests-failed")
    expect(screen.getByText("Nimi kahdesti: syote pekka")).toBeInTheDocument()
    expect(
      screen.getByText(
        "Syötteellä Pekka ohjelman pitäisi tulostaa 2 riviä, mutta se tulosti 1 rivin:",
      ),
    ).toBeInTheDocument()
    // The output after the colon is program text, apart from the sentence.
    expect(screen.getByText("Pekka").tagName).toBe("PRE")
    expect(screen.queryByText(/test_nimi\.py/)).toBeNull()
    fireEvent.click(screen.getByRole("button", { name: "show-traceback" }))
    expect(screen.getByText(/test_nimi\.py/)).toBeInTheDocument()
  })

  it("keeps passed tests under an open disclosure", () => {
    renderReport(PASSED_REPORT, "open")
    expect(screen.getByRole("button", { name: "tests-count" })).toHaveAttribute(
      "aria-expanded",
      "true",
    )
    expect(screen.getByText("tests-all-passed")).toBeInTheDocument()
  })

  it("does not point at Submit while it is unavailable after a pass", () => {
    renderReport(PASSED_REPORT, "open", { isSubmitAvailable: false })
    expect(screen.getByText("tests-all-passed-short")).toBeInTheDocument()
    expect(screen.queryByText("tests-all-passed")).toBeNull()
  })

  it("keeps outdated results readable under their own disclosure", () => {
    renderReport(FAILED_REPORT, "untested", { isOutdated: true })
    expect(screen.getByText("tests-outdated")).toBeInTheDocument()
    expect(screen.getByRole("button", { name: "previous-test-results" })).toHaveAttribute(
      "aria-expanded",
      "true",
    )
    expect(screen.queryByRole("button", { name: "allow-sending-unfinished" })).toBeNull()
  })
  describe("asking for help", () => {
    const controls: PasteLinkControls = {
      link: null,
      isBusy: false,
      wasRemoved: false,
      failure: null,
      create: vi.fn(),
      remove: vi.fn(),
    }
    const pasteHelp: PasteHelpProps = { answerSaveStatus: "saved", pasteLink: controls }
    const withLink: PasteHelpProps = {
      answerSaveStatus: "saved",
      pasteLink: { ...controls, link: { url: "https://courses.example/s/abc", pasteId: "abc" } },
    }

    it.each([
      ["failing tests", FAILED_REPORT, "tests-failed"],
      ["tests that timed out", TIMED_OUT_REPORT, "timed-out"],
      ["tests that could not run", COULD_NOT_RUN_REPORT, "open"],
    ] as const)("is offered after %s", (_, report, sendGate) => {
      renderReport(report, sendGate, { pasteHelp })
      expect(screen.getByRole("button", { name: "need-help" })).toBeInTheDocument()
    })

    it("is not offered after passing tests", () => {
      renderReport(PASSED_REPORT, "open", { pasteHelp })
      expect(screen.queryByRole("button", { name: "need-help" })).toBeNull()
    })

    it("is not offered for outdated results", () => {
      renderReport(FAILED_REPORT, "tests-failed", { pasteHelp, isOutdated: true })
      expect(screen.queryByRole("button", { name: "need-help" })).toBeNull()
    })

    it.each([
      ["outdated results", FAILED_REPORT, "tests-failed", true],
      ["outdated problems", TIMED_OUT_REPORT, "timed-out", true],
      ["passing tests", PASSED_REPORT, "open", false],
    ] as const)(
      "keeps a link the student made removable beside %s, without offering a new one",
      (_, report, sendGate, isOutdated) => {
        renderReport(report, sendGate, { pasteHelp: withLink, isOutdated })
        expect(screen.getByRole("button", { name: "paste-remove-link" })).toBeInTheDocument()
        expect(screen.queryByRole("button", { name: "paste-create-link" })).toBeNull()
      },
    )

    it("is not offered when the host cannot make pastes", () => {
      renderReport(FAILED_REPORT, "tests-failed")
      expect(screen.queryByRole("button", { name: "need-help" })).toBeNull()
    })
  })
})
