"use client"

import "@testing-library/jest-dom"
import { fireEvent, render, screen, within } from "@testing-library/react"

import type { ChapterAvailability } from "@/components/course-progress/chapterRowText"
import type {
  ChapterProgress,
  UserCourseProgress,
} from "@/generated/course-material-api/types.generated"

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
  per_chapter: null,
  chapter_requirement_counts: { met: 0, total: 0, unmet_chapter_numbers: [] },
  requirements_met: false,
  chapters: [],
  ...overrides,
})

const location = {
  courseId: "course-1",
  courseInstanceId: "instance-1",
  organizationSlug: "uh-cs",
  courseSlug: "basics",
}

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

  it("explains each chart's colors behind its ? button", async () => {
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

  it("leaves out the chapter rows in modules that count overall", () => {
    renderProgress()
    expect(screen.queryByText("chapter-requirement-summary")).toBeNull()
    expect(screen.queryByRole("button", { name: "label-about-chapter-progress" })).toBeNull()
  })
})

const chapterProgress = (overrides: Partial<ChapterProgress>): ChapterProgress => ({
  chapter_id: "chapter-1",
  chapter_name: "Basics",
  chapter_number: 1,
  score_given: 10,
  score_maximum: 12,
  attempted_exercises: 4,
  total_exercises: 4,
  score_required: 3,
  score_required_percentage: 25,
  attempted_required: null,
  attempted_required_percentage: null,
  meets_requirement: true,
  unlock_points_required: null,
  meets_unlock_requirement: true,
  opens_after_chapter_id: null,
  pending_review_count: 0,
  ...overrides,
})

const perChapterModule = (): Partial<UserCourseProgress> => ({
  per_chapter: { points_percentage: 25, exercises_attempted_percentage: 50 },
  score_required: null,
  attempted_exercises_required: null,
  chapter_requirement_counts: { met: 1, total: 3, unmet_chapter_numbers: [2, 3] },
  requirements_met: false,
  chapters: [
    chapterProgress({}),
    chapterProgress({
      chapter_id: "chapter-2",
      chapter_name: "Loops",
      chapter_number: 2,
      score_given: 1,
      meets_requirement: false,
      pending_review_count: 1,
    }),
    chapterProgress({
      chapter_id: "chapter-3",
      chapter_name: "Functions",
      chapter_number: 3,
      score_given: 0,
      attempted_exercises: 0,
      meets_requirement: false,
    }),
  ],
})

const renderPerChapter = (
  availability: [string, ChapterAvailability][] = [],
  missingAvailability: ChapterAvailability = "open",
) =>
  render(
    <CourseProgress
      userCourseProgress={[moduleProgress(perChapterModule())]}
      courseInstanceLocation={location}
      lockAvailabilityOf={(chapterId) =>
        new Map(availability).get(chapterId) ?? missingAvailability
      }
    />,
  )

const aboutButton = (index: number): HTMLElement => {
  const button = screen.getAllByRole("button", { name: "label-about-chapter-progress" })[index]
  expect(button).toBeDefined()
  return button as HTMLElement
}

