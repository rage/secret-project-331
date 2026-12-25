"use client"

import "@testing-library/jest-dom"
import { QueryClient, QueryClientProvider } from "@tanstack/react-query"
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react"

import type {
  CourseLinkScores as LinkScores,
  CoursePublicationPlatform,
} from "@/generated/api/types.generated"
import { AppApiError } from "@/shared-module/common/errors/AppApiError"

import CourseLinkScores from "../CourseLinkScores"

const mockGetLinks = jest.fn<Promise<LinkScores[]>, []>()
const mockResend = jest.fn((_options: unknown) => Promise.resolve())
const mockStop = jest.fn((_options: unknown) => Promise.resolve(null))
let mockPlatforms: CoursePublicationPlatform[] = []

jest.mock("@/generated/api/@tanstack/react-query.generated", () => ({
  getCourseLtiPublicationsOptions: () => ({ queryKey: ["publications"] }),
  getCourseLtiLinkScoresOptions: () => ({ queryKey: ["links"], queryFn: () => mockGetLinks() }),
  setLtiScoresStoppedMutation: () => ({ mutationFn: (options: unknown) => mockStop(options) }),
  resendLtiScoresMutation: () => ({ mutationFn: (options: unknown) => mockResend(options) }),
}))

const platform = (gradeSync: boolean | null): CoursePublicationPlatform => ({
  registration_id: "id-of-moodle",
  name: "Moodle",
  state: "active",
  grade_sync: gradeSync,
  learner_count: 0,
})

const link = (id: string, overrides: Partial<LinkScores> = {}): LinkScores => ({
  resource_link_id: id,
  kind: "course",
  title: "Algebra",
  platform_name: "Moodle",
  line_item: "confirmed",
  waiting_learners: 0,
  failed_learners: 0,
  ...overrides,
})

const renderSection = () =>
  render(
    <QueryClientProvider
      client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}
    >
      <CourseLinkScores courseId="course-1" platforms={mockPlatforms} />
    </QueryClientProvider>,
  )

const RESEND = "grade-sync-resend"

const askToResend = async () => {
  fireEvent.click(await screen.findByRole("button", { name: /^grade-sync-resend: / }))
  return within(await screen.findByRole("dialog"))
}

