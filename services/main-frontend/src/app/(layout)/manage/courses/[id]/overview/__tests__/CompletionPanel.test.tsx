"use client"

import "@testing-library/jest-dom"
import { QueryClient, QueryClientProvider } from "@tanstack/react-query"
import { render, screen } from "@testing-library/react"

import type {
  Course,
  CourseCompletionOverview,
  CourseModuleCompletionOverview,
  SisuSetupProblem,
} from "@/generated/api/types.generated"

import CompletionPanel from "../CompletionPanel"

const mockOverview = jest.fn<Promise<CourseCompletionOverview>, []>()

jest.mock("@/generated/api/sdk.generated", () => ({
  getCourseCompletionOverview: () => mockOverview(),
}))

// Shows the values the how-sentence is built from, so the phrase the panel picks can be checked.
jest.mock("react-i18next", () => ({
  useTranslation: () => ({
    t: (key: string, options?: Record<string, unknown>) => {
      const shown = ["requirements", "percentage", "points", "exercises"].filter(
        (name) => options?.[name] !== undefined,
      )
      return shown.length === 0
        ? key
        : `${key}(${shown.map((name) => String(options?.[name])).join(", ")})`
    },
    i18n: { language: "en", changeLanguage: () => Promise.resolve() },
  }),
}))

const course = { id: "course-1", is_draft: false } as Course

const moduleWith = (
  overrides: Partial<CourseModuleCompletionOverview>,
): CourseModuleCompletionOverview => ({
  sisu_setup_problems: [],
  course_module_id: "module-1",
  name: null,
  order_number: 0,
  completion_method: "by_requirements",
  points_threshold: 10,
  exercises_attempted_threshold: null,
  per_chapter: null,
  chapters_with_exercises: 3,
  chapter_unlock_points_percentage: null,
  exam_requirement: "none",
  credit_registration_route: "platform",
  uh_course_code: "TKT-12345",
  ects_credits: 5,
  certification_enabled: true,
  has_registration_link: true,
  has_completions: true,
  not_yet_registered_count: 0,
  course_code_allowed: true,
  credit_registration_paused_at: null,
  credit_registration_pause_reason: null,
  ...overrides,
})

const sisuProblem = (
  check_id: SisuSetupProblem["check_id"],
  spec: Partial<SisuSetupProblem["spec"]> = {},
): SisuSetupProblem => ({
  check_id,
  first_seen_at: "2026-12-01T06:00:00Z",
  spec: {
    tier: "confirmed",
    fixed_by: "study_services",
    affects: "all",
    subject_kind: "assessment_item",
    ...spec,
  },
})

const NO_EXAMS = { count: 0, any_has_pass_mark: false } as const

function renderPanel(overview: CourseCompletionOverview) {
  mockOverview.mockResolvedValue(overview)
  const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } })
  render(
    <QueryClientProvider client={queryClient}>
      <CompletionPanel course={course} />
    </QueryClientProvider>,
  )
}

describe("CompletionPanel", () => {
  it("says all set when nothing needs attention", async () => {
    renderPanel({ modules: [moduleWith({})], exams: NO_EXAMS, can_view_registrations: true })
    expect(await screen.findByText("completion-all-set")).toBeInTheDocument()
    expect(screen.queryByText("needs-action-prefix")).not.toBeInTheDocument()
  })

  it("words a per-chapter requirement as a share of every chapter", async () => {
    renderPanel({
      modules: [
        moduleWith({
          points_threshold: null,
          per_chapter: { points_percentage: 25 },
        }),
      ],
      exams: NO_EXAMS,
      can_view_registrations: true,
    })
    expect(
      await screen.findByText(
        "completion-how-by-requirements(requirement-phrase-per-chapter-points(25%))",
      ),
    ).toBeInTheDocument()
  })

  it("words both per-chapter requirements in one phrase", async () => {
    renderPanel({
      modules: [
        moduleWith({
          points_threshold: null,
          per_chapter: { points_percentage: 25, exercises_attempted_percentage: 50 },
        }),
      ],
      exams: NO_EXAMS,
      can_view_registrations: true,
    })
    expect(
      await screen.findByText(
        "completion-how-by-requirements(requirement-phrase-per-chapter-both(25%, 50%))",
      ),
    ).toBeInTheDocument()
  })

  it("flags a per-chapter module with no chapter to count", async () => {
    renderPanel({
      modules: [
        moduleWith({
          points_threshold: null,
          per_chapter: { points_percentage: 25 },
          chapters_with_exercises: 0,
        }),
      ],
      exams: NO_EXAMS,
      can_view_registrations: true,
    })
    expect(await screen.findByText("problem-per-chapter-without-exercises")).toBeInTheDocument()
    expect(screen.getByText("completion-things-need-action")).toBeInTheDocument()
    expect(screen.queryByText("completion-to-check")).not.toBeInTheDocument()
  })

  it("doesn't flag an overall module without chapters with exercises", async () => {
    renderPanel({
      modules: [moduleWith({ chapters_with_exercises: 0 })],
      exams: NO_EXAMS,
      can_view_registrations: true,
    })
    expect(await screen.findByText("completion-all-set")).toBeInTheDocument()
    expect(screen.queryByText("problem-per-chapter-without-exercises")).not.toBeInTheDocument()
  })

  it("counts each problem once and keeps reminders apart", async () => {
    renderPanel({
      modules: [
        moduleWith({ course_module_id: "a", completion_method: "not_decided" }),
        moduleWith({
          course_module_id: "c",
          name: "Project",
          completion_method: "teacher_adds",
          exam_requirement: "examinarium",
          has_completions: false,
        }),
        moduleWith({
          course_module_id: "b",
          name: "Final exam",
          completion_method: "teacher_adds",
          exam_requirement: "examinarium",
          credit_registration_route: "external",
          has_completions: false,
          course_code_allowed: false,
        }),
      ],
      exams: NO_EXAMS,
      can_view_registrations: true,
    })
    expect(await screen.findByText("completion-things-need-action")).toBeInTheDocument()
    expect(screen.getByText("completion-to-check")).toBeInTheDocument()
    expect(screen.getByText("problem-not-decided")).toBeInTheDocument()
    expect(screen.getByText("problem-registered-from-examinarium")).toBeInTheDocument()
    expect(screen.getByText("check-examinarium-access")).toBeInTheDocument()
    // An external route registers nothing here, so its course code check is moot.
    expect(screen.queryByText("problem-course-code-not-accepted")).not.toBeInTheDocument()
  })

  it("flags confirmed Sisu setup problems and leaves informational ones out", async () => {
    renderPanel({
      modules: [
        moduleWith({
          course_module_id: "a",
          sisu_setup_problems: [
            sisuProblem("no_live_realisation"),
            sisuProblem("open_university_method_not_automatic"),
            sisuProblem("study_field_count", { tier: "informational" }),
          ],
        }),
        moduleWith({
          course_module_id: "b",
          name: "Project",
          sisu_setup_problems: [
            sisuProblem("module_grade_scale_mismatch", { fixed_by: "course_module_settings" }),
          ],
        }),
      ],
      exams: NO_EXAMS,
      can_view_registrations: true,
    })
    expect(await screen.findByText("completion-things-need-action")).toBeInTheDocument()
    // One line for the two problems out of the teacher's reach, one for the fixable grading.
    expect(screen.getAllByRole("link", { name: "problem-sisu-setup-details" })).toHaveLength(1)
    expect(screen.getAllByRole("link", { name: "problem-sisu-grading-mismatch-fix" })).toHaveLength(
      1,
    )
  })
})
