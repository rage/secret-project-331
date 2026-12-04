"use client"

import "@testing-library/jest-dom"
import { QueryClient, QueryClientProvider } from "@tanstack/react-query"
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react"

import type { Chapter, CourseModule } from "@/generated/api/types.generated"

import NewChapterForm from "../NewChapterForm"

const mockCreateChapter = jest.fn().mockResolvedValue({})
const mockUpdateChapter = jest.fn().mockResolvedValue({})

jest.mock("@/generated/api/sdk.generated", () => ({
  createChapter: (...args: unknown[]) => mockCreateChapter(...args),
  updateChapter: (...args: unknown[]) => mockUpdateChapter(...args),
}))

const FROZEN_NOW = new Date(2026, 0, 15, 10, 30, 0)

/** Opens the calendar for a DateTimeLocalField group and clicks "Now" to commit the current time. */
function pickNow(groupName: string) {
  const group = screen.getByRole("group", { name: groupName })
  fireEvent.click(within(group).getByRole("button"))
  fireEvent.click(screen.getByRole("button", { name: "datePicker.now" }))
  fireEvent.keyDown(screen.getByRole("dialog"), { key: "Escape" })
}

// The submit button now lives in ChapterFormDialog's footer, outside this component, so tests
// submit the form directly rather than clicking a button that isn't rendered here.
function submitForm() {
  fireEvent.submit(document.querySelector("form") as HTMLFormElement)
}

function renderForm(props: Partial<React.ComponentProps<typeof NewChapterForm>> = {}) {
  const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } })
  const onSubmitForm = jest.fn()
  const utils = render(
    <QueryClientProvider client={queryClient}>
      <NewChapterForm
        courseId="course-1"
        onSubmitForm={onSubmitForm}
        chapterNumber={1}
        initialData={null}
        newRecord={true}
        courseModule={undefined}
        chapterUnlockRule={null}
        onCanSubmitChange={jest.fn()}
        {...props}
      />
    </QueryClientProvider>,
  )
  return { ...utils, onSubmitForm }
}

const PER_CHAPTER_MODULE = {
  id: "module-1",
  name: null,
  chapter_unlock_points_percentage: 50,
  completion_policy: {
    method: "by_requirements",
    course_module_id: "module-1",
    per_chapter: { points_percentage: 25, exercises_attempted_percentage: null },
  },
} as CourseModule

const EXISTING_CHAPTER: Chapter = {
  id: "chapter-1",
  course_id: "course-1",
  course_module_id: "module-1",
  chapter_number: 1,
  name: "Chapter 1",
  created_at: "2020-01-01T00:00:00.000Z",
  updated_at: "2020-01-01T00:00:00.000Z",
}

const percentageField = (label: string) => screen.getByRole("textbox", { name: label })

