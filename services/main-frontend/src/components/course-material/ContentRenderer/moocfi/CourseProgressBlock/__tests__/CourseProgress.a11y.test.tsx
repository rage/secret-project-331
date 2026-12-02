"use client"

import "@testing-library/jest-dom"
import { fireEvent, render, screen } from "@testing-library/react"

import type { UserCourseProgress } from "@/generated/course-material-api/types.generated"

import CourseProgress from "../CourseProgress"

// t is mocked in tests/setup-jest.js to return the translation key verbatim.
const moduleProgress = (overrides: Partial<UserCourseProgress> = {}): UserCourseProgress => ({
  course_module_id: "module-1",
  course_module_name: "Module 1",
  // 0 matches the initially opened accordion module, so its card is rendered.
  course_module_order_number: 0,
  score_given: 7,
  score_maximum: 24,
  score_required: 12,
  total_exercises: 10,
  attempted_exercises: 3,
  attempted_exercises_required: 5,
  completion_method: "by_requirements",
  requirement_scope: "overall",
  chapter_points_percentage_threshold: null,
  chapter_exercises_attempted_percentage_threshold: null,
  chapters_meeting_requirement: 0,
  chapters_with_requirement: 0,
  chapters: [],
  ...overrides,
})

const location = { courseInstanceId: "instance-1", organizationSlug: "uh-cs", courseSlug: "basics" }

const renderProgress = (overrides: Partial<UserCourseProgress> = {}) =>
  render(
    <CourseProgress
      userCourseProgress={[moduleProgress(overrides)]}
      courseInstanceLocation={location}
    />,
  )

describe("CourseProgress", () => {
  it("names the donut by its heading and the bar by what it counts", () => {
    renderProgress()
    expect(screen.getByRole("heading", { name: "course-progress" })).toBeInTheDocument()
    expect(screen.getByRole("progressbar", { name: "course-progress" })).toBeInTheDocument()
    expect(screen.getByRole("progressbar", { name: "exercises-attempted" })).toBeInTheDocument()
  })

  it("explains each chart's colours behind its ? button", async () => {
    renderProgress()
    fireEvent.click(screen.getByRole("button", { name: "label-about-points-chart" }))
    const points = await screen.findByRole("list")
    expect(points).toHaveTextContent("progress-your-points")
    expect(points).toHaveTextContent("progress-required-for-completion")
    expect(points).toHaveTextContent("progress-maximum")
    fireEvent.keyDown(document.activeElement ?? document.body, { key: "Escape" })
    fireEvent.click(screen.getByRole("button", { name: "label-about-exercises-bar" }))
    expect(await screen.findByText("progress-exercises-attempted")).toBeInTheDocument()
  })

  it("leaves the threshold out of the explanation without one", async () => {
    renderProgress({ score_required: null })
    fireEvent.click(screen.getByRole("button", { name: "label-about-points-chart" }))
    expect(await screen.findByText("progress-maximum")).toBeInTheDocument()
    expect(screen.queryByText("progress-required-for-completion")).not.toBeInTheDocument()
  })

  it("keeps the charts themselves out of the tab order", () => {
    renderProgress()
    expect(screen.getByRole("progressbar", { name: "course-progress" })).not.toHaveAttribute(
      "tabindex",
    )
    expect(screen.getByRole("progressbar", { name: "exercises-attempted" })).not.toHaveAttribute(
      "tabindex",
    )
  })

  it("offers the list of every exercise only when the course instance location is known", () => {
    const { rerender } = renderProgress()
    expect(
      screen.getByRole("button", { name: "button-show-all-exercises-in-course" }),
    ).toBeInTheDocument()
    rerender(
      <CourseProgress userCourseProgress={[moduleProgress()]} courseInstanceLocation={null} />,
    )
    expect(screen.queryByRole("button", { name: "button-show-all-exercises-in-course" })).toBeNull()
  })

  it("puts the requirements intro behind a ? next to the heading", async () => {
    renderProgress()
    expect(
      screen.getByRole("heading", { name: "heading-completion-requirements" }),
    ).toBeInTheDocument()
    expect(screen.queryByText("requirements-intro-complete-many")).not.toBeInTheDocument()
    fireEvent.click(screen.getByRole("button", { name: "label-about-completion-requirements" }))
    expect(await screen.findByText("requirements-intro-complete-many")).toBeInTheDocument()
    expect(screen.getByText("label-points")).toBeInTheDocument()
    expect(screen.getByText("attempted-exercises")).toBeInTheDocument()
  })

  it("words the requirements for the exam in exam courses", async () => {
    renderProgress({ completion_method: "by_exam", score_required: null })
    expect(screen.getByRole("heading", { name: "heading-exam-requirements" })).toBeInTheDocument()
    fireEvent.click(screen.getByRole("button", { name: "label-about-exam-requirements" }))
    expect(await screen.findByText("requirements-intro-exam-one")).toBeInTheDocument()
  })

  it("leaves out the requirements without any threshold", () => {
    renderProgress({ score_required: null, attempted_exercises_required: null })
    expect(screen.queryByRole("heading", { name: /requirements/ })).not.toBeInTheDocument()
  })

  it("lists each chapter's standing in a per-chapter module", () => {
    renderProgress({
      requirement_scope: "per_chapter",
      score_required: null,
      attempted_exercises_required: null,
      chapter_points_percentage_threshold: 25,
      chapters_meeting_requirement: 1,
      chapters_with_requirement: 2,
      chapters: [
        {
          chapter_id: "chapter-1",
          chapter_name: "Basics",
          chapter_number: 1,
          score_given: 10,
          score_maximum: 12,
          attempted_exercises: 4,
          total_exercises: 4,
          score_required: 3,
          attempted_required: null,
          meets_requirement: true,
          unlock_points_required: null,
          meets_unlock_requirement: true,
          opens_after_chapter_id: null,
          pending_review_count: 0,
        },
        {
          chapter_id: "chapter-2",
          chapter_name: "Loops",
          chapter_number: 2,
          score_given: 1,
          score_maximum: 12,
          attempted_exercises: 1,
          total_exercises: 4,
          score_required: 3,
          attempted_required: null,
          meets_requirement: false,
          unlock_points_required: null,
          meets_unlock_requirement: true,
          opens_after_chapter_id: null,
          pending_review_count: 1,
        },
      ],
    })
    expect(
      screen.getByRole("heading", { name: "chapter-requirement-headline" }),
    ).toBeInTheDocument()
    expect(screen.getByText("chapter-requirement-to-pass-points")).toBeInTheDocument()
    const rows = screen.getAllByRole("listitem")
    expect(rows).toHaveLength(2)
    expect(rows[0]).toHaveTextContent("chapter-requirement-met")
    expect(rows[1]).toHaveTextContent("chapter-requirement-points-status")
    expect(rows[1]).toHaveTextContent("chapter-pending-reviews")
    expect(screen.getByRole("progressbar", { name: "course-progress" })).toBeInTheDocument()
  })

  it("leaves out the chapter list in modules that count overall", () => {
    renderProgress()
    expect(screen.queryByRole("heading", { name: "chapter-requirement-headline" })).toBeNull()
  })
})
