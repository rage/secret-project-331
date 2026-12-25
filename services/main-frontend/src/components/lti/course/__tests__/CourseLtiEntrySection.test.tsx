"use client"

import "@testing-library/jest-dom"
import { QueryClient, QueryClientProvider } from "@tanstack/react-query"
import { fireEvent, render, screen, waitFor } from "@testing-library/react"

import type { CoursePublicationPlatform } from "@/generated/api/types.generated"

import CourseLtiEntrySection from "../CourseLtiEntrySection"

const mockPublish = jest.fn((_options: unknown) => Promise.resolve(null))
const mockUnpublish = jest.fn((_options: unknown) => Promise.resolve(null))
const mockSetReportMode = jest.fn((_options: unknown) => Promise.resolve(null))
let mockPlatforms: CoursePublicationPlatform[] = []

jest.mock("@/generated/api/@tanstack/react-query.generated", () => ({
  getCourseLtiPublicationsOptions: () => ({
    queryKey: ["publications"],
    queryFn: () =>
      Promise.resolve({
        target: "course:group-1",
        platforms: mockPlatforms,
        scores_per_minute: 60,
      }),
  }),
  publishCourseToLtiPlatformMutation: () => ({
    mutationFn: (options: unknown) => mockPublish(options),
  }),
  unpublishCourseFromLtiPlatformMutation: () => ({
    mutationFn: (options: unknown) => mockUnpublish(options),
  }),
  setCourseLtiReportModeMutation: () => ({
    mutationFn: (options: unknown) => mockSetReportMode(options),
  }),
}))

const translate = (key: string, values?: Record<string, unknown>) =>
  values && "minutes" in values ? `${key} ${values.learners} ${values.minutes}` : key

jest.mock("react-i18next", () => ({
  useTranslation: () => ({ t: translate }),
}))

const platform = (
  name: string,
  state: CoursePublicationPlatform["state"],
  gradeSync: boolean | null,
): CoursePublicationPlatform => ({
  registration_id: `id-of-${name}`,
  name,
  state,
  grade_sync: gradeSync,
  report_mode: gradeSync === null ? null : "points",
  learner_count: 121,
})

const renderSection = () =>
  render(
    <QueryClientProvider client={new QueryClient()}>
      <CourseLtiEntrySection courseId="course-1" />
    </QueryClientProvider>,
  )

const pathOf = (name: string) => ({ course_id: "course-1", registration_id: `id-of-${name}` })

describe("CourseLtiEntrySection", () => {
  beforeEach(() => {
    jest.clearAllMocks()
  })

  test("says so when there are no platforms", async () => {
    mockPlatforms = []
    renderSection()
    expect(await screen.findByText("publish-course-no-platforms")).toBeInTheDocument()
    expect(screen.queryByRole("list")).not.toBeInTheDocument()
  })

  test("offers publishing only to an active platform and hides the target until then", async () => {
    mockPlatforms = [platform("Moodle", "active", null), platform("Old", "inactive", null)]
    renderSection()
    fireEvent.click(await screen.findByRole("button", { name: "launch-publish: Moodle" }))
    await waitFor(() =>
      expect(mockPublish).toHaveBeenCalledWith({
        path: pathOf("Moodle"),
        body: { grade_sync: true },
      }),
    )
    expect(screen.queryByRole("button", { name: "launch-publish: Old" })).not.toBeInTheDocument()
    expect(screen.queryByText("target=course:group-1")).not.toBeInTheDocument()
  })

  test("shows the line to paste, turns scores off and asks before it stops publishing", async () => {
    mockPlatforms = [platform("Moodle", "active", true)]
    renderSection()
    expect(await screen.findByText("target=course:group-1")).toBeInTheDocument()
    fireEvent.click(screen.getByRole("button", { name: "launch-stop-sending-scores: Moodle" }))
    await waitFor(() =>
      expect(mockPublish).toHaveBeenCalledWith({
        path: pathOf("Moodle"),
        body: { grade_sync: false },
      }),
    )

    const unpublish = await screen.findByRole("button", { name: "launch-unpublish: Moodle" })
    await waitFor(() => expect(unpublish).toBeEnabled())
    fireEvent.click(unpublish)
    expect(mockUnpublish).not.toHaveBeenCalled()
    fireEvent.click(await screen.findByRole("button", { name: "launch-unpublish" }))
    await waitFor(() => expect(mockUnpublish).toHaveBeenCalledWith({ path: pathOf("Moodle") }))
  })

  test("tells what is reported only where scores are sent", async () => {
    mockPlatforms = [
      platform("School", "active", true),
      platform("Off", "active", false),
      platform("Unpublished", "active", null),
    ]
    renderSection()
    const change = await screen.findAllByRole("button", { name: /^report-mode-change/ })
    expect(change).toHaveLength(1)
    expect(change[0]).toHaveAccessibleName("report-mode-change: School")
    expect(screen.getByText("report-mode-title: report-mode-points")).toBeInTheDocument()
  })

  test("says how many grades are sent again and how long it takes before it changes what is reported", async () => {
    mockPlatforms = [platform("School", "active", true)]
    renderSection()
    fireEvent.click(await screen.findByRole("button", { name: "report-mode-change: School" }))
    const confirm = await screen.findByRole("button", { name: "report-mode-change" })
    expect(confirm).toBeDisabled()
    fireEvent.click(screen.getByRole("radio", { name: /report-mode-completion/ }))
    expect(await screen.findByText("report-mode-confirm-description 121 3")).toBeInTheDocument()
    expect(screen.getByText("report-mode-confirm-maximum")).toBeInTheDocument()
    expect(mockSetReportMode).not.toHaveBeenCalled()

    fireEvent.click(confirm)
    await waitFor(() =>
      expect(mockSetReportMode).toHaveBeenCalledWith({
        path: pathOf("School"),
        body: { report_mode: "completion" },
      }),
    )
    await waitFor(() => expect(confirm).not.toBeInTheDocument())
  })
})
