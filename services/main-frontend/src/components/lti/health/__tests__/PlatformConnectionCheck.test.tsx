"use client"

import "@testing-library/jest-dom"
import { QueryClient, QueryClientProvider } from "@tanstack/react-query"
import { fireEvent, render, screen } from "@testing-library/react"

import type { LtiConnectionCheck, LtiSendingPause } from "@/generated/api/types.generated"

import PlatformConnectionCheck from "../PlatformConnectionCheck"

const PLATFORM = "11111111-1111-4111-8111-111111111111"

const mockCheck = jest.fn((_options: unknown): Promise<LtiConnectionCheck> =>
  Promise.reject(new Error("not set")),
)
const mockOnChecked = jest.fn()

jest.mock("@/generated/api/@tanstack/react-query.generated", () => ({
  checkLtiPlatformConnectionMutation: () => ({
    mutationFn: (options: unknown) => mockCheck(options),
  }),
}))

const renderPanel = (pause: LtiSendingPause | null = null) =>
  render(
    <QueryClientProvider client={new QueryClient()}>
      <PlatformConnectionCheck platformId={PLATFORM} pause={pause} onChecked={mockOnChecked} />
    </QueryClientProvider>,
  )

describe("PlatformConnectionCheck", () => {
  beforeEach(() => {
    jest.clearAllMocks()
  })

  test("shows how each service answered", async () => {
    mockCheck.mockResolvedValue({
      is_complete: true,
      token: { outcome: "works", error_message: null, retry_at: null },
      line_items: {
        outcome: "refused",
        error_message: "The platform answered 403",
        retry_at: null,
      },
    })
    renderPanel()
    expect(screen.getByText("health-sending-not-paused")).toBeInTheDocument()
    fireEvent.click(screen.getByRole("button", { name: "health-check" }))
    expect(await screen.findByText("The platform answered 403")).toBeInTheDocument()
    const result = screen.getByRole("status")
    expect(result).toHaveTextContent("health-check-works")
    expect(result).toHaveTextContent("health-check-refused")
    expect(mockCheck).toHaveBeenCalledWith({ path: { registration_id: PLATFORM } })
    expect(mockOnChecked).toHaveBeenCalledTimes(1)
  })

  test("tells a service that the platform does not offer from a refusal", async () => {
    mockCheck.mockResolvedValue({
      is_complete: true,
      token: { outcome: "works", error_message: null, retry_at: null },
      line_items: { outcome: "not_offered", error_message: null, retry_at: null },
    })
    renderPanel()
    fireEvent.click(screen.getByRole("button", { name: "health-check" }))
    expect(await screen.findByText("health-check-not-offered")).toBeInTheDocument()
    expect(screen.queryByText("health-check-refused")).not.toBeInTheDocument()
    expect(screen.queryByText("health-check-not-captured")).not.toBeInTheDocument()
  })

  test("says when nothing could be checked", async () => {
    const notTried = { outcome: "not_captured", error_message: null, retry_at: null } as const
    mockCheck.mockResolvedValue({
      is_complete: false,
      token: notTried,
      line_items: notTried,
    })
    renderPanel()
    fireEvent.click(screen.getByRole("button", { name: "health-check" }))
    expect(await screen.findByText("health-check-incomplete")).toBeInTheDocument()
    expect(screen.queryByText("health-check-not-captured")).not.toBeInTheDocument()
  })

  test("tells a pause from a trial that is due", () => {
    const pause = {
      paused_until: "2100-01-01T00:00:00Z",
      failing_since: "2026-12-22T10:00:00Z",
      consecutive_failures: 5,
    }
    const { unmount } = renderPanel(pause)
    expect(screen.getByText("health-sending-paused")).toBeInTheDocument()
    expect(screen.getByText("health-sending-failing-since")).toBeInTheDocument()
    unmount()

    renderPanel({ ...pause, paused_until: "2026-12-22T10:05:00Z" })
    expect(screen.getByText("health-sending-trying")).toBeInTheDocument()
    expect(screen.queryByText("health-sending-paused-until")).not.toBeInTheDocument()
  })
})
