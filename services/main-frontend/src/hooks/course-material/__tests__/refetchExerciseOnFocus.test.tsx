"use client"

import { focusManager, QueryClient, QueryClientProvider } from "@tanstack/react-query"
import { act, renderHook, waitFor } from "@testing-library/react"
import type { PropsWithChildren } from "react"

import useCourseMaterialExerciseQuery from "../useCourseMaterialExerciseQuery"

const mockFetchExercise = jest.fn<Promise<unknown>, []>()

jest.mock("@/generated/course-material-api/@tanstack/react-query.generated", () => ({
  getCourseMaterialExerciseOptions: () => ({
    queryKey: ["exercise"],
    queryFn: () => mockFetchExercise(),
  }),
  getCourseMaterialExerciseQueryKey: () => ["exercise"],
}))

const comeBackToTheTab = () => {
  focusManager.setFocused(false)
  focusManager.setFocused(true)
}
/** What the browser does when focus moves from a frame to the page around it. */
const leaveTheFrame = () => window.dispatchEvent(new Event("focus"))

/** Shows the exercise, then comes back to it. Returns how often it was fetched. */
const fetchesAfter = async (comeBack: () => void, usesLtiTool: boolean) => {
  mockFetchExercise.mockReset().mockResolvedValue({
    exercise: { uses_lti_tool: usesLtiTool },
    current_exercise_slide: { exercise_tasks: [] },
  })
  // The app's own client does not refetch on focus either.
  const client = new QueryClient({ defaultOptions: { queries: { refetchOnWindowFocus: false } } })
  const wrapper = ({ children }: PropsWithChildren) => (
    <QueryClientProvider client={client}>{children}</QueryClientProvider>
  )
  const { result, unmount } = renderHook(() => useCourseMaterialExerciseQuery("id", true), {
    wrapper,
  })
  await waitFor(() => expect(result.current.isSuccess).toBe(true))
  await act(async () => {
    comeBack()
    await new Promise((resolve) => {
      setTimeout(resolve, 0)
    })
  })
  unmount()
  client.clear()
  return mockFetchExercise.mock.calls.length
}

afterEach(() => focusManager.setFocused(undefined))

describe.each([
  ["the tab", comeBackToTheTab],
  ["the page around a frame", leaveTheFrame],
])("useCourseMaterialExerciseQuery when the learner comes back to %s", (_, comeBack) => {
  it("fetches an exercise of an external tool again, since the tool may have scored it", async () => {
    expect(await fetchesAfter(comeBack, true)).toBe(2)
  })

  it("leaves other exercises alone", async () => {
    expect(await fetchesAfter(comeBack, false)).toBe(1)
  })
})