describe("CourseLinkScores", () => {
  beforeEach(() => {
    jest.clearAllMocks()
    mockPlatforms = [platform(true)]
    mockGetLinks.mockResolvedValue([link("link-1", { waiting_learners: 7, failed_learners: 4 })])
  })

  test("asks first, sends the link's scores again and fetches the numbers again", async () => {
    renderSection()
    expect(await screen.findByText("7")).toBeInTheDocument()
    expect(screen.getByText("4")).toBeInTheDocument()
    const dialog = await askToResend()
    expect(dialog.getByText("course-score-resend-confirm-description")).toBeInTheDocument()
    expect(mockResend).not.toHaveBeenCalled()
    expect(mockGetLinks).toHaveBeenCalledTimes(1)

    mockGetLinks.mockResolvedValue([link("link-1", { waiting_learners: 11 })])
    fireEvent.click(dialog.getByRole("button", { name: RESEND }))
    await waitFor(() =>
      expect(mockResend).toHaveBeenCalledWith({ path: { id: "link-1" }, body: {} }),
    )
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument())
    expect(await screen.findByText("11")).toBeInTheDocument()
  })

  test("sends nothing when the confirmation is canceled", async () => {
    renderSection()
    const dialog = await askToResend()
    fireEvent.click(dialog.getByRole("button", { name: "button-cancel" }))
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument())
    expect(mockResend).not.toHaveBeenCalled()
  })

  test("keeps the confirmation open for another try after an error", async () => {
    mockResend.mockRejectedValueOnce(new Error("no connection"))
    renderSection()
    const dialog = await askToResend()
    fireEvent.click(dialog.getByRole("button", { name: RESEND }))
    await waitFor(() => expect(mockResend).toHaveBeenCalledTimes(1))
    await waitFor(() => expect(dialog.getByRole("button", { name: RESEND })).toBeEnabled())
    expect(mockGetLinks).toHaveBeenCalledTimes(1)
    fireEvent.click(dialog.getByRole("button", { name: RESEND }))
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument())
    expect(mockResend).toHaveBeenCalledTimes(2)
  })

  test("says what is wrong with a grade column", async () => {
    mockGetLinks.mockResolvedValue([
      link("link-1", { line_item: "named" }),
      link("link-2", { line_item: "named", line_item_problem: "another_link" }),
      link("link-3", { line_item: "named", line_item_problem: "no_owner" }),
      link("link-4", { line_item: "named", line_item_problem: "no_scope" }),
      link("link-5", { line_item: "named", line_item_problem: "gone" }),
      link("link-6", { line_item_problem: "another_link" }),
    ])
    renderSection()
    for (const text of ["waiting", "refused", "no-owner", "no-scope", "gone", "another"]) {
      expect(await screen.findByText(`grade-sync-line-item-${text}`)).toBeInTheDocument()
    }
    expect(screen.getAllByRole("button", { name: /^grade-sync-resend: / })).toHaveLength(6)
  })

  test("says why the latest score was not sent", async () => {
    mockGetLinks.mockResolvedValue([
      link("link-1", {
        failed_learners: 1,
        last_error: "The platform answered 422",
        last_http_status: 422,
      }),
    ])
    renderSection()
    expect(await screen.findByText("course-score-latest-failure")).toBeInTheDocument()
  })

  test("offers only to start the scores of a stopped link", async () => {
    mockGetLinks.mockResolvedValue([
      link("link-1", { line_item: "named", scores_stopped_at: "2026-01-02T00:00:00Z" }),
    ])
    renderSection()
    expect(await screen.findByText(/^score-stop-stopped/)).toBeInTheDocument()
    expect(screen.queryByText("grade-sync-line-item-waiting")).not.toBeInTheDocument()
    fireEvent.click(screen.getByRole("button", { name: /^score-stop-start: / }))
    const dialog = within(await screen.findByRole("dialog"))
    expect(dialog.getByText("score-stop-start-body")).toBeInTheDocument()
    fireEvent.click(dialog.getByRole("button", { name: "score-stop-start" }))
    await waitFor(() =>
      expect(mockStop).toHaveBeenCalledWith({
        path: { id: "link-1" },
        body: { is_stopped: false },
      }),
    )
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument())
    expect(screen.queryByRole("button", { name: /^grade-sync-resend: / })).not.toBeInTheDocument()
  })

  test("asks before it stops the scores of a link", async () => {
    renderSection()
    fireEvent.click(await screen.findByRole("button", { name: /^score-stop-stop: / }))
    const dialog = within(await screen.findByRole("dialog"))
    expect(dialog.getByText("score-stop-stop-body")).toBeInTheDocument()
    expect(mockStop).not.toHaveBeenCalled()
    fireEvent.click(dialog.getByRole("button", { name: "score-stop-stop" }))
    await waitFor(() =>
      expect(mockStop).toHaveBeenCalledWith({ path: { id: "link-1" }, body: { is_stopped: true } }),
    )
    await waitFor(() => expect(mockGetLinks).toHaveBeenCalledTimes(2))
  })

  test("each button says which link it is for", async () => {
    mockGetLinks.mockResolvedValue([
      link("link-1", { context_title: "Autumn" }),
      link("link-2", { context_title: "Spring" }),
      link("link-3", { context_title: "Spring" }),
      link("link-4", { line_item: "missing", kind: "page", title: "Without a column" }),
    ])
    renderSection()
    const buttons = await screen.findAllByRole("button", { name: /^grade-sync-resend: / })
    expect(buttons).toHaveLength(3)
    const names = buttons.map((button) => button.getAttribute("aria-label"))
    // Voice control finds a button by its visible text, so the name must contain it.
    expect(names.every((name) => name?.startsWith(`${RESEND}: `))).toBe(true)
    expect(names[0]).toContain("Autumn")
    expect(screen.getByText("grade-sync-no-line-item")).toBeInTheDocument()

    fireEvent.click(buttons[1] as HTMLElement)
    const dialog = within(await screen.findByRole("dialog"))
    fireEvent.click(dialog.getByRole("button", { name: RESEND }))
    await waitFor(() =>
      expect(mockResend).toHaveBeenCalledWith({ path: { id: "link-2" }, body: {} }),
    )
  })

  test("tells activities with the same content apart by the platform's titles", async () => {
    mockGetLinks.mockResolvedValue([
      link("link-1", { context_title: "Autumn", link_title: "Week 1" }),
      link("link-2", { context_title: "Autumn", link_title: "<b>Week 2</b>" }),
      link("link-3", { context_title: "Autumn" }),
    ])
    renderSection()
    expect(await screen.findByText("Week 1")).toBeInTheDocument()
    expect(screen.getByText("<b>Week 2</b>")).toBeInTheDocument()
    const names = screen
      .getAllByRole("button", { name: /^score-stop-stop: / })
      .map((button) => button.getAttribute("aria-label"))
    const common = "score-stop-stop: picker-whole-course, Moodle, Autumn"
    expect(names).toEqual([`${common}, Week 1`, `${common}, <b>Week 2</b>`, common])
  })

  test("says what is missing to a teacher of only some language versions", async () => {
    mockGetLinks.mockRejectedValue(new AppApiError({ kind: "api", status: 403 }))
    renderSection()
    expect(await screen.findByText("course-score-forbidden")).toBeInTheDocument()
    expect(screen.queryByRole("table")).not.toBeInTheDocument()
  })

  test("shows nothing when the course's scores go to no platform", async () => {
    mockPlatforms = [platform(false), platform(null)]
    const { container } = renderSection()
    await waitFor(() => expect(container).toBeEmptyDOMElement())
    expect(mockGetLinks).not.toHaveBeenCalled()
  })
})
