"use client"

import "@testing-library/jest-dom"
import { QueryClient, QueryClientProvider } from "@tanstack/react-query"
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react"

import type {
  ExamLink,
  ExamLtiScore,
  ExamPublicationPlatform,
} from "@/generated/api/types.generated"

import ExamLtiGradesSection from "../ExamLtiGradesSection"

const mockResend = jest.fn((_options: unknown) => Promise.resolve())
let mockEndsAt: string | null = null
let mockPlatforms: ExamPublicationPlatform[] = []
let mockLinks: ExamLink[] = []
let mockScores: ExamLtiScore[] = []

jest.mock("@/generated/api/@tanstack/react-query.generated", () => ({
  getExamOptions: () => ({
    queryKey: ["exam"],
    queryFn: () => Promise.resolve({ ends_at: mockEndsAt, grade_manually: true }),
  }),
  getExamLtiPublicationsOptions: () => ({
    queryKey: ["publications"],
    queryFn: () => Promise.resolve({ target: "exam:exam-1", platforms: mockPlatforms }),
  }),
  getExamLtiScoresOptions: () => ({
    queryKey: ["scores"],
    queryFn: () => Promise.resolve({ links: mockLinks, scores: mockScores }),
  }),
  setLtiScoresStoppedMutation: () => ({ mutationFn: () => Promise.resolve(null) }),
  resendLtiScoresMutation: () => ({ mutationFn: (options: unknown) => mockResend(options) }),
}))

const MOODLE = "id-of-moodle"
const LINK = "link-1"
const TIME = "2026-01-01T00:00:00Z"

const platform = (gradeSync: boolean | null): ExamPublicationPlatform => ({
  registration_id: MOODLE,
  name: "Moodle",
  state: "active",
  grade_sync: gradeSync,
})

const examLink = (overrides: Partial<ExamLink> = {}): ExamLink => ({
  resource_link_id: LINK,
  registration_id: MOODLE,
  platform_name: "Moodle",
  line_item: "confirmed",
  is_sending: true,
  ...overrides,
})

const score = (
  user: string,
  status: ExamLtiScore["status"],
  overrides: Partial<ExamLtiScore> = {},
): ExamLtiScore => ({
  id: `score-of-${user}`,
  resource_link_id: LINK,
  user_id: user,
  status,
  is_learner: true,
  ...overrides,
})

const failed = (status: number | null): Partial<ExamLtiScore> => ({
  last_error: `The platform answered ${status}`,
  last_http_status: status,
})

const renderSection = () =>
  render(
    <QueryClientProvider client={new QueryClient()}>
      <ExamLtiGradesSection examId="exam-1" />
    </QueryClientProvider>,
  )

const rowOf = async (user: string) => {
  const link = await screen.findByRole("link", { name: user })
  return within(link.closest("tr") as HTMLElement)
}

describe("ExamLtiGradesSection", () => {
  beforeEach(() => {
    jest.clearAllMocks()
    mockEndsAt = TIME
    mockPlatforms = [platform(true)]
    mockLinks = [examLink()]
    mockScores = []
  })

  test("says why each score is where it is and sends one again", async () => {
    mockScores = [
      score("waiting", "waiting"),
      score("ungraded", "waiting", { hold_reason: "grade_hidden" }),
      score("refused", "failing", failed(403)),
      score("not-enrolled", "given_up", failed(400)),
      score("teacher", "given_up", { ...failed(400), is_learner: false }),
      score("locked", "failing", failed(500)),
      score("unanswered", "failing", failed(null)),
    ]
    renderSection()
    expect((await rowOf("waiting")).getByText("grade-sync-state-waiting")).toBeInTheDocument()
    const refused = await rowOf("refused")
    expect(refused.getByText("grade-sync-state-retrying")).toBeInTheDocument()
    expect(refused.getByText("The platform answered 403")).toBeInTheDocument()
    expect((await rowOf("teacher")).getByText("grade-sync-state-failed")).toBeInTheDocument()
    for (const [user, text] of [
      ["ungraded", "grade-sync-hold-grade-hidden"],
      ["refused", "score-failure-access"],
      ["not-enrolled", "score-failure-not-enrolled"],
      ["teacher", "score-failure-not-learner"],
      ["locked", "score-failure-platform"],
      ["unanswered", "score-failure-no-answer"],
    ] as const) {
      expect((await rowOf(user)).getByText(text)).toBeInTheDocument()
    }

    // Voice control finds a button by its visible text, so the name must contain it.
    const resend = refused.getByRole("button")
    expect(resend).toHaveTextContent("grade-sync-resend")
    expect(resend).toHaveAccessibleName("grade-sync-resend: refused")

    fireEvent.click(resend)
    await waitFor(() =>
      expect(mockResend).toHaveBeenCalledWith({
        path: { id: LINK },
        body: { user_id: "refused" },
      }),
    )
  })

  test("names the learners", async () => {
    const ada = { first_name: "Ada", last_name: "Lovelace", email: "ada@example.com" }
    mockScores = [score("user-1", "sent", ada)]
    renderSection()
    expect((await rowOf("Ada Lovelace")).getByText("ada@example.com")).toBeInTheDocument()
    expect(
      screen.getByRole("button", { name: "grade-sync-resend: Ada Lovelace" }),
    ).toBeInTheDocument()
  })

  test("says which scores are stopped instead of offering to send them", async () => {
    mockLinks = [
      examLink({ line_item: "named", line_item_problem: "another_link", scores_stopped_at: TIME }),
    ]
    mockScores = [score("waiting", "waiting"), score("accepted", "sent")]
    renderSection()
    const waiting = await rowOf("waiting")
    expect(waiting.getByText("score-stop-stopped")).toBeInTheDocument()
    expect(waiting.queryByRole("button")).not.toBeInTheDocument()
    expect((await rowOf("accepted")).getByText("grade-sync-state-sent")).toBeInTheDocument()
    expect(screen.queryByText("grade-sync-line-item-refused")).not.toBeInTheDocument()
    expect(screen.getByRole("button")).toHaveAccessibleName("score-stop-start: Moodle")
  })

  test("sends the scores of everyone under one link again", async () => {
    mockLinks = [
      examLink({ context_title: "Autumn" }),
      examLink({ resource_link_id: "link-2", context_title: "Spring", link_title: "Retake" }),
    ]
    renderSection()
    const name = "grade-sync-resend: Moodle, Spring, Retake"
    fireEvent.click(await screen.findByRole("button", { name }))
    const dialog = within(await screen.findByRole("dialog"))
    fireEvent.click(dialog.getByRole("button", { name: "grade-sync-resend" }))
    await waitFor(() =>
      expect(mockResend).toHaveBeenCalledWith({ path: { id: "link-2" }, body: {} }),
    )
  })

  test("warns about a missing end time only where scores are sent", async () => {
    mockEndsAt = null
    const { unmount } = renderSection()
    expect(await screen.findByText("grade-sync-no-end-title")).toBeInTheDocument()
    unmount()

    mockPlatforms = [platform(false)]
    mockLinks = [examLink({ is_sending: false })]
    mockScores = [score("skipped", "nothing")]
    renderSection()
    expect(await screen.findByText("grade-sync-off")).toBeInTheDocument()
    expect(screen.queryByText("grade-sync-no-end-title")).not.toBeInTheDocument()
    expect((await rowOf("skipped")).queryByRole("button")).not.toBeInTheDocument()
  })

  test("shows nothing for an exam that is on no platform", async () => {
    mockPlatforms = [platform(null)]
    mockLinks = []
    const { container } = renderSection()
    await waitFor(() => expect(container.querySelector("*")).toBeNull())
  })
})
