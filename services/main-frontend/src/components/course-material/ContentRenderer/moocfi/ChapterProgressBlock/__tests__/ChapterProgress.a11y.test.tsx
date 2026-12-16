"use client"

import "@testing-library/jest-dom"
import { render, screen } from "@testing-library/react"
import { axe, toHaveNoViolations } from "jest-axe"

import type {
  ChapterProgress as ChapterProgressData,
  UserCourseProgress,
} from "@/generated/course-material-api/types.generated"

import ChapterProgress from "../ChapterProgress"

expect.extend(toHaveNoViolations)

let mockLanguage = "en"

// Resolves the real English strings, so assertions read as the student would hear them.
jest.mock("react-i18next", () => {
  const en: Record<string, string> = jest.requireActual(
    "@/shared-module/common/locales/en/main-frontend.json",
  )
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
      i18n: { language: mockLanguage, changeLanguage: () => Promise.resolve() },
    }),
  }
})

const chapter = (overrides: Partial<ChapterProgressData> = {}): ChapterProgressData => ({
  chapter_id: "chapter-2",
  chapter_name: "Variables and types",
  chapter_number: 2,
  score_given: 7.5,
  score_maximum: 12,
  attempted_exercises: 4,
  total_exercises: 5,
  score_required: 8.4,
  score_required_percentage: 70,
  attempted_required: 4,
  attempted_required_percentage: 80,
  meets_requirement: false,
  unlock_points_required: 9.6,
  unlock_points_percentage: 80,
  meets_unlock_requirement: false,
  opens_after_chapter_id: null,
  pending_review_count: 0,
  ...overrides,
})

let mockModule: UserCourseProgress
let mockChapter: ChapterProgressData

const moduleWith = (
  chapterProgress: ChapterProgressData,
  isPerChapter: boolean,
): UserCourseProgress => ({
  course_module_id: "module-1",
  course_module_name: "Basics",
  course_module_order_number: 0,
  score_given: 7.5,
  score_maximum: 12,
  total_exercises: 5,
  attempted_exercises: 4,
  completion_method: "by_requirements",
  per_chapter: isPerChapter ? { points_percentage: 70, exercises_attempted_percentage: 80 } : null,
  chapter_requirement_counts: { met: 0, total: 1, unmet_chapter_numbers: [2] },
  chapters: [chapterProgress],
  completion_attained: false,
  ending_questionnaire_answered: false,
  exam_passed: false,
  ready_to_answer_ending_questionnaire: false,
  requires_ending_questionnaire: false,
})

jest.mock("@/hooks/course-material/useChapterProgress", () => ({
  useChapterProgress: () => ({
    status: "success",
    isPending: false,
    isError: false,
    isSuccess: true,
    data: {
      score_given: mockChapter.score_given,
      score_maximum: mockChapter.score_maximum,
      attempted_exercises: mockChapter.attempted_exercises,
      total_exercises: mockChapter.total_exercises,
    },
  }),
}))

jest.mock("@/hooks/course-material/useOwnCourseProgress", () => ({
  ...jest.requireActual("@/hooks/course-material/useOwnCourseProgress"),
  useOwnCourseProgress: () => ({
    status: "success",
    isPending: false,
    isError: false,
    isSuccess: true,
    data: [mockModule],
  }),
}))

const renderBlock = (chapterProgress: ChapterProgressData, isPerChapter = true) => {
  mockChapter = chapterProgress
  mockModule = moduleWith(chapterProgress, isPerChapter)
  return render(<ChapterProgress chapterId="chapter-2" courseInstanceId="instance-1" />)
}

describe("ChapterProgress", () => {
  afterEach(() => {
    mockLanguage = "en"
  })

  it("says what the completion requirement still asks in the donut's value text", () => {
    renderBlock(chapter())
    expect(screen.getByRole("progressbar", { name: "Chapter progress" })).toHaveAttribute(
      "aria-valuetext",
      "7.5 of 12 points. 0.9 more points to meet the 70% completion requirement.",
    )
    expect(screen.getByRole("progressbar", { name: "Exercises attempted" })).toHaveAttribute(
      "aria-valuetext",
      "4 of 5 exercises attempted. Meets the 80% completion requirement.",
    )
  })

  it("says the requirement is met once it is", () => {
    renderBlock(chapter({ score_given: 9, meets_requirement: true }))
    expect(screen.getByRole("progressbar", { name: "Chapter progress" })).toHaveAttribute(
      "aria-valuetext",
      "9 of 12 points. Meets the 70% completion requirement.",
    )
  })

  it("keeps today's value text in a module counted overall", () => {
    renderBlock(chapter(), false)
    expect(screen.getByRole("progressbar", { name: "Chapter progress" })).toHaveAttribute(
      "aria-valuetext",
      "7.5 of 12 points",
    )
  })

  it("falls back to the chapter's own progress when the course progress has no standing for it", () => {
    mockChapter = chapter({ score_given: 3 })
    mockModule = { ...moduleWith(mockChapter, true), chapters: [] }
    render(<ChapterProgress chapterId="chapter-2" courseInstanceId="instance-1" />)
    expect(screen.getByRole("progressbar", { name: "Chapter progress" })).toHaveAttribute(
      "aria-valuetext",
      "3 of 12 points",
    )
  })

  it("explains an answer waiting for review under the donut", async () => {
    const { container } = renderBlock(chapter({ pending_review_count: 1 }))
    const note = screen.getByText(
      "1 answer waiting for review. Its points count once it has been reviewed.",
    )
    expect(note.tagName).toBe("P")
    expect(note.querySelector("svg")).toHaveAttribute("aria-hidden", "true")
    expect(note.closest("[aria-live]")).toBeNull()
    expect(await axe(container)).toHaveNoViolations()
  })

  it("adds nothing without a pending review, and never mentions opening the next chapter", async () => {
    const { container } = renderBlock(chapter())
    expect(screen.queryByText(/waiting for review/)).toBeNull()
    expect(container).not.toHaveTextContent(/open/i)
    expect(await axe(container)).toHaveNoViolations()
  })

  it("formats the figures in the donut's hole for the reader's language", () => {
    mockLanguage = "fi"
    const { container } = renderBlock(chapter())
    expect(screen.getByRole("progressbar", { name: "Chapter progress" })).toHaveAttribute(
      "aria-valuetext",
      expect.stringContaining("7,5"),
    )
    expect(container.querySelector("p[aria-hidden='true']")).toHaveTextContent(/^7,5\/12/)
  })
})
