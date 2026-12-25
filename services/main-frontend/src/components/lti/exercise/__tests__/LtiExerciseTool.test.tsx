"use client"

import "@testing-library/jest-dom"
import { QueryClient, QueryClientProvider } from "@tanstack/react-query"
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react"

import type { LtiToolOnPage } from "@/generated/api/types.generated"
import LoginStateContext from "@/shared-module/common/contexts/LoginStateContext"
import { AppApiError } from "@/shared-module/common/errors/AppApiError"

import LtiExerciseTool from "../LtiExerciseTool"

const LAUNCH_URL = "https://courses.example.com/launch"
const OPEN = { name: "tool-block-open" }

const mockGetLtiToolOfExercise = jest.fn()
jest.mock("@/generated/api/sdk.generated", () => ({
  getLtiToolOfExercise: (...args: unknown[]) => mockGetLtiToolOfExercise(...args),
}))
let mockSettings: { current_course_id: string } | null
jest.mock("jotai", () => ({ ...jest.requireActual("jotai"), useAtomValue: () => mockSettings }))
jest.mock("@/state/course-material/selectors", () => ({ materialSettingsAtom: {} }))

const tool: LtiToolOnPage = {
  title: "Simulation",
  description: "Run it twice.",
  opens_in_new_window: false,
  launch_url: LAUNCH_URL,
  notice_url: null,
  unavailable_reason: null,
  tool_origins: ["https://tool.example.com"],
  allow_media_capture: false,
}

let queryClient: QueryClient

const element = (signedIn = true) => (
  <QueryClientProvider client={queryClient}>
    <LoginStateContext.Provider value={{ isLoading: false, refresh: jest.fn(), signedIn }}>
      <LtiExerciseTool exerciseId="exercise-1" />
    </LoginStateContext.Provider>
  </QueryClientProvider>
)

beforeEach(() => {
  queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } })
  mockGetLtiToolOfExercise.mockReset().mockResolvedValue(tool)
  mockSettings = { current_course_id: "course-1" }
})

describe("LtiExerciseTool", () => {
  it("opens the tool, which stays open when the data is fetched again", async () => {
    render(element())
    fireEvent.click(await screen.findByRole("button", OPEN))
    expect(mockGetLtiToolOfExercise).toHaveBeenCalledWith({ path: { exercise_id: "exercise-1" } })
    expect(screen.getByText("Run it twice.")).toBeInTheDocument()
    const frame = screen.getByTitle("Simulation")
    expect(frame).toHaveAttribute("src", LAUNCH_URL)

    await act(() => queryClient.refetchQueries())
    expect(mockGetLtiToolOfExercise).toHaveBeenCalledTimes(2)
    expect(screen.getByTitle("Simulation")).toBe(frame)
  })

  it.each([
    ["tool_not_available", "tool-block-unavailable"],
    ["not_in_course", "tool-block-not-in-course"],
    ["chapter_not_unlocked", "tool-block-chapter-not-unlocked"],
  ] as const)("says why it cannot be opened: %s", async (reason, text) => {
    mockGetLtiToolOfExercise.mockResolvedValue({
      ...tool,
      launch_url: null,
      unavailable_reason: reason,
    })
    render(element())
    expect(await screen.findByText(text)).toBeInTheDocument()
    expect(screen.queryByRole("button")).not.toBeInTheDocument()
  })

  it("asks a guest to sign in", async () => {
    render(element(false))
    expect(await screen.findByText("tool-block-sign-in")).toBeInTheDocument()
    expect(screen.queryByRole("button", OPEN)).not.toBeInTheDocument()
  })

  it("can be opened once the learner has enrolled", async () => {
    mockSettings = null
    mockGetLtiToolOfExercise.mockResolvedValue({
      ...tool,
      launch_url: null,
      unavailable_reason: "not_in_course",
    })
    const { rerender } = render(element())
    await screen.findByText("tool-block-not-in-course")

    mockSettings = { current_course_id: "course-1" }
    mockGetLtiToolOfExercise.mockResolvedValue(tool)
    rerender(element())
    expect(await screen.findByRole("button", OPEN)).toBeInTheDocument()
  })

  it("says that an exercise without a tool has none to open", async () => {
    mockGetLtiToolOfExercise.mockRejectedValue(new AppApiError({ kind: "api", status: 404 }))
    render(element())
    expect(await screen.findByText("tool-block-unavailable")).toBeInTheDocument()
  })

  it("does not take another failure for a missing tool", async () => {
    mockGetLtiToolOfExercise.mockRejectedValue(new AppApiError({ kind: "api", status: 500 }))
    render(element())
    await waitFor(() => expect(screen.getByRole("alert")).toBeInTheDocument())
    expect(screen.queryByText("tool-block-unavailable")).not.toBeInTheDocument()
  })
})
