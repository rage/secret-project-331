"use client"

import "@testing-library/jest-dom"
import { fireEvent, render, screen, within } from "@testing-library/react"
import { axe, toHaveNoViolations } from "jest-axe"

import type {
  MyCreditRegistration,
  MyStudiesCourse,
  MyStudiesCourseModule,
} from "@/generated/api/types.generated"
import type {
  ChapterProgress,
  UserChapterLockingStatus,
  UserCourseProgress,
} from "@/generated/course-material-api/types.generated"

import StudiesCourseCard from "../StudiesCourseCard"

expect.extend(toHaveNoViolations)

// Resolves the real English strings of both namespaces the card uses.
jest.mock("react-i18next", () => {
  const en: Record<string, string> = {
    ...jest.requireActual("@/shared-module/common/locales/en/main-frontend.json"),
    ...jest.requireActual("@/shared-module/common/locales/en/credit-registration.json"),
  }
  const t = (key: string, options: Record<string, string | number> = {}) => {
    const count = options.count
    const pluralKey =
      typeof count === "number" ? `${key}_${new Intl.PluralRules("en").select(count)}` : null
    const template = (pluralKey && en[pluralKey]) ?? en[key] ?? key
    return template.replaceAll(/\{\{(\w+)\}\}/g, (_match, name: string) => String(options[name]))
  }
  return {
    useTranslation: () => ({
      t,
      i18n: { language: "en", changeLanguage: () => Promise.resolve() },
    }),
  }
})

const chapter = (overrides: Partial<ChapterProgress>): ChapterProgress => ({
  chapter_id: "chapter-1",
  chapter_name: "Getting started",
  chapter_number: 1,
  score_given: 9,
  score_maximum: 10,
  attempted_exercises: 5,
  total_exercises: 5,
  score_required: 7,
  score_required_percentage: 70,
  attempted_required: 4,
  attempted_required_percentage: 80,
  meets_requirement: true,
  unlock_points_required: 8,
  unlock_points_percentage: 80,
  meets_unlock_requirement: true,
  opens_after_chapter_id: null,
  pending_review_count: 0,
  ...overrides,
})

const chapters: ChapterProgress[] = [
  chapter({}),
  chapter({
    chapter_id: "chapter-2",
    chapter_name: "Variables and types",
    chapter_number: 2,
    score_given: 7.5,
    score_maximum: 12,
    attempted_exercises: 4,
    score_required: 8.4,
    unlock_points_required: 9.6,
    meets_requirement: false,
    meets_unlock_requirement: false,
    opens_after_chapter_id: "chapter-1",
    pending_review_count: 1,
  }),
  chapter({
    chapter_id: "chapter-3",
    chapter_name: "Control flow",
    chapter_number: 3,
    score_given: 0,
    score_maximum: 15,
    attempted_exercises: 0,
    score_required: 10.5,
    unlock_points_required: 12,
    meets_requirement: false,
    meets_unlock_requirement: false,
    opens_after_chapter_id: "chapter-2",
  }),
  chapter({
    chapter_id: "chapter-5",
    chapter_name: "Lists and loops",
    chapter_number: 5,
    score_given: 0,
    score_maximum: 14,
    attempted_exercises: 0,
    score_required: 9.8,
    meets_requirement: false,
    opens_after_chapter_id: "chapter-3",
  }),
]

const lockStatus = (
  chapterId: string,
  status: UserChapterLockingStatus["status"],
  lockedByTeacher = false,
): UserChapterLockingStatus => ({
  id: `status-${chapterId}`,
  user_id: "user-1",
  chapter_id: chapterId,
  course_id: "course-1",
  status,
  locked_by_teacher: lockedByTeacher,
  created_at: "2026-01-01T00:00:00Z",
  updated_at: "2026-01-01T00:00:00Z",
  deleted_at: null,
})

const progress: UserCourseProgress = {
  course_module_id: "module-default",
  course_module_name: "Default",
  course_module_order_number: 0,
  score_given: 16.5,
  score_maximum: 51,
  total_exercises: 20,
  attempted_exercises: 9,
  completion_method: "by_requirements",
  per_chapter: { points_percentage: 70, exercises_attempted_percentage: 80 },
  chapter_requirement_counts: { met: 1, total: 4, unmet_chapter_numbers: [2, 3, 5] },
  requirements_met: false,
  chapters,
}

let mockProgress: UserCourseProgress[] | undefined = [progress]

jest.mock("@/hooks/course-material/useOwnCourseProgress", () => ({
  ...jest.requireActual("@/hooks/course-material/useOwnCourseProgress"),
  useOwnCourseProgress: () => ({ data: mockProgress }),
}))