describe("NewChapterForm", () => {
  beforeEach(() => {
    jest.useFakeTimers().setSystemTime(FROZEN_NOW)
  })

  afterEach(() => {
    jest.useRealTimers()
    jest.clearAllMocks()
  })

  it("submits opens_at and deadline as full ISO strings when their checkboxes are checked", async () => {
    renderForm()

    fireEvent.change(document.querySelector('input[name="name"]') as HTMLInputElement, {
      target: { value: "Chapter 1" },
    })
    fireEvent.click(document.querySelector('input[name="has_opens_at"]') as HTMLInputElement)
    pickNow("label-opens-at")
    fireEvent.click(document.querySelector('input[name="has_deadline"]') as HTMLInputElement)
    pickNow("label-deadline")

    submitForm()

    await waitFor(() => expect(mockCreateChapter).toHaveBeenCalledTimes(1))
    const body = mockCreateChapter.mock.calls[0][0].body
    expect(body.opens_at).toBe(FROZEN_NOW.toISOString())
    expect(body.deadline).toBe(FROZEN_NOW.toISOString())
    expect(body.color).toBeNull()
  })

  it("submits null for opens_at, deadline and color when left unchecked", async () => {
    renderForm()

    fireEvent.change(document.querySelector('input[name="name"]') as HTMLInputElement, {
      target: { value: "Chapter 1" },
    })
    submitForm()

    await waitFor(() => expect(mockCreateChapter).toHaveBeenCalledTimes(1))
    const body = mockCreateChapter.mock.calls[0][0].body
    expect(body.opens_at).toBeNull()
    expect(body.deadline).toBeNull()
    expect(body.color).toBeNull()
  })

  it("preserves an existing opens_at when editing without touching the field", async () => {
    const initialData: Chapter = {
      id: "chapter-1",
      course_id: "course-1",
      course_module_id: "module-1",
      chapter_number: 1,
      name: "Chapter 1",
      created_at: "2020-01-01T00:00:00.000Z",
      updated_at: "2020-01-01T00:00:00.000Z",
      opens_at: "2025-06-01T08:15:00.000Z",
    }
    renderForm({ initialData, newRecord: false })

    submitForm()

    await waitFor(() => expect(mockUpdateChapter).toHaveBeenCalledTimes(1))
    const body = mockUpdateChapter.mock.calls[0][0].body
    expect(new Date(body.opens_at).toISOString()).toBe(
      new Date(initialData.opens_at!).toISOString(),
    )
  })

  it("sends both overrides as null when left empty, so they follow the module", async () => {
    renderForm({ courseModule: PER_CHAPTER_MODULE, chapterUnlockRule: "points_in_previous" })

    fireEvent.change(document.querySelector('input[name="name"]') as HTMLInputElement, {
      target: { value: "Chapter 1" },
    })
    submitForm()

    await waitFor(() => expect(mockCreateChapter).toHaveBeenCalledTimes(1))
    const body = mockCreateChapter.mock.calls[0][0].body
    expect(body.unlock_points_percentage_override).toBeNull()
    expect(body.completion_points_percentage_override).toBeNull()
  })

  it("keeps a chapter's overrides, including 0, when editing", async () => {
    renderForm({
      initialData: {
        ...EXISTING_CHAPTER,
        unlock_points_percentage_override: 0,
        completion_points_percentage_override: 40,
      },
      newRecord: false,
      courseModule: PER_CHAPTER_MODULE,
      chapterUnlockRule: "points_in_previous",
    })

    submitForm()

    await waitFor(() => expect(mockUpdateChapter).toHaveBeenCalledTimes(1))
    const body = mockUpdateChapter.mock.calls[0][0].body
    expect(body.unlock_points_percentage_override).toBe(0)
    expect(body.completion_points_percentage_override).toBe(40)
  })

  it("tells the module's percentages the overrides replace", () => {
    renderForm({ courseModule: PER_CHAPTER_MODULE, chapterUnlockRule: "points_in_previous" })

    expect(screen.getAllByText("chapter-unlock-override-help-with-module-value")).toHaveLength(1)
    expect(screen.getAllByText("chapter-override-help-with-module-value")).toHaveLength(1)
  })

  it("grays out overrides that have no effect, saying why", () => {
    renderForm({
      courseModule: {
        ...PER_CHAPTER_MODULE,
        completion_policy: { method: "teacher_adds" },
      },
      chapterUnlockRule: null,
    })

    expect(percentageField("label-chapter-unlock-points-percentage-override")).toBeDisabled()
    expect(percentageField("label-chapter-completion-points-percentage-override")).toBeDisabled()
    expect(screen.getByText("chapter-unlock-override-disabled-no-locking")).toBeInTheDocument()
    expect(screen.getByText("chapter-completion-override-disabled-overall")).toBeInTheDocument()
  })

  it("marks Name required and keeps submit enabled, showing the error on an empty submit", async () => {
    const onCanSubmitChange = jest.fn()
    renderForm({ onCanSubmitChange })

    expect(document.querySelector('input[name="name"]')).toHaveAttribute("aria-required", "true")
    expect(onCanSubmitChange).toHaveBeenLastCalledWith(true)

    submitForm()

    await waitFor(() => expect(screen.getByText("required-field")).toBeInTheDocument())
    expect(mockCreateChapter).not.toHaveBeenCalled()
  })
})
