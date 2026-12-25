"use client"

import "@testing-library/jest-dom"
import { QueryClient, QueryClientProvider } from "@tanstack/react-query"
import { act, render, screen } from "@testing-library/react"

import type { CoursePublicationPlatform } from "@/generated/api/types.generated"

import CourseLtiSection from "../CourseLtiSection"

const mockGetPublications = jest.fn()

const school: CoursePublicationPlatform = {
  registration_id: "id-of-school",
  name: "School",
  state: "active",
  grade_sync: true,
  report_mode: "points",
  learner_count: 0,
}

jest.mock("@/generated/api/@tanstack/react-query.generated", () => ({
  getCourseLtiPublicationsOptions: () => ({
    queryKey: ["publications"],
    queryFn: () => mockGetPublications(),
    retry: false,
  }),
  getCourseLtiLinkScoresOptions: () => ({
    queryKey: ["links"],
    queryFn: () => Promise.resolve([]),
  }),
  setCourseLtiReportModeMutation: () => ({ mutationFn: jest.fn() }),
  publishCourseToLtiPlatformMutation: () => ({ mutationFn: jest.fn() }),
  unpublishCourseFromLtiPlatformMutation: () => ({ mutationFn: jest.fn() }),
}))
jest.mock("../../line-items/CourseLineItems", () => ({
  __esModule: true,
  default: () => "Line items",
}))

const renderSection = () =>
  render(
    <QueryClientProvider client={new QueryClient()}>
      <CourseLtiSection courseId="course-1" />
    </QueryClientProvider>,
  )

test("the course's LTI tab has a level-one heading", () => {
  mockGetPublications.mockReturnValue(new Promise(() => {}))
  renderSection()
  expect(screen.getByRole("heading", { level: 1, name: "LTI" })).toBeVisible()
})

describe("what is below the platforms", () => {
  beforeEach(() => {
    jest.useFakeTimers()
    mockGetPublications.mockReset()
  })
  afterEach(() => jest.useRealTimers())

  test("appears together with them, also while the skeleton stays after the answer", async () => {
    const publications = { target: "course:group-1", platforms: [school], scores_per_minute: 60 }
    mockGetPublications.mockImplementation(
      () =>
        new Promise((resolve) => {
          setTimeout(resolve, 250, publications)
        }),
    )
    renderSection()
    // The skeleton shows its spinner before the answer, and then stays for a while.
    await act(() => jest.advanceTimersByTimeAsync(260))
    expect(screen.getByRole("status", { busy: true })).toBeInTheDocument()
    expect(screen.queryByText("course-score-description")).not.toBeInTheDocument()

    await act(() => jest.advanceTimersByTimeAsync(2000))
    expect(screen.getByText("School")).toBeInTheDocument()
    expect(screen.getByText("course-score-description")).toBeInTheDocument()
    // Fetched again, the platforms would not take clicks for a moment.
    expect(mockGetPublications).toHaveBeenCalledTimes(1)
  })

  test("is there although the platforms cannot be shown", async () => {
    mockGetPublications.mockRejectedValue(new Error("Forbidden"))
    renderSection()
    await act(() => jest.advanceTimersByTimeAsync(2000))
    expect(screen.getByText(/Line items/)).toBeInTheDocument()
    expect(mockGetPublications).toHaveBeenCalledTimes(1)
  })
})