jest.mock("@/hooks/course-material/useUserChapterLocks", () => ({
  ...jest.requireActual("@/hooks/course-material/useUserChapterLocks"),
  useUserChapterLocks: () => ({
    data: [
      lockStatus("chapter-1", "unlocked"),
      lockStatus("chapter-2", "unlocked"),
      lockStatus("chapter-3", "not_unlocked_yet"),
      lockStatus("chapter-5", "not_unlocked_yet", true),
    ],
  }),
}))

const courseModule: MyStudiesCourseModule = {
  course_module_id: "module-default",
  name: null,
  order_number: 0,
  ects_credits: 5,
  supports_credit_registration: false,
  is_credit_registration_starting: false,
  score_given: 16.5,
  score_maximum: 51,
  total_exercises: 20,
  attempted_exercises: 9,
  completion_method: "by_requirements",
  per_chapter: { points_percentage: 70, exercises_attempted_percentage: 80 },
  chapter_requirement_counts: { met: 1, total: 4, unmet_chapter_numbers: [2, 3, 5] },
  requirements_met: false,
  completion: null,
}

const course: MyStudiesCourse = {
  course_id: "course-1",
  course_name: "Introduction to Programming",
  course_slug: "intro-to-programming",
  organization_slug: "uh-cs",
  language_code: "en",
  first_enrolled_at: "2025-09-03T10:00:00Z",
  is_current: true,
  hidden: false,
  current_course_instance_id: "instance-1",
  chapter_locking_enabled: true,
  supports_credit_registration: false,
  exam_passed: null,
  modules: [courseModule],
}

const renderCard = () =>
  render(
    <StudiesCourseCard
      course={course}
      registrationByCourseModuleId={new Map<string, MyCreditRegistration>()}
    />,
  )

describe("StudiesCourseCard, module counted per chapter", () => {
  beforeEach(() => {
    mockProgress = [progress]
  })

  it("shows one row per chapter instead of the module's totals and a dialog", () => {
    const { container } = renderCard()
    const list = container.querySelector("ol") as HTMLElement
    expect(within(list).getAllByRole("listitem")).toHaveLength(4)
    expect(screen.queryByRole("button", { name: /requirements by chapter/i })).toBeNull()
    // Two bars per chapter and none for the module's totals.
    expect(screen.getAllByRole("progressbar")).toHaveLength(8)
    expect(screen.queryByText("16.5 / 51")).toBeNull()
    expect(
      screen.getByText(
        "Completion requirements: 70% of the points and 80% of the exercises attempted in every chapter.",
      ),
    ).toBeInTheDocument()
  })

  it("explains each row behind a ? named for its chapter", () => {
    renderCard()
    const about = screen.getByRole("button", { name: "About chapter 2, Variables and types" })
    expect(about).toHaveAttribute("aria-expanded", "false")
    expect(about).toHaveAccessibleDescription(
      expect.stringContaining("0.9 more points to meet the 70% completion requirement"),
    )
    fireEvent.click(about)
    expect(about).toHaveAttribute("aria-expanded", "true")
    fireEvent.keyDown(document.body, { key: "Escape" })
    expect(about).toHaveAttribute("aria-expanded", "false")
  })

  it("makes each state icon its own toggletip", () => {
    renderCard()
    expect(screen.getByRole("button", { name: "1 answer waiting for review" })).toHaveAttribute(
      "aria-expanded",
      "false",
    )
    const notOpen = screen.getByRole("button", { name: "Not open yet" })
    expect(notOpen).toHaveAccessibleDescription(
      expect.stringMatching(
        /^Not open yet\. Opens when you have 9\.6 of the 12 points in chapter 2/,
      ),
    )
    fireEvent.click(notOpen)
    expect(notOpen).toHaveAttribute("aria-expanded", "true")
    expect(screen.getByRole("button", { name: "Closed by your teacher" })).toBeInTheDocument()
  })

  it("draws no yellow zone for a chapter that is not open", () => {
    renderCard()
    const row = screen
      .getByRole("button", { name: "About chapter 3, Control flow" })
      .closest("li") as HTMLElement
    expect(row).toHaveTextContent("Not open yet")
    expect(within(row).getByRole("progressbar", { name: "Points" })).toHaveAttribute(
      "aria-valuetext",
      expect.stringMatching(/^0 of 15 points\./),
    )
    expect(row.querySelector("[data-meter-missing]")).toBeNull()
    const below = screen
      .getByRole("button", { name: "About chapter 2, Variables and types" })
      .closest("li") as HTMLElement
    expect(below.querySelector("[data-meter-missing]")).not.toBeNull()
  })

  it("falls back to the chapter counts while the rows can't be loaded", () => {
    mockProgress = undefined
    renderCard()
    expect(screen.getByText("Requirement met in 1 of 4 chapters")).toBeInTheDocument()
    expect(screen.getByText("Still missing: chapters 2, 3, and 5")).toBeInTheDocument()
  })

  it("has no axe violations", async () => {
    const { container } = renderCard()
    expect(await axe(container)).toHaveNoViolations()
  })
})
