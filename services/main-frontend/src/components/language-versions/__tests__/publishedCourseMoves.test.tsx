"use client"

import "@testing-library/jest-dom"
import { QueryClient, QueryClientProvider } from "@tanstack/react-query"
import { fireEvent, render, screen, waitFor } from "@testing-library/react"
import type { ReactElement } from "react"

import type {
  CoursePublicationPlatform,
  JoinCandidate,
  JoinLanguageVersionPreview,
  LanguageVersionCourse,
  SplitLanguageVersionPreview,
} from "@/generated/api/types.generated"

import GuidedLinking from "../GuidedLinking"
import JoinCourseDialog from "../JoinCourseDialog"
import SplitCourseDialog from "../SplitCourseDialog"

const course = (id: string, language: string): LanguageVersionCourse => ({
  id,
  name: `Name of ${id}`,
  slug: id,
  language_code: language,
  course_language_group_id: `group-of-${id}`,
  can_edit: true,
  chapter_count: 0,
  page_count: 0,
  exercise_count: 0,
  created_at: "2026-01-01T00:00:00Z",
  is_draft: false,
  student_count: 0,
})

const THIS_COURSE = course("this", "en")
const MOVING = course("moving", "fi")
const LEFT_BEHIND = course("left", "sv")

let mockIsPublished = true
let mockMayTeach = true
let mockLeft: LanguageVersionCourse[] = []
const mockGetPublications = jest.fn()

const mockCandidates: JoinCandidate[] = [{ course: MOVING, reasons: [] }]

const mockJoinPreview = (): JoinLanguageVersionPreview => ({
  course: MOVING,
  language_versions: [THIS_COURSE],
  left_language_versions: mockLeft,
  expected_student_count: 0,
  students_in_both_count: 0,
  moved_data: [],
  unlinked_page_count: 0,
  unlinked_exercise_count: 0,
  is_published_to_platforms: mockIsPublished,
})

const mockSplitPreview = (): SplitLanguageVersionPreview => ({
  course: MOVING,
  remaining_courses: [THIS_COURSE],
  expected_student_count: 0,
  moved_data: [],
  unlinked_page_count: 0,
  unlinked_exercise_count: 0,
  is_published_to_platforms: mockIsPublished,
})

const mockPlatform = (name: string, gradeSync: boolean | null): CoursePublicationPlatform => ({
  registration_id: name,
  name,
  state: "active",
  grade_sync: gradeSync,
  learner_count: 0,
})

const mockTranslation = {
  t: (key: string, values: Record<string, unknown> = {}) =>
    [key, values["name"], values["platforms"]].filter(Boolean).join("|"),
  i18n: { language: "en" },
}

// A declaration, because the mocks below run before the constants of this file exist.
function mockMutation() {
  return { mutationFn: jest.fn() }
}

jest.mock("@/components/lti/useLtiEnabled", () => ({
  useLtiEnabled: () => ({ isEnabled: true, isLoading: false }),
}))
jest.mock("react-i18next", () => ({ useTranslation: () => mockTranslation }))

jest.mock("@/generated/api/@tanstack/react-query.generated", () => ({
  getCourseLtiPublicationsOptions: ({ path }: { path: { course_id: string } }) => ({
    queryKey: ["publications", path.course_id],
    queryFn: () => mockGetPublications(path.course_id),
  }),
  getLanguageVersionJoinCandidatesOptions: () => ({
    queryKey: ["candidates"],
    queryFn: () => Promise.resolve(mockCandidates),
  }),
  getLanguageVersionJoinPreviewOptions: ({ path }: { path: { joined_course_id: string } }) => ({
    queryKey: ["join", path.joined_course_id],
    queryFn: () => Promise.resolve(mockJoinPreview()),
  }),
  getLanguageVersionSplitPreviewOptions: () => ({
    queryKey: ["split"],
    queryFn: () => Promise.resolve(mockSplitPreview()),
  }),
  getLanguageVersionAiSuggestionsOptions: () => ({
    queryKey: ["suggestions"],
    queryFn: () =>
      Promise.resolve({ ai_status: "available", pages: [], exercises: [], unmatched_pages: [] }),
  }),
  postLanguageVersionExerciseLinksMutation: mockMutation,
  postLanguageVersionJoinMutation: mockMutation,
  postLanguageVersionPageLinksMutation: mockMutation,
  postLanguageVersionSplitMutation: mockMutation,
}))

