"use client"

import "@testing-library/jest-dom"
import { render, screen, within } from "@testing-library/react"
import { axe, toHaveNoViolations } from "jest-axe"

import type {
  ChapterProgress,
  UserCourseProgress,
} from "@/generated/course-material-api/types.generated"
import { chapterStandingsById } from "@/hooks/course-material/useOwnCourseProgress"

import type { ChapterAvailability } from "../chapterRowText"
import ChapterStrip from "../ChapterStrip"

expect.extend(toHaveNoViolations)

// Resolves the real English strings, plurals included.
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
    useTranslation: () => ({ t, i18n: { language: "en" } }),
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
  attempted_required: null,
  attempted_required_percentage: null,
  meets_requirement: true,
  unlock_points_required: null,
  meets_unlock_requirement: true,
  opens_after_chapter_id: null,
  pending_review_count: 0,
  ...overrides,
})

const progress: UserCourseProgress = {
  course_module_id: "module-1",
  course_module_name: "Module 1",
  course_module_order_number: 0,
  score_given: 12,
  score_maximum: 37,
  score_required: null,
  total_exercises: 14,
  attempted_exercises: 7,
  attempted_exercises_required: null,
  completion_method: "by_requirements",
  per_chapter: { points_percentage: 70, exercises_attempted_percentage: null },
  chapter_requirement_counts: { met: 1, total: 3, unmet_chapter_numbers: [2, 3] },
  requirements_met: false,
  chapters: [
    chapter({}),
    chapter({
      chapter_id: "chapter-2",
      chapter_name: "Loops",
      chapter_number: 2,
      score_given: 3,
      score_maximum: 12,
      score_required: 8.4,
      meets_requirement: false,
    }),
    chapter({
      chapter_id: "chapter-3",
      chapter_name: "Functions",
      chapter_number: 3,
      score_given: 0,
      score_maximum: 15,
      score_required: 10.5,
      meets_requirement: false,
    }),
    chapter({
      chapter_id: "chapter-4",
      chapter_name: "No requirement",
      chapter_number: 4,
      score_required: null,
      score_required_percentage: null,
    }),
  ],
}

const renderStrip = (availability: Record<string, ChapterAvailability> = {}) =>
  render(
    <ChapterStrip
      courseModuleProgress={progress}
      lockAvailabilityOf={(chapterId) => availability[chapterId] ?? "open"}
      standings={chapterStandingsById([progress])}
    />,
  )

describe("ChapterStrip", () => {
  it("lists one numbered bar per chapter that has a requirement", () => {
    renderStrip()
    const list = screen.getByRole("list", { name: "Chapters" })
    expect(list.tagName).toBe("OL")
    const items = within(list).getAllByRole("listitem")
    expect(items).toHaveLength(3)
    expect(items.map((item) => item.textContent)).toEqual(["1", "2", "3"])
  })

  it("names each bar by its chapter and says its count and requirement", () => {
    renderStrip()
    expect(screen.getByRole("progressbar", { name: "Chapter 1: Getting started" })).toHaveAttribute(
      "aria-valuetext",
      "9 of 10 points. Meets the 70% completion requirement.",
    )
    expect(screen.getByRole("progressbar", { name: "Chapter 2: Loops" })).toHaveAttribute(
      "aria-valuetext",
      "3 of 12 points. 5.4 more points to meet the 70% completion requirement.",
    )
  })

  it("draws what is missing only where an open chapter is below its requirement", () => {
    renderStrip({ "chapter-3": "notOpen" })
    expect(
      screen
        .getAllByRole("progressbar")
        .map((bar) => bar.querySelectorAll("[data-meter-missing]").length),
    ).toEqual([0, 1, 0])
  })

  it("says why a chapter that is not open is gray", () => {
    renderStrip({ "chapter-3": "notOpen" })
    expect(screen.getByRole("progressbar", { name: "Chapter 3: Functions" })).toHaveAttribute(
      "aria-valuetext",
      "Not open yet. 0 of 15 points.",
    )
  })

  it("sums the chapters up in a sentence and counts the ones that open later", () => {
    const { rerender } = renderStrip()
    expect(screen.getByText("Requirement met in 1 of 3 chapters.")).toBeInTheDocument()
    rerender(
      <ChapterStrip
        courseModuleProgress={progress}
        lockAvailabilityOf={(chapterId) => (chapterId === "chapter-1" ? "open" : "notOpen")}
        standings={chapterStandingsById([progress])}
      />,
    )
    expect(
      screen.getByText("Requirement met in 1 of 3 chapters. 2 chapters open later."),
    ).toBeInTheDocument()
  })

  it("leaves the visible numbers to sight, where the bars name the chapters", () => {
    renderStrip()
    for (const item of screen.getAllByRole("listitem")) {
      expect(item.querySelector("span[aria-hidden='true']:last-child")).not.toBeNull()
    }
  })

  it("has no axe violations", async () => {
    const { container } = renderStrip({ "chapter-3": "notOpen" })
    expect(await axe(container)).toHaveNoViolations()
  })
})
