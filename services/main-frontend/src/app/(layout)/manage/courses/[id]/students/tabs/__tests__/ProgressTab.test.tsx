"use client"

import "@testing-library/jest-dom"
import { render, screen } from "@testing-library/react"
import { axe, toHaveNoViolations } from "jest-axe"

import type { UserChapterRequirementStatus } from "@/generated/api/types.generated"

import { clearMeasurementCacheForTests } from "../../measureTextWidth"
import { ProgressTabContent } from "../ProgressTab"

expect.extend(toHaveNoViolations)

// Stable t() to avoid an infinite render loop from the global i18next mock's unstable identity.
// It resolves the real English strings, so assertions read as the teacher would see them.
jest.mock("react-i18next", () => {
  const en: Record<string, string> = jest.requireActual(
    "@/shared-module/common/locales/en/main-frontend.json",
  )
  // oxlint-disable-next-line unicorn/consistent-function-scoping -- must live inside the mock factory
  const t = (key: string, options: Record<string, string | number> = {}) => {
    const count = options.count
    const pluralKey =
      typeof count === "number" ? `${key}_${new Intl.PluralRules("en").select(count)}` : null
    const template = (pluralKey && en[pluralKey]) ?? en[key] ?? key
    return template.replaceAll(/\{\{(\w+)\}\}/g, (_match, name: string) => String(options[name]))
  }
  const i18n = { language: "en", changeLanguage: () => Promise.resolve() }
  return { useTranslation: () => ({ t, i18n }) }
})

jest.mock("../StudentPillCell", () => ({
  StudentPillCell: ({ userId }: { userId: string }) => <span>{userId}</span>,
}))

jest.mock("../../StudentsContext", () => ({
  useStudentsContext: () => ({ courseId: "course-1" }),
  useStudentsListParams: () => ({}),
  useStudentsSorting: () => ({ sorting: [], onSortingChange: () => undefined }),
}))

const CHAPTER_ID = "chapter-1"
const CHAPTER_2_ID = "chapter-2"
const USER_ID = "user-1"

const identity = {
  data: { data: [{ user_id: USER_ID, first_name: "Ada", last_name: "Lovelace", email: "a@b.c" }] },
  isError: false,
  isPending: false,
  isLoading: false,
}

let chapterLockingEnabled = true
let chapterUnlockRule = "lock_previous"
let lockStatuses: {
  user_id: string
  chapter_id: string
  status: string
  locked_by_teacher: boolean
}[] = []
let requirements: UserChapterRequirementStatus[] = []
let chapters = [{ id: CHAPTER_ID, name: "Getting started", chapter_number: 1 }]

const requirement = (
  overrides: Partial<UserChapterRequirementStatus> = {},
): UserChapterRequirementStatus => ({
  user_id: USER_ID,
  chapter_id: CHAPTER_ID,
  has_completion_requirement: true,
  meets_completion_requirement: false,
  has_unlock_requirement: true,
  meets_unlock_requirement: false,
  completion_points_required: 3,
  completion_exercises_attempted_required: 3,
  unlock_points_required: 3.2,
  opens_after_chapter_id: null,
  pending_review_count: 0,
  ...overrides,
})

const UNLOCKED = {
  user_id: USER_ID,
  chapter_id: CHAPTER_ID,
  status: "unlocked",
  locked_by_teacher: false,
}

jest.mock("../../studentsQueries", () => ({
  PROGRESS_SORT_COLUMNS: [],
  formatStudentName: () => "Lovelace, Ada",
  useCourseStudentsIdentity: () => identity,
  useCourseStudentsProgressStructure: () => ({
    data: {
      chapters,
      chapter_availability: chapters.map((chapter) => ({
        chapter_id: chapter.id,
        exercises_available: 4,
        points_available: 4,
      })),
      chapter_locking_enabled: chapterLockingEnabled,
      chapter_unlock_rule: chapterUnlockRule,
      chapters_open_by_points: chapterLockingEnabled && chapterUnlockRule === "points_in_previous",
    },
    isError: false,
    isPending: false,
    isLoading: false,
  }),
  useCourseStudentsProgressDetail: () => ({
    data: {
      user_chapter_progress: [
        {
          user_id: USER_ID,
          chapter_id: CHAPTER_ID,
          points_obtained: 2,
          exercises_attempted: 3,
        },
      ],
      user_chapter_locking_statuses: lockStatuses,
      user_chapter_requirements: requirements,
    },
    isError: false,
    isPending: false,
    isLoading: false,
  }),
}))

