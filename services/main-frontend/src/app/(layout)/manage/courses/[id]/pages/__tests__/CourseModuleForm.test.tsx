"use client"

import "@testing-library/jest-dom"
import { QueryClient, QueryClientProvider } from "@tanstack/react-query"
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react"

import type { Course, LinkableExam, LinkedExam } from "@/generated/api/types.generated"

import CourseModuleForm from "../CourseModuleForm"
import type { ModuleView } from "../CourseModules"
import { NEW_MODULE_COMPLETION_SETTINGS } from "../moduleCompletionSettings"

const mockSetExamCourse = jest.fn()

jest.mock("@/generated/api/sdk.generated", () => ({
  getCourseExercises: () => Promise.resolve([]),
  getCourseLinkableExams: () => Promise.resolve([mockLinkableExam]),
  setExamCourse: (options: unknown) => mockSetExamCourse(options),
}))

const COURSE = {
  id: "course-1",
  is_draft: false,
  chapter_locking_enabled: false,
  chapter_unlock_rule: "lock_previous",
} as Course

const LINKS = {
  studentsTab: "/students",
  examsPage: "/org/uh",
  certificatesPage: "/certificates",
}

const EXAM_WITH_PASS_MARK: LinkedExam = {
  id: "exam-1",
  name: "Final exam",
  starts_at: null,
  ends_at: null,
  pass_mark: 30,
}

const mockLinkableExam: LinkableExam = {
  id: "exam-2",
  name: "Retake exam",
  starts_at: null,
  ends_at: null,
  pass_mark: null,
  linked_course_names: ["Other course"],
  hidden_linked_course_count: 0,
}

const moduleWith = (overrides: Partial<ModuleView>): ModuleView => ({
  id: "module-1",
  name: null,
  order_number: 0,
  firstChapter: 1,
  lastChapter: 1,
  isNew: false,
  ...NEW_MODULE_COMPLETION_SETTINGS,
  uh_course_code: "TKT-12345",
  ects_credits: 5,
  completion_registration_link_override: "https://example.org/register",
  ...overrides,
})

function renderForm(module: ModuleView, linkedExams: LinkedExam[] = []) {
  const onSubmitForm = jest.fn()
  const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } })
  render(
    <QueryClientProvider client={queryClient}>
      <CourseModuleForm
        mode="edit"
        module={module}
        chapters={[1]}
        creditRegistrationConfig={undefined}
        linkedExams={linkedExams}
        courseId="course-1"
        course={COURSE}
        chapterNumberById={new Map()}
        links={LINKS}
        canToggleCertificates
        onSubmitForm={onSubmitForm}
      />
    </QueryClientProvider>,
  )
  fireEvent.click(screen.getByRole("button", { name: "edit-module-named" }))
  return { onSubmitForm }
}

// Role queries by name are slow over this form in jsdom (seconds each), so the tests find
// elements by label or text.
const radio = (label: string | RegExp) => screen.getByLabelText(label, { selector: "input" })
const passMethod = (name: string) => radio(new RegExp(`^${name}`))

describe("CourseModuleForm", () => {
  it("switches to teacher-added completions for an exam outside the platform, and back", async () => {
    renderForm(moduleWith({ completion_method: "by_requirements", number_of_points_treshold: 10 }))
    expect(passMethod("pass-method-by-requirements")).toBeChecked()

    fireEvent.click(radio("yes"))
    fireEvent.click(radio(/^exam-location-examinarium/))

    await waitFor(() => expect(passMethod("pass-method-teacher-adds")).toBeChecked())
    expect(screen.getByText("pass-method-switched-outside-exam")).toBeInTheDocument()

    fireEvent.click(radio(/^no/))
    await waitFor(() => expect(passMethod("pass-method-by-requirements")).toBeChecked())
  })

  it("passes students by an exam with a pass mark and saves it as by_exam", async () => {
    const { onSubmitForm } = renderForm(moduleWith({ completion_method: "teacher_adds" }), [
      EXAM_WITH_PASS_MARK,
    ])

    fireEvent.click(radio("yes"))
    fireEvent.click(radio(/^exam-location-platform/))

    await waitFor(() => expect(passMethod("pass-method-by-exam")).toBeChecked())
    expect(screen.getByText("pass-method-switched-by-exam")).toBeInTheDocument()

    fireEvent.submit(document.querySelector("form") as HTMLFormElement)
    await waitFor(() =>
      expect(onSubmitForm).toHaveBeenCalledWith(
        "module-1",
        expect.objectContaining({
          completion_method: "by_exam",
          exam_requirement: "platform",
          number_of_points_treshold: null,
          credit_registration_route: "platform",
        }),
      ),
    )
  })

  it("links an exam picked from the organization's exams", async () => {
    mockSetExamCourse.mockResolvedValue(undefined)
    renderForm(moduleWith({ exam_requirement: "platform", completion_method: "by_exam" }))

    fireEvent.click(screen.getByText("link-an-exam"))
    fireEvent.click(await screen.findByText("placeholder-choose-exam"))
    fireEvent.click(within(screen.getByRole("listbox")).getByText(/Retake exam/))
    expect(screen.getByText("exam-also-used-in")).toBeInTheDocument()
    fireEvent.click(screen.getByText("button-link-exam"))

    await waitFor(() =>
      expect(mockSetExamCourse).toHaveBeenCalledWith(
        expect.objectContaining({ path: { id: "exam-2" }, body: { course_id: "course-1" } }),
      ),
    )
  })

  it("focuses the first field on Edit and returns focus to Edit on Cancel", () => {
    renderForm(moduleWith({ name: "Module A" }))

    expect(document.activeElement).toBe(document.querySelector('input[name="name"]'))

    fireEvent.click(screen.getByRole("button", { name: "button-text-cancel" }))

    expect(document.activeElement).toBe(screen.getByRole("button", { name: "edit-module-named" }))
  })

  it("focuses the name field of a create card on open", () => {
    render(
      <QueryClientProvider client={new QueryClient()}>
        <CourseModuleForm
          mode="create"
          module={moduleWith({ name: "" })}
          chapters={[1]}
          creditRegistrationConfig={undefined}
          linkedExams={[]}
          courseId="course-1"
          course={COURSE}
          chapterNumberById={new Map()}
          links={LINKS}
          canToggleCertificates={false}
          onSubmitForm={jest.fn()}
          onCancel={jest.fn()}
        />
      </QueryClientProvider>,
    )

    expect(document.activeElement).toBe(document.querySelector('input[name="name"]'))
  })
})
