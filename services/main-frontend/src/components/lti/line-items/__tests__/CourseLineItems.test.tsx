"use client"

import "@testing-library/jest-dom"
import { QueryClient, QueryClientProvider } from "@tanstack/react-query"
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react"

import type { LtiCourseLineItem, LtiScoreLogEntry } from "@/generated/api/types.generated"

import CourseLineItems from "../CourseLineItems"

let mockLineItems: LtiCourseLineItem[] = []
let mockEntries: LtiScoreLogEntry[] = []
const mockLogRequest = jest.fn()

jest.mock("@/generated/api/@tanstack/react-query.generated", () => ({
  listLtiCourseLineItemsOptions: () => ({
    queryKey: ["line-items"],
    queryFn: () => Promise.resolve(mockLineItems),
  }),
  listLtiLineItemScoreLogOptions: (options: unknown) => ({
    queryKey: ["log", options],
    queryFn: () => {
      mockLogRequest(options)
      return Promise.resolve({ data: mockEntries, total_count: 25, total_pages: 2 })
    },
  }),
}))

const lineItem: LtiCourseLineItem = {
  id: "line-item-1",
  link_title: "Label",
  score_maximum: 10,
  tool_name: "Simulator",
  exercise_id: "exercise-1",
  exercise_name: "Simulation",
  log_entry_count: 25,
}

const entry: LtiScoreLogEntry = {
  id: "entry-1",
  learner: { user_id: "user-1", first_name: "Ada", last_name: "Byron", email: "ada@example.com" },
  outcome: "deadline_passed",
  score_given: 7.5,
  score_maximum: 10,
  times_received: 3,
  first_received_at: "2026-12-22T10:00:00Z",
  last_received_at: "2026-12-23T10:00:00Z",
}

const renderSection = () =>
  render(
    <QueryClientProvider client={new QueryClient()}>
      <CourseLineItems courseId="course-1" />
    </QueryClientProvider>,
  )

const rowWith = (grid: HTMLElement, text: string) =>
  within(grid)
    .getAllByRole("row")
    .find((row) => row.textContent?.includes(text))

// The system spec locates these by the same roles and names.
describe("CourseLineItems", () => {
  beforeEach(() => {
    jest.clearAllMocks()
    mockEntries = [entry]
  })

  test("says that no tool can send scores", async () => {
    mockLineItems = []
    renderSection()
    expect(await screen.findByText("line-item-none")).toBeInTheDocument()
  })

  test("offers a log only where something is logged", async () => {
    mockLineItems = [
      lineItem,
      { ...lineItem, id: "line-item-2", exercise_name: "Quiet", log_entry_count: 0 },
      { ...lineItem, id: "line-item-3", exercise_id: null, exercise_name: "Gone" },
      { ...lineItem, id: "line-item-4", exercise_name: "" },
    ]
    renderSection()
    const grid = await screen.findByRole("grid", { name: "line-item-title" })
    expect(within(grid).getByRole("link", { name: "Simulation" })).toHaveAttribute(
      "href",
      "/manage/exercises/exercise-1/submissions",
    )
    const quiet = rowWith(grid, "Quiet")!
    expect(quiet).toHaveTextContent("line-item-log-empty")
    expect(within(quiet).queryByRole("button")).not.toBeInTheDocument()
    expect(grid).toHaveTextContent("line-item-removed-exercise")
    expect(grid).toHaveTextContent("line-item-unnamed-exercise")
    expect(grid).not.toHaveTextContent("Label")
  })

  test("shows page by page what became of the scores", async () => {
    mockLineItems = [lineItem]
    mockEntries = [
      entry,
      {
        ...entry,
        id: "entry-2",
        learner: null,
        outcome: "added_later",
        score_given: null,
        score_maximum: null,
      },
      {
        ...entry,
        id: "entry-3",
        learner: { user_id: "user-3", first_name: "Grace", last_name: "Hopper" },
        score_given: -1e300,
      },
    ]
    renderSection()
    fireEvent.click(await screen.findByRole("button", { name: "line-item-show-log-of" }))

    const dialog = await screen.findByRole("dialog", { name: "line-item-log-title" })
    const grid = await within(dialog).findByRole("grid", { name: "line-item-log-title" })
    const known = rowWith(grid, "Ada Byron")
    expect(known).toHaveTextContent("ada@example.com")
    expect(known).toHaveTextContent("line-item-outcome-deadline-passed")
    expect(known).toHaveTextContent("7.5 / 10")
    const unknown = rowWith(grid, "line-item-learner-not-in-course")
    expect(unknown).toHaveTextContent("line-item-outcome-other")
    expect(unknown).toHaveTextContent("line-item-no-score")
    expect(rowWith(grid, "Grace Hopper")).toHaveTextContent("-1E300 / 10")
    expect(dialog).toHaveTextContent("line-item-log-old-entries")

    fireEvent.click(within(dialog).getByRole("button", { name: /next/i }))
    await waitFor(() =>
      expect(mockLogRequest).toHaveBeenLastCalledWith({
        path: { course_id: "course-1", line_item_id: "line-item-1" },
        query: { page: 2, limit: 20 },
      }),
    )
  })
})
