"use client"

import "@testing-library/jest-dom"
import { QueryClient, QueryClientProvider } from "@tanstack/react-query"
import { fireEvent, render, screen, waitFor } from "@testing-library/react"

import { getOwnLtiLinks, removeOwnLtiLink } from "@/generated/api/sdk.generated"

import LtiLinksSection from "../LtiLinksSection"

jest.mock("@/generated/api/sdk.generated", () => ({
  ...jest.requireActual("@/generated/api/sdk.generated"),
  getOwnLtiLinks: jest.fn(),
  removeOwnLtiLink: jest.fn(),
}))

const mockLinks = getOwnLtiLinks as unknown as jest.Mock
const mockRemove = removeOwnLtiLink as unknown as jest.Mock

const link = {
  id: "6b3c1f0e-8f3c-4f0e-9a51-0c6f3c1d2e4f",
  platform_name: "Mock Moodle",
  created_at: "2026-01-01T10:00:00Z",
  last_used_at: "2026-01-02T10:00:00Z",
  is_locked: false,
}

const renderSection = () =>
  render(
    <QueryClientProvider
      client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}
    >
      <LtiLinksSection />
    </QueryClientProvider>,
  )

beforeEach(() => jest.resetAllMocks())

describe("LtiLinksSection", () => {
  it("shows nothing without links", async () => {
    mockLinks.mockResolvedValue([])
    renderSection()
    await waitFor(() => expect(mockLinks).toHaveBeenCalled())
    expect(screen.queryByTestId("lti-links-section")).not.toBeInTheDocument()
  })

  it("says why a locked link cannot be removed", async () => {
    mockLinks.mockResolvedValue([{ ...link, is_locked: true }])
    renderSection()
    expect(await screen.findByText("link-settings-locked")).toBeVisible()
    expect(screen.queryByRole("button")).toBeNull()
  })

  it("removes a link only after the learner confirms", async () => {
    mockLinks.mockResolvedValueOnce([link]).mockResolvedValue([])
    mockRemove.mockResolvedValue(undefined)
    renderSection()
    expect(await screen.findByText("Mock Moodle")).toBeVisible()

    fireEvent.click(screen.getByRole("button", { name: "link-settings-remove-label" }))
    // The dialog is in the DOM before it has opened.
    await waitFor(() => expect(screen.getByText("link-settings-remove-description")).toBeVisible())
    expect(mockRemove).not.toHaveBeenCalled()

    fireEvent.click(screen.getByTestId("lti-link-remove-confirm-button"))
    await waitFor(() =>
      expect(mockRemove).toHaveBeenCalledWith(
        expect.objectContaining({ path: { link_id: link.id } }),
      ),
    )
    await waitFor(() => expect(screen.queryByTestId("lti-links-section")).not.toBeInTheDocument())
  })
})
