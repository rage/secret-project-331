import type { TFunction } from "i18next"

import type { ChapterProgress } from "@/generated/course-material-api/types.generated"
import type { ChapterStanding } from "@/hooks/course-material/useUserCourseProgress"

import { describeChapterCard } from "../chapterCardText"
import type { ChapterAvailability } from "../chapterRowText"

// Names the message and its count, so the test pins which message a card gets, not its wording.
const t = ((key: string, options?: { count?: number }) =>
  options?.count === undefined ? key : `${key}:${options.count}`) as unknown as TFunction

const chapter = (overrides: Partial<ChapterProgress> = {}): ChapterProgress => ({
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
  unlock_points_required: null,
  meets_unlock_requirement: true,
  opens_after_chapter_id: null,
  pending_review_count: 0,
  ...overrides,
})

const standing = (
  progress: ChapterProgress,
  completionMethod: ChapterStanding["completionMethod"] = "by_requirements",
): ChapterStanding => ({ chapter: progress, isPerChapterModule: true, completionMethod })

const cardText = (
  progress: ChapterStanding | null,
  availability: ChapterAvailability = "open",
  { opensAt = null, showsPoints = true }: { opensAt?: string | null; showsPoints?: boolean } = {},
) =>
  describeChapterCard(
    { chapter: { opens_at: opensAt }, standing: progress, availability, gating: null, showsPoints },
    t,
    "en",
  )

describe("describeChapterCard", () => {
  it("puts the access note before a pending review", () => {
    const text = cardText(standing(chapter({ pending_review_count: 2 })), "closed")
    expect(text.notes.map((note) => note.kind)).toEqual(["closed", "pendingReview"])
    expect(text.notes[1]?.label).toBe("chapter-row-icon-pending-reviews:2")
  })

  it("says when a chapter without a standing opens", () => {
    const text = cardText(null, "notOpen", { opensAt: "2030-01-01T10:00:00Z" })
    expect(text.notes).toHaveLength(1)
    expect(text.notes[0]?.text).toBe("chapter-row-not-open chapter-row-opens-on")
    expect(text.points).toBeNull()
  })

  it("mentions the gating chapter's pending reviews on a not-open card", () => {
    const gating = chapter({
      chapter_number: 1,
      unlock_points_required: 4,
      pending_review_count: 3,
    })
    const text = describeChapterCard(
      {
        chapter: { opens_at: null },
        standing: null,
        availability: "notOpen",
        gating,
        showsPoints: false,
      },
      t,
      "en",
    )
    expect(text.notes[0]?.text).toBe(
      "chapter-row-not-open chapter-card-opens-with-points:12 chapter-row-gating-pending-reviews:3",
    )
  })

  it("leaves the points out where the card hides them", () => {
    expect(cardText(standing(chapter()), "open", { showsPoints: false }).points).toBeNull()
  })

  it("names the points pill by the whole requirement and explains the points part", () => {
    const points = cardText(standing(chapter()))?.points
    expect(points?.label).toBe("chapter-card-points-not-met:12")
    expect(points?.requirement).toEqual({
      countSentence: "chapter-row-points-count:12",
      sentences: ["chapter-row-points-missing:0.9"],
      isMet: false,
    })
  })

  it("adds the exercises sentence only while exercises are missing", () => {
    const points = cardText(standing(chapter({ attempted_exercises: 2 })))?.points
    expect(points?.requirement?.sentences).toEqual([
      "chapter-row-points-missing:0.9",
      "chapter-row-exercises-missing:2",
    ])
  })

  it("words a met requirement for an exam", () => {
    const points = cardText(
      standing(chapter({ score_given: 9, meets_requirement: true }), "by_exam"),
    )?.points
    expect(points?.label).toBe("chapter-card-points-met-exam:12")
    expect(points?.requirement?.isMet).toBe(true)
    expect(points?.requirement?.sentences).toEqual(["chapter-row-requirement-met-exam"])
  })

  it("shows plain points in a chapter without a requirement", () => {
    const points = cardText(
      standing(chapter({ score_required: null, attempted_required: null })),
    )?.points
    expect(points).toEqual({
      givenText: "7.5",
      maxText: "12",
      label: "chapter-row-points-count:12",
      requirement: null,
    })
  })
})
