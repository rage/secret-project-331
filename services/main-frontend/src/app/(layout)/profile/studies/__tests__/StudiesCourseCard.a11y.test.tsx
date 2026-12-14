"use client"

import "@testing-library/jest-dom"
import { render, screen } from "@testing-library/react"

import type { MyCreditRegistration, MyStudiesCourse } from "@/generated/api/types.generated"

import StudiesCourseCard from "../StudiesCourseCard"

// t is mocked in tests/setup-jest.js to return the translation key verbatim.
const course: MyStudiesCourse = {
  course_id: "course-1",
  course_name: "Introduction to Programming",
  course_slug: "intro-to-programming",
  organization_slug: "uh-cs",
  language_code: "en",
  first_enrolled_at: "2025-09-03T10:00:00Z",
  is_current: true,
  hidden: false,
  chapter_locking_enabled: false,
  supports_credit_registration: false,
  exam_passed: null,
  modules: [
    {
      course_module_id: "module-default",
      name: null,
      order_number: 0,
      ects_credits: 5,
      supports_credit_registration: false,
      is_credit_registration_starting: false,
      score_given: 12,
      score_maximum: 20,
      score_required: 16,
      total_exercises: 10,
      attempted_exercises: 10,
      attempted_exercises_required: 8,
      completion_method: "by_requirements",
      per_chapter: null,
      chapter_requirement_counts: { met: 0, total: 0, unmet_chapter_numbers: [] },
      requirements_met: false,
      completion: {
        course_module_completion_id: "completion-1",
        completion_date: "2026-01-12T09:00:00Z",
        grade: 4,
        passed: true,
        prerequisite_modules_completed: true,
      },
    },
    {
      course_module_id: "module-2",
      name: "Extra module",
      order_number: 1,
      ects_credits: null,
      supports_credit_registration: false,
      is_credit_registration_starting: false,
      score_given: 9,
      score_maximum: 15,
      score_required: 10,
      total_exercises: 12,
      attempted_exercises: 7,
      attempted_exercises_required: 9,
      completion_method: "by_requirements",
      per_chapter: null,
      chapter_requirement_counts: { met: 0, total: 0, unmet_chapter_numbers: [] },
      requirements_met: false,
      completion: null,
    },
  ],
}

const renderCard = () =>
  render(
    <StudiesCourseCard
      course={course}
      registrationByCourseModuleId={new Map<string, MyCreditRegistration>()}
    />,
  )

describe("StudiesCourseCard accessibility", () => {
  it("names the course with a heading, so the card is findable out of context", () => {
    renderCard()

    expect(
      screen.getByRole("heading", { level: 3, name: "Introduction to Programming" }),
    ).toBeInTheDocument()
  })

  it("carries the result as text, not as colour alone", () => {
    renderCard()

    expect(screen.getByText("grade-n")).toBeInTheDocument()
  })

  it("spells out what a module the student has not completed still needs", () => {
    renderCard()

    expect(screen.getByText("x-to-complete-this-module")).toBeInTheDocument()
  })

  it("labels each progress bar and states its value in text", () => {
    renderCard()

    const [points, exercises] = screen.getAllByRole("progressbar")
    expect(points).toHaveAccessibleName("label-points")
    expect(exercises).toHaveAccessibleName("exercises-attempted")
    expect(screen.getAllByText("value-of-maximum")).toHaveLength(2)
  })

  it("names what the progress bars are measured for, so the numbers are not read bare", () => {
    renderCard()

    expect(
      screen.getByRole("group", { name: "heading-to-complete-this-module" }),
    ).toBeInTheDocument()
  })

  it("announces the modules as a list", () => {
    renderCard()

    expect(screen.getAllByRole("listitem")).toHaveLength(course.modules.length)
  })
})
