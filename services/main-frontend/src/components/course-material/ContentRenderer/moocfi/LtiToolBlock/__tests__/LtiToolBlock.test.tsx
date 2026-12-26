"use client"

import "@testing-library/jest-dom"
import { QueryClient, QueryClientProvider } from "@tanstack/react-query"
import { fireEvent, render, screen } from "@testing-library/react"
import type React from "react"

import type { LtiToolOnPage } from "@/generated/api/types.generated"
import LoginStateContext from "@/shared-module/common/contexts/LoginStateContext"

import LtiToolBlock from ".."

const LAUNCH_URL = "https://courses.example.com/launch"
const NOTICE_URL = "https://courses.example.com/notice"

const mockGetLtiToolOnPage = jest.fn()
let mockLtiIsOn = true
jest.mock("@/components/lti/useLtiEnabled", () => ({
  useLtiEnabled: () => ({ isEnabled: mockLtiIsOn, isLoading: false }),
}))
jest.mock("@/generated/api/sdk.generated", () => ({
  getLtiToolOnPage: (...args: unknown[]) => mockGetLtiToolOnPage(...args),
}))
jest.mock("next/navigation", () => ({
  usePathname: () => "/org/uh/courses/c/page",
  useSearchParams: () => new URLSearchParams(),
}))
jest.mock("jotai", () => ({ ...jest.requireActual("jotai"), useAtomValue: () => "page-1" }))
jest.mock("@/state/course-material/selectors", () => ({ currentPageIdAtom: {} }))

const renderBlock = (tool: Partial<LtiToolOnPage>, signedIn = true) => {
  mockGetLtiToolOnPage.mockResolvedValue({
    title: "Simulation",
    description: null,
    opens_in_new_window: false,
    launch_url: LAUNCH_URL,
    notice_url: NOTICE_URL,
    tool_origins: ["https://tool.example.com"],
    allow_media_capture: false,
    ...tool,
  })
  const props = {
    id: "i",
    data: {
      name: "moocfi/lti-tool",
      clientId: "i",
      isValid: true,
      innerBlocks: [],
      attributes: { resourceLinkId: "link-1" },
    },
  } as unknown as React.ComponentProps<typeof LtiToolBlock>
  return render(
    <QueryClientProvider client={new QueryClient()}>
      <LoginStateContext.Provider value={{ isLoading: false, refresh: jest.fn(), signedIn }}>
        <LtiToolBlock {...props} />
      </LoginStateContext.Provider>
    </QueryClientProvider>,
  )
}

const renderShown = async (...args: Parameters<typeof renderBlock>) => {
  renderBlock(...args)
  await screen.findByRole("heading", { name: "Simulation" })
}

describe("LtiToolBlock", () => {
  it("shows and asks nothing while LTI is off", () => {
    mockLtiIsOn = false
    const { container } = renderBlock({})
    mockLtiIsOn = true
    expect(container).toBeEmptyDOMElement()
    expect(mockGetLtiToolOnPage).not.toHaveBeenCalled()
  })

  it("loads the tool only after the user opens it", async () => {
    await renderShown({})
    expect(mockGetLtiToolOnPage).toHaveBeenCalledWith({
      path: { page_id: "page-1", link_id: "link-1" },
    })
    expect(screen.queryByTitle("Simulation")).not.toBeInTheDocument()
    fireEvent.click(screen.getByRole("button", { name: "tool-block-open" }))
    expect(screen.getByTitle("Simulation")).toHaveAttribute("src", LAUNCH_URL)
  })

  it("links to a new window when the teacher chose one", async () => {
    await renderShown({ opens_in_new_window: true })
    const link = screen.getByRole("link", { name: /tool-block-open/ })
    expect(link).toHaveAttribute("href", LAUNCH_URL)
    expect(link).toHaveAttribute("target", "_blank")
  })

  it("cannot be opened signed out", async () => {
    await renderShown({}, false)
    expect(screen.getByRole("link", { name: /tool-block-notice/ })).toHaveAttribute(
      "href",
      NOTICE_URL,
    )
    expect(screen.getByText("tool-block-sign-in")).toBeInTheDocument()
    expect(screen.getByRole("link", { name: "link-sign-in-button" })).toHaveAttribute(
      "href",
      expect.stringMatching(/^\/login\?return_to=.*%2Forg%2Fuh%2Fcourses%2Fc%2Fpage/),
    )
    expect(screen.queryByRole("button")).not.toBeInTheDocument()
  })

  it("says so when the tool is not available", async () => {
    await renderShown({ launch_url: null, notice_url: null })
    expect(screen.getByText("tool-block-unavailable")).toBeInTheDocument()
    expect(screen.queryByRole("link")).not.toBeInTheDocument()
    expect(screen.queryByRole("button")).not.toBeInTheDocument()
  })
})
