"use client"

import "@testing-library/jest-dom"
import { act, fireEvent, render, screen, within } from "@testing-library/react"
import type { TFunction } from "i18next"
import { axe, toHaveNoViolations } from "jest-axe"

import { describeChapterCard } from "@/components/course-progress/chapterCardText"
import type { ChapterAvailability } from "@/components/course-progress/chapterRowText"
import type { ChapterProgress } from "@/generated/course-material-api/types.generated"

import type { CardExtraProps } from ".."
import IllustrationCard from "../IllustrationCard"
import SimpleCard from "../SimpleCard"

expect.extend(toHaveNoViolations)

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
      i18n: { language: "en", changeLanguage: () => Promise.resolve() },
    }),
    __t: t,
  }
})

const t = (jest.requireMock("react-i18next") as { __t: TFunction }).__t

const progress = (overrides: Partial<ChapterProgress> = {}): ChapterProgress => ({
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

const badges = (
  chapter: ChapterProgress | null,
  availability: ChapterAvailability = "open",
  gating: ChapterProgress | null = null,
) =>
  describeChapterCard(
    {
      chapter: { opens_at: null },
      standing: chapter && {
        chapter,
        isPerChapterModule: true,
        completionMethod: "by_requirements",
      },
      availability,
      gating,
      showsPoints: true,
    },
    t,
    "en",
  )

const baseProps: CardExtraProps = {
  variant: "simple",
  title: "Variables and types",
  chapterNumber: 2,
  url: "/chapter-2",
  open: true,
}

describe.each([
  { name: "SimpleCard", Component: SimpleCard },
  { name: "IllustrationCard", Component: IllustrationCard },
])("$name", ({ Component }) => {
  it("names the heading by number and title, and the link by the title alone", () => {
    render(<Component {...baseProps} />)
    const heading = screen.getByRole("heading", {
      level: 3,
      name: "Chapter 2: Variables and types",
    })
    expect(within(heading).getByRole("link", { name: "Variables and types" })).toHaveAttribute(
      "data-testid",
      "chapter-link-2",
    )
  })

  it("puts the badges after the heading, outside the link, with the points pill last", () => {
    render(<Component {...baseProps} badges={badges(progress({ pending_review_count: 1 }))} />)
    const link = screen.getByRole("link")
    expect(within(link).queryAllByRole("button")).toHaveLength(0)
    const buttons = screen.getAllByRole("button")
    expect(buttons.map((button) => button.getAttribute("aria-label"))).toEqual([
      "1 answer waiting for review",
      "7.5 of 12 points, completion requirement not met yet",
    ])
    buttons.forEach((button) =>
      expect(
        screen.getByRole("heading").compareDocumentPosition(button) &
          Node.DOCUMENT_POSITION_FOLLOWING,
      ).toBeTruthy(),
    )
  })

  it("describes the points pill with its tip while closed, without a popup role", () => {
    render(<Component {...baseProps} badges={badges(progress())} />)
    const pill = screen.getByRole("button", {
      name: "7.5 of 12 points, completion requirement not met yet",
    })
    expect(pill).toHaveAttribute("aria-expanded", "false")
    expect(pill).not.toHaveAttribute("aria-haspopup")
    expect(pill).toHaveAccessibleDescription(
      "7.5 of 12 points. 0.9 more points to meet the 70% completion requirement.",
    )
    expect(pill.querySelector("svg")).toBeNull()
  })

  it("starts the pill with a check when the requirement is met", () => {
    render(
      <Component
        {...baseProps}
        badges={badges(progress({ score_given: 9, score_maximum: 10, meets_requirement: true }))}
      />,
    )
    const pill = screen.getByRole("button", {
      name: "9 of 10 points, meets the completion requirement",
    })
    expect(pill.querySelector("svg")).not.toBeNull()
    expect(pill).toHaveAccessibleDescription(
      "9 of 10 points. Meets the 70% completion requirement.",
    )
  })

  it("opens a tip right after its badge on press and closes it on Escape", () => {
    render(<Component {...baseProps} badges={badges(progress())} />)
    const pill = screen.getByRole("button", { name: /^7.5 of 12 points/ })
    fireEvent.click(pill)
    expect(pill).toHaveAttribute("aria-expanded", "true")
    expect(pill.nextElementSibling).toBeVisible()
    expect(pill.nextElementSibling).toHaveTextContent(
      "7.5 of 12 points. 0.9 more points to meet the 70% completion requirement.",
    )
    fireEvent.keyDown(document.body, { key: "Escape" })
    expect(pill).toHaveAttribute("aria-expanded", "false")
    expect(pill.nextElementSibling).not.toBeVisible()
  })

  it("opens a tip on Enter or Space, not on keyboard focus, and keeps the description", () => {
    render(<Component {...baseProps} badges={badges(progress())} />)
    const pill = screen.getByRole("button", { name: /^7.5 of 12 points/ })
    act(() => pill.focus())
    expect(pill).toHaveAttribute("aria-expanded", "false")
    expect(pill).toHaveAccessibleDescription(
      "7.5 of 12 points. 0.9 more points to meet the 70% completion requirement.",
    )
    fireEvent.keyDown(pill, { key: "Enter" })
    fireEvent.keyUp(pill, { key: "Enter" })
    expect(pill).toHaveAttribute("aria-expanded", "true")
    fireEvent.keyDown(pill, { key: " " })
    fireEvent.keyUp(pill, { key: " " })
    expect(pill).toHaveAttribute("aria-expanded", "false")
  })

  it("says why a chapter is not open, before the points, with no second lock image", () => {
    const gating = progress({
      chapter_id: "chapter-1",
      chapter_number: 2,
      score_given: 7.5,
      score_maximum: 12,
      unlock_points_required: 9.6,
    })
    render(
      <Component
        {...baseProps}
        badges={badges(progress({ score_given: 0, score_maximum: 15 }), "notOpen", gating)}
      />,
    )
    const buttons = screen.getAllByRole("button")
    expect(buttons[0]).toHaveAccessibleName("Not open yet")
    expect(buttons[0]).toHaveTextContent("Not open yet")
    expect(buttons[0]).toHaveAccessibleDescription(
      "Not open yet. Opens when you have 9.6 of the 12 points in chapter 2. You have 7.5.",
    )
    expect(buttons.at(-1)).toHaveAccessibleName(/^0 of 15 points/)
    expect(screen.getAllByText("Not open yet")).toHaveLength(1)
  })

  it.each([
    ["closed", "Closed by your teacher", "Closed by your teacher. You can't answer its exercises."],
    ["locked", "Locked by you", "You locked this chapter. You can't answer its exercises anymore."],
  ] as const)("names a %s chapter's badge and explains it", (availability, name, description) => {
    render(<Component {...baseProps} badges={badges(progress(), availability)} />)
    const badge = screen.getByRole("button", { name })
    expect(badge).toHaveAccessibleDescription(description)
    expect(screen.getAllByRole("button").at(-1)).toHaveAccessibleName(/points/)
  })

  it("shows points without a requirement as plain text", () => {
    render(
      <Component
        {...baseProps}
        badges={badges(
          progress({
            score_required: null,
            score_required_percentage: null,
            attempted_required: null,
            attempted_required_percentage: null,
          }),
        )}
      />,
    )
    expect(screen.queryByRole("button")).not.toBeInTheDocument()
    expect(screen.getByText("7.5 of 12 points.")).toBeInTheDocument()
  })

  it("has no axe violations with every badge", async () => {
    const { container } = render(
      <Component {...baseProps} badges={badges(progress({ pending_review_count: 1 }), "closed")} />,
    )
    expect(await axe(container)).toHaveNoViolations()
  })
})
