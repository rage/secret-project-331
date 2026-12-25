"use client"

import "@testing-library/jest-dom"
import { QueryClient, QueryClientProvider } from "@tanstack/react-query"
import { fireEvent, render, screen } from "@testing-library/react"

import type { LtiToolCheck } from "@/generated/api/types.generated"
import { AppApiError } from "@/shared-module/common/errors/AppApiError"

import ToolCheck from "../ToolCheck"

const TOOL = "11111111-1111-4111-8111-111111111111"

const mockCheck = jest.fn<Promise<LtiToolCheck>, [unknown]>()

jest.mock("@/generated/api/@tanstack/react-query.generated", () => ({
  checkLtiToolMutation: () => ({ mutationFn: (options: unknown) => mockCheck(options) }),
}))

const checkNow = () => {
  render(
    <QueryClientProvider client={new QueryClient()}>
      <ToolCheck toolId={TOOL} />
    </QueryClientProvider>,
  )
  fireEvent.click(screen.getByRole("button", { name: "tool-health-check" }))
}

describe("ToolCheck", () => {
  test("shows what a check found", async () => {
    mockCheck.mockResolvedValue({
      login_url: { result: "working" },
      key_set: { result: "http_status", status: 502 },
    })
    checkNow()
    expect(await screen.findByText("tool-health-http-status")).toBeInTheDocument()
    const result = screen.getByRole("status")
    expect(result).toHaveTextContent("tool-health-working")
    expect(result).toHaveTextContent("tool-health-failing")
    expect(mockCheck).toHaveBeenCalledWith({ path: { id: TOOL } })
  })

  test("says when the check itself failed", async () => {
    mockCheck.mockRejectedValue(new AppApiError({ kind: "api", status: 500 }))
    checkNow()
    expect(await screen.findByText("tool-health-check-error")).toBeInTheDocument()
  })
})