describe("CourseProgress in a per-chapter module", () => {
  it("replaces the donut and the exercises bar with one row per chapter", () => {
    renderPerChapter()
    expect(screen.queryByRole("progressbar", { name: "course-progress" })).toBeNull()
    expect(screen.getByText("chapter-requirement-summary")).toBeInTheDocument()
    const list = screen.getByRole("list")
    expect(list.tagName).toBe("OL")
    expect(within(list).getAllByRole("listitem")).toHaveLength(3)
  })

  it("says each count and requirement on its bar and hides the slashed counts", () => {
    renderPerChapter()
    const points = screen.getAllByRole("progressbar", { name: "label-points" })
    const exercises = screen.getAllByRole("progressbar", { name: "exercises-attempted" })
    expect(points).toHaveLength(3)
    expect(exercises).toHaveLength(3)
    expect(points[0]).toHaveAttribute(
      "aria-valuetext",
      "chapter-row-points-count chapter-row-requirement-met",
    )
    expect(points[1]).toHaveAttribute(
      "aria-valuetext",
      "chapter-row-points-count chapter-row-points-missing",
    )
    expect(exercises[0]).toHaveAttribute("aria-valuetext", "chapter-row-exercises-count")
    for (const slashed of screen.getAllByText("progress-out-of-max")) {
      expect(slashed.closest("[aria-hidden='true']")).not.toBeNull()
    }
  })

  it("draws what is missing only in open chapters below their requirement", () => {
    const { container } = renderPerChapter([["chapter-3", "notOpen"]])
    const rows = within(screen.getByRole("list")).getAllByRole("listitem")
    expect(rows.map((row) => row.querySelectorAll("[data-meter-missing]").length)).toEqual([
      0, 1, 0,
    ])
    expect(container.querySelectorAll("[data-meter-missing]")).toHaveLength(1)
  })

  it("follows each chapter name with its state as text", () => {
    renderPerChapter()
    expect(screen.getAllByText("chapter-row-name-state")).toHaveLength(3)
  })

  it("names each ? by its chapter and describes it by the measures and notes", () => {
    renderPerChapter()
    const basics = aboutButton(0)
    const loops = aboutButton(1)
    expect(basics).toHaveAttribute("aria-expanded", "false")
    expect(basics).toHaveAccessibleDescription(
      "chapter-row-points-count chapter-row-requirement-met chapter-row-exercises-count",
    )
    expect(loops).toHaveAccessibleDescription(
      "chapter-row-points-count chapter-row-points-missing chapter-row-exercises-count chapter-row-pending-reviews",
    )
  })

  it("keeps the color key out of the description", () => {
    renderPerChapter()
    expect(aboutButton(1)).not.toHaveAccessibleDescription(/chapter-row-key/)
  })

  it("opens a row's explanation on press and closes it on Escape", () => {
    renderPerChapter()
    const basics = aboutButton(0)
    fireEvent.click(basics)
    expect(basics).toHaveAttribute("aria-expanded", "true")
    // The accordion fades in from opacity 0, so toBeVisible cannot tell here.
    expect(basics.nextElementSibling).not.toHaveAttribute("hidden")
    fireEvent.keyDown(document.body, { key: "Escape" })
    expect(basics).toHaveAttribute("aria-expanded", "false")
  })

  it("keeps one row's explanation open at a time", () => {
    renderPerChapter()
    const basics = aboutButton(0)
    const loops = aboutButton(1)
    fireEvent.click(basics)
    fireEvent.click(loops)
    expect(basics).toHaveAttribute("aria-expanded", "false")
    expect(loops).toHaveAttribute("aria-expanded", "true")
  })

  it("makes each state icon a button named by its meaning", () => {
    renderPerChapter([
      ["chapter-3", "notOpen"],
      ["chapter-1", "closed"],
      ["chapter-2", "locked"],
    ])
    const pending = screen.getByRole("button", { name: "chapter-row-icon-pending-reviews" })
    expect(pending).toHaveAttribute("aria-expanded", "false")
    expect(pending).toHaveAccessibleDescription("chapter-row-pending-reviews")
    fireEvent.click(pending)
    expect(pending).toHaveAttribute("aria-expanded", "true")
    expect(screen.getByRole("button", { name: "chapter-status-not-open-yet" })).toBeInTheDocument()
    expect(screen.getByRole("button", { name: "chapter-row-icon-closed" })).toBeInTheDocument()
    expect(screen.getByRole("button", { name: "chapter-row-icon-locked" })).toBeInTheDocument()
  })

  it("treats chapters without a lock status as the missing availability", () => {
    renderPerChapter([["chapter-1", "open"]], "notOpen")
    expect(screen.getAllByRole("button", { name: "chapter-status-not-open-yet" })).toHaveLength(2)
  })

  it("falls back to the donut and the exercises bar when no chapter has a requirement", () => {
    const chapters = (perChapterModule().chapters ?? []).map((chapter) => ({
      ...chapter,
      score_required: null,
      attempted_required: null,
    }))
    render(
      <CourseProgress
        userCourseProgress={[moduleProgress({ ...perChapterModule(), chapters })]}
        courseInstanceLocation={location}
      />,
    )
    expect(screen.getByRole("progressbar", { name: "course-progress" })).toBeInTheDocument()
    expect(screen.queryByText("chapter-requirement-summary")).toBeNull()
  })

  it("explains a gray row by why it is gray", () => {
    renderPerChapter([["chapter-3", "notOpen"]])
    const functions = aboutButton(2)
    expect(functions).toHaveAccessibleDescription(/chapter-row-not-open/)
    fireEvent.click(functions)
    const content = functions.nextElementSibling as HTMLElement
    expect(content).toHaveTextContent("chapter-row-key-not-open")
    expect(content).not.toHaveTextContent("chapter-row-key-missing")
  })

  it("blames the opening time, not points, when the lock is open but the time is not", () => {
    const base = perChapterModule()
    const chapters = (base.chapters ?? []).map((chapter) =>
      chapter.chapter_id === "chapter-3"
        ? { ...chapter, opens_after_chapter_id: "chapter-2", opens_at: "2999-01-01T00:00:00Z" }
        : chapter.chapter_id === "chapter-2"
          ? { ...chapter, unlock_points_required: 10 }
          : chapter,
    )
    render(
      <CourseProgress
        userCourseProgress={[moduleProgress({ ...base, chapters })]}
        courseInstanceLocation={location}
        lockAvailabilityOf={() => "open"}
      />,
    )
    const description = aboutButton(2)
    expect(description).toHaveAccessibleDescription(/chapter-row-opens-on/)
    expect(description).not.toHaveAccessibleDescription(
      /chapter-opens-with-points|chapter-you-have-points/,
    )
  })

  it("states the requirements as percentages of every chapter", () => {
    renderPerChapter()
    expect(screen.getByText("requirement-points-in-every-chapter")).toBeInTheDocument()
    expect(screen.getByText("requirement-exercises-in-every-chapter")).toBeInTheDocument()
  })
})
