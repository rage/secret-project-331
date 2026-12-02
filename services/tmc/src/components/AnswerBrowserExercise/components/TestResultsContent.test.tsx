import { render, screen } from "@testing-library/react"
import { describe, expect, it, vi } from "vitest"

import type { SendGateStatus } from "@/util/sendGate"

import type { TestRunReport } from "../hooks/useTestRun"
import { TestResultsContent } from "./TestResultsContent"

const FAILED_REPORT: TestRunReport = {
  contents: "print(1)",
  problem: null,
  results: {
    status: "TESTS_FAILED",
    testResults: [
      { name: "HelloTest: test_hello", successful: false, points: [], message: "", exception: [] },
    ],
    logs: {},
  },
}

const renderWithGate = (sendGate: SendGateStatus) =>
  render(
    <TestResultsContent
      report={FAILED_REPORT}
      isOutdated={false}
      sendGate={sendGate}
      onAllowSendingAnyway={vi.fn()}
    />,
  )

describe("<TestResultsContent />", () => {
  it("offers sending the unfinished answer after failed tests", () => {
    renderWithGate("tests-failed")
    expect(screen.getByRole("button", { name: "allow-sending-unfinished" })).toBeDefined()
  })

  it("says sending is allowed only once the student has chosen it", () => {
    renderWithGate("open")
    expect(screen.getByText("sending-unfinished-allowed")).toBeDefined()
  })

  it("neither offers nor allows sending while the host still asks for a test run", () => {
    renderWithGate("untested")
    expect(screen.queryByText("sending-unfinished-allowed")).toBeNull()
    expect(screen.queryByRole("button", { name: "allow-sending-unfinished" })).toBeNull()
  })
})