const cellTexts = (container: HTMLElement) =>
  [...container.querySelectorAll("tbody td")].map((cell) => cell.textContent)

describe("ProgressTabContent", () => {
  beforeEach(() => {
    chapterLockingEnabled = true
    chapterUnlockRule = "lock_previous"
    lockStatuses = [UNLOCKED]
    requirements = []
    chapters = [{ id: CHAPTER_ID, name: "Getting started", chapter_number: 1 }]
  })

  it("renders one cell per chapter with points and attempts", () => {
    const { container } = render(<ProgressTabContent />)

    // Regression guard: the cell value used to be a React element placed in the row data, which
    // TanStack's default cell renderer stringified into "[object Object]".
    expect(screen.queryByText(/\[object Object\]/)).not.toBeInTheDocument()
    expect(
      screen.getByRole("cell", { name: "2 points. 3 of 4 exercises attempted." }),
    ).toBeVisible()
    expect(cellTexts(container).at(-1)).toContain("3 / 4 attempted")
  })

  it("gives every leaf column a declared width and a resize handle", () => {
    chapterLockingEnabled = true
    const { container } = render(<ProgressTabContent />)

    // Fixed widths come from the colgroup; without it the columns re-size as the body scrolls.
    const columnWidths = container.querySelectorAll("colgroup col")
    // A chapter spans one leaf, so its group header has no colspan; only the student leaf spans rows.
    const groupHeaderCount = container.querySelectorAll(
      "thead tr:first-of-type th:not([rowspan])",
    ).length
    expect(columnWidths.length).toBeGreaterThan(0)
    expect(groupHeaderCount).toBeGreaterThan(0)
    const expectedHandles = columnWidths.length + groupHeaderCount
    expect(screen.getAllByTestId("column-resize-handle")).toHaveLength(expectedHandles)
    expect(screen.getAllByRole("slider")).toHaveLength(expectedHandles)
  })

  it("puts a resize handle on the grouped headers in the top row too", () => {
    chapterLockingEnabled = true
    const { container } = render(<ProgressTabContent />)

    // Grouped headers have sub-columns, so a leaf-only rule left the whole top row unresizable.
    const topRowHeaders = container.querySelectorAll("thead tr:first-of-type th")
    expect(topRowHeaders.length).toBeGreaterThan(0)
    for (const header of topRowHeaders) {
      expect(header.querySelector("[data-testid='column-resize-handle']")).not.toBeNull()
    }
  })

  it("applies measured widths without re-rendering forever", () => {
    // jsdom has no canvas, so measurement normally bails out and never commits a width. Stubbing it
    // exercises the real path, where an unguarded commit would loop until React gives up.
    const originalGetContext = HTMLCanvasElement.prototype.getContext
    HTMLCanvasElement.prototype.getContext = jest.fn(() => ({
      font: "",
      measureText: (text: string) => ({ width: text.length * 7 }),
    })) as unknown as HTMLCanvasElement["getContext"]
    clearMeasurementCacheForTests()

    try {
      chapterLockingEnabled = true
      const { container } = render(<ProgressTabContent />)
      const widths = [...container.querySelectorAll("colgroup col")].map(
        (col) => (col as HTMLTableColElement).style.width,
      )
      expect(widths.length).toBeGreaterThan(0)
      expect(widths.every((width) => width !== "")).toBe(true)
    } finally {
      HTMLCanvasElement.prototype.getContext = originalGetContext
      clearMeasurementCacheForTests()
    }
  })

  it("marks a chapter that is not open, and only when it isn't", () => {
    chapterUnlockRule = "points_in_previous"
    const { unmount } = render(<ProgressTabContent />)
    expect(screen.queryByRole("cell", { name: /Not open/ })).toBeNull()
    unmount()

    lockStatuses = []
    render(<ProgressTabContent />)
    expect(screen.getByRole("cell", { name: /Not open/ })).toBeInTheDocument()
  })

  it("says how far the student is from opening the first chapter that is not open", () => {
    chapterUnlockRule = "points_in_previous"
    chapters = [
      { id: CHAPTER_ID, name: "Getting started", chapter_number: 1 },
      { id: CHAPTER_2_ID, name: "Variables", chapter_number: 2 },
    ]
    requirements = [
      requirement(),
      requirement({ chapter_id: CHAPTER_2_ID, opens_after_chapter_id: CHAPTER_ID }),
    ]
    render(<ProgressTabContent />)

    expect(
      screen.getByRole("cell", { name: "Not open, needs 1.2 more points in chapter 1." }),
    ).toBeInTheDocument()
    expect(screen.getByText("1.2 short in chapter 1")).toBeInTheDocument()
  })

  it("marks a chapter the teacher has closed", () => {
    chapterUnlockRule = "points_in_previous"
    lockStatuses = [{ ...UNLOCKED, status: "not_unlocked_yet", locked_by_teacher: true }]
    render(<ProgressTabContent />)

    expect(screen.getByRole("cell", { name: /Closed by teacher\./ })).toBeInTheDocument()
  })

  it("says how many points the completion requirement still asks", () => {
    requirements = [requirement({ pending_review_count: 1 })]
    render(<ProgressTabContent />)

    expect(
      screen.getByRole("cell", {
        name: "2 points. 1 more point to meet the completion requirement. 3 of 4 exercises attempted. 1 answer in review.",
      }),
    ).toBeInTheDocument()
    expect(screen.getByText("1 more")).toBeInTheDocument()
    expect(screen.getByText("1 in review")).toBeInTheDocument()
  })

  it("marks a met requirement", () => {
    requirements = [requirement({ meets_completion_requirement: true })]
    render(<ProgressTabContent />)

    expect(
      screen.getByRole("cell", {
        name: "2 points. Meets the completion requirement. 3 of 4 exercises attempted.",
      }),
    ).toBeInTheDocument()
  })

  it("leaves out when the chapter opens the next unless chapters open by points", () => {
    requirements = [requirement()]
    render(<ProgressTabContent />)

    expect(screen.queryByText(/Opens next at/)).not.toBeInTheDocument()
  })

  it("puts the chapter's thresholds under its name", () => {
    chapterUnlockRule = "points_in_previous"
    requirements = [requirement()]
    render(<ProgressTabContent />)

    expect(screen.getByRole("columnheader", { name: /Getting started/ })).toBeInTheDocument()
    expect(screen.getByText("Requirement at 3")).toBeInTheDocument()
    expect(screen.getByText("Opens next at 3.2")).toBeInTheDocument()
    expect(screen.getByText("4 points")).toBeInTheDocument()
  })

  it("explains the marks in a legend before the table", async () => {
    requirements = [requirement()]
    const { container } = render(<ProgressTabContent />)

    expect(screen.getByText("Met: meets the completion requirement")).toBeInTheDocument()
    expect(
      screen.getByText("0.9 more: points missing from the completion requirement"),
    ).toBeInTheDocument()
    expect(await axe(container)).toHaveNoViolations()
  })

  it("marks no access when chapter locking is disabled", () => {
    chapterLockingEnabled = false
    lockStatuses = []
    render(<ProgressTabContent />)

    expect(screen.queryByRole("cell", { name: /Not open/ })).toBeNull()
  })
})
