"use client"

import "@testing-library/jest-dom"
import { QueryClient, QueryClientProvider } from "@tanstack/react-query"
import { render, screen, waitFor } from "@testing-library/react"

import PublishedVersionNotice from "../PublishedVersionNotice"

const mockGet = jest.fn()

jest.mock("@/components/lti/useLtiEnabled", () => ({
  useLtiEnabled: () => ({ isEnabled: true, isLoading: false }),
}))
jest.mock("@/generated/api/@tanstack/react-query.generated", () => ({
  getCourseLtiPublicationsOptions: () => ({
    queryKey: ["publications"],
    queryFn: () => mockGet(),
  }),
}))

const platform = (name: string, gradeSync: boolean | null) => ({
  registration_id: name,
  name,
  state: "active",
  grade_sync: gradeSync,
})

const renderNotice = () =>
  render(
    <QueryClientProvider client={new QueryClient()}>
      <PublishedVersionNotice courseId="course-1" />
    </QueryClientProvider>,
  )

describe("PublishedVersionNotice", () => {
  test("warns when the course is published, with or without scores", async () => {
    mockGet.mockResolvedValue({ platforms: [platform("Moodle", false), platform("Other", null)] })
    renderNotice()
    expect(await screen.findByText(/publish-version-title/)).toBeVisible()
    expect(screen.getByText("publish-version-description")).toBeVisible()
  })

  test("shows nothing for a course that is not published", async () => {
    mockGet.mockClear()
    mockGet.mockResolvedValue({ platforms: [platform("Moodle", null)] })
    const { container } = renderNotice()
    await waitFor(() => expect(mockGet).toHaveBeenCalled())
    expect(container).toBeEmptyDOMElement()
  })
})