const renderWithQueries = (element: ReactElement) =>
  render(
    <QueryClientProvider
      client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}
    >
      {element}
    </QueryClientProvider>,
  )

const pressContinue = async () => {
  const button = await screen.findByRole("button", { name: "language-versions-continue" })
  await waitFor(() => expect(button).toBeEnabled())
  fireEvent.click(button)
}

const openSplit = async () => {
  renderWithQueries(
    <SplitCourseDialog courseId={THIS_COURSE.id} splitCourseId={MOVING.id} onClose={jest.fn()} />,
  )
  await screen.findByText(/^language-versions-split-lead/)
}

const openJoin = async () => {
  renderWithQueries(
    <JoinCourseDialog
      courseId={THIS_COURSE.id}
      mode="teacher"
      courses={[THIS_COURSE]}
      open
      onClose={jest.fn()}
      onJoined={jest.fn()}
    />,
  )
  fireEvent.click(await screen.findByRole("radio", { name: /Name of moving/ }))
  await pressContinue()
  await screen.findByText(/^language-versions-join-becomes/)
}

const openGuided = async () => {
  renderWithQueries(
    <GuidedLinking
      courseId={THIS_COURSE.id}
      courses={[THIS_COURSE]}
      initialCandidateIds={[MOVING.id]}
      startAtPages={false}
      onExit={jest.fn()}
    />,
  )
  await pressContinue()
  await screen.findByRole("heading", { name: "language-versions-guided-pages-title" })
  await pressContinue()
  await screen.findByRole("heading", { name: "language-versions-guided-exercises-title" })
  await pressContinue()
  await screen.findByRole("heading", { name: "language-versions-guided-review-title" })
}

beforeEach(() => {
  window.HTMLElement.prototype.scrollIntoView = jest.fn()
  mockIsPublished = true
  mockMayTeach = true
  mockLeft = []
  mockGetPublications.mockReset()
  mockGetPublications.mockImplementation((id: string) => {
    if (!mockMayTeach) {
      return Promise.reject(new Error("Forbidden"))
    }
    const platforms =
      id === MOVING.id
        ? [mockPlatform("Moodle", false), mockPlatform("Canvas", true), mockPlatform("Other", null)]
        : []
    return Promise.resolve({ target: "course:group", platforms })
  })
})

describe.each([
  ["split", openSplit, /^language-versions-split-lead/],
  ["join", openJoin, /^language-versions-join-leaves-heading/],
  ["guided linking", openGuided, /^language-versions-join-leaves-heading/],
])("Moving a published course: %s", (_name, open, inPreview) => {
  test("names the platforms to those who may see them", async () => {
    await open()
    expect(
      await screen.findByText("publish-move-title|Name of moving|Moodle and Canvas"),
    ).toBeInTheDocument()
    expect(screen.getByText("publish-move-description")).toBeInTheDocument()
  })

  test("warns others without names", async () => {
    mockMayTeach = false
    await open()
    expect(
      await screen.findByText("publish-move-title-no-names|Name of moving"),
    ).toBeInTheDocument()
    await waitFor(() => expect(mockGetPublications).toHaveBeenCalledWith(MOVING.id))
    expect(screen.getByText("publish-move-description")).toBeInTheDocument()
    expect(screen.queryByText(/Moodle/)).not.toBeInTheDocument()
  })

  test("says nothing when the course is not published", async () => {
    mockIsPublished = false
    mockLeft = [LEFT_BEHIND]
    await open()
    await screen.findByText(inPreview)
    expect(screen.queryByText(/^publish-move/)).not.toBeInTheDocument()
    expect(mockGetPublications).not.toHaveBeenCalledWith(MOVING.id)
  })
})
