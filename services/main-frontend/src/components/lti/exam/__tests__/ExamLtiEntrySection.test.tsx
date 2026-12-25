"use client"

import "@testing-library/jest-dom"
import { QueryClient, QueryClientProvider } from "@tanstack/react-query"
import { fireEvent, render, screen, waitFor } from "@testing-library/react"

import type { ExamPublicationPlatform } from "@/generated/api/types.generated"

import ExamLtiEntrySection from "../ExamLtiEntrySection"

const mockPublish = jest.fn((_options: unknown) => Promise.resolve(null))
const mockUnpublish = jest.fn((_options: unknown) => Promise.resolve(null))
let mockPlatforms: ExamPublicationPlatform[] = []

jest.mock("@/generated/api/@tanstack/react-query.generated", () => ({
  getExamLtiPublicationsOptions: () => ({
    queryKey: ["publications"],
    queryFn: () => Promise.resolve({ target: "exam:exam-1", platforms: mockPlatforms }),
  }),
  getExamLtiScoresOptions: () => ({ queryKey: ["scores"] }),
  publishExamToLtiPlatformMutation: () => ({
    mutationFn: (options: unknown) => mockPublish(options),
  }),
  unpublishExamFromLtiPlatformMutation: () => ({
    mutationFn: (options: unknown) => mockUnpublish(options),
  }),
}))

const platform = (
  name: string,
  state: ExamPublicationPlatform["state"],
  gradeSync: boolean | null,
): ExamPublicationPlatform => ({
  registration_id: `id-of-${name}`,
  name,
  state,
  grade_sync: gradeSync,
})

const renderSection = (client = new QueryClient()) =>
  render(
    <QueryClientProvider client={client}>
      <ExamLtiEntrySection examId="exam-1" />
    </QueryClientProvider>,
  )

describe("ExamLtiEntrySection", () => {
  beforeEach(() => {
    jest.clearAllMocks()
  })

  test("offers publishing only to an active platform and hides the target until then", async () => {
    mockPlatforms = [platform("Moodle", "active", null), platform("Old", "inactive", null)]
    renderSection()
    fireEvent.click(await screen.findByRole("button", { name: "launch-publish: Moodle" }))
    await waitFor(() =>
      expect(mockPublish).toHaveBeenCalledWith({
        path: { exam_id: "exam-1", registration_id: "id-of-Moodle" },
        body: { grade_sync: true },
      }),
    )
    expect(screen.queryByRole("button", { name: "launch-publish: Old" })).not.toBeInTheDocument()
    expect(screen.getByText("launch-status-platform-inactive")).toBeInTheDocument()
    expect(screen.queryByText("target=exam:exam-1")).not.toBeInTheDocument()
  })

  test("has the scores section say anew whether scores are sent", async () => {
    mockPlatforms = [platform("Moodle", "active", null)]
    const client = new QueryClient()
    client.setQueryData(["scores"], { links: [] })
    renderSection(client)
    fireEvent.click(await screen.findByRole("button", { name: "launch-publish: Moodle" }))
    await waitFor(() => expect(client.getQueryState(["scores"])?.isInvalidated).toBe(true))
  })

  test("shows the line to paste and asks before it stops publishing", async () => {
    mockPlatforms = [platform("Moodle", "active", true)]
    renderSection()
    expect(await screen.findByText("target=exam:exam-1")).toBeInTheDocument()
    fireEvent.click(screen.getByRole("button", { name: "launch-unpublish: Moodle" }))
    expect(mockUnpublish).not.toHaveBeenCalled()
    fireEvent.click(await screen.findByRole("button", { name: "launch-unpublish" }))
    await waitFor(() =>
      expect(mockUnpublish).toHaveBeenCalledWith({
        path: { exam_id: "exam-1", registration_id: "id-of-Moodle" },
      }),
    )
  })
})
