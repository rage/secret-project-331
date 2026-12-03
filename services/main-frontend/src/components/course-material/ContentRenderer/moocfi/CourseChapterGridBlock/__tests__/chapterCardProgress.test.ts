import type { TFunction } from "i18next"

import type {
  ChapterProgress,
  UserChapterLockingStatus,
} from "@/generated/course-material-api/types.generated"
import type { ChapterStanding } from "@/hooks/course-material/useUserCourseProgress"

import { chapterCardProgress } from "../chapterCardProgress"

// Names the message and its count, so the test pins which message a card gets, not its wording.
const t = ((key: string, options?: { count?: number }) =>
  options?.count === undefined ? key : `${key}:${options.count}`) as unknown as TFunction

const chapter = (overrides: Partial<ChapterProgress>): ChapterProgress => ({
  chapter_id: "chapter-1",
  chapter_name: "Basics",
  chapter_number: 1,
  score_given: 3,
  score_maximum: 24,
  attempted_exercises: 2,
  total_exercises: 12,
  score_required: null,
  attempted_required: null,
  meets_requirement: true,
  unlock_points_required: null,
  meets_unlock_requirement: true,
  opens_after_chapter_id: null,
  pending_review_count: 0,
  ...overrides,
})

const standings = (
  chapters: ChapterProgress[],
  isPerChapterModule = false,
): Map<string, ChapterStanding> =>
  new Map(
    chapters.map((c) => [
      c.chapter_id,
      { chapter: c, isPerChapterModule, completionMethod: "by_requirements" },
    ]),
  )

const lock = (
  chapterId: string,
  status: UserChapterLockingStatus["status"],
  lockedByTeacher = false,
): UserChapterLockingStatus => ({
  id: "lock",
  user_id: "user",
  course_id: "course",
  chapter_id: chapterId,
  status,
  locked_by_teacher: lockedByTeacher,
  created_at: "2026-01-01T00:00:00Z",
  updated_at: "2026-01-01T00:00:00Z",
  deleted_at: null,
})

const gating = chapter({ unlock_points_required: 6, meets_unlock_requirement: false })
const closed = chapter({
  chapter_id: "chapter-2",
  chapter_number: 2,
  score_given: 0,
  opens_after_chapter_id: "chapter-1",
})

describe("chapterCardProgress", () => {
  it("tells what opens a chapter that opens by points, with pending reviews", () => {
    const progress = chapterCardProgress(
      "chapter-2",
      standings([{ ...gating, pending_review_count: 2 }, closed]),
      lock("chapter-2", "not_unlocked_yet"),
      true,
      t,
      "en",
    )
    expect(progress.notes).toEqual([
      "chapter-card-opens-with-points:24",
      "chapter-card-pending-reviews:2",
    ])
    expect(progress.points).toEqual({ awarded: 0, max: 24 })
  })

  it("says nothing about points when the course opens chapters by marking them done", () => {
    const progress = chapterCardProgress(
      "chapter-2",
      standings([gating, closed]),
      lock("chapter-2", "not_unlocked_yet"),
      false,
      t,
      "en",
    )
    expect(progress.notes).toEqual([])
  })

  it("says the teacher closed the chapter", () => {
    const progress = chapterCardProgress(
      "chapter-1",
      standings([gating]),
      lock("chapter-1", "completed_and_locked", true),
      true,
      t,
      "en",
    )
    expect(progress.notes).toEqual(["chapter-card-closed-by-teacher"])
  })

  it("says the teacher closed a chapter that has not opened, whatever the points", () => {
    const progress = chapterCardProgress(
      "chapter-2",
      standings([{ ...gating, meets_unlock_requirement: true }, closed]),
      lock("chapter-2", "not_unlocked_yet", true),
      true,
      t,
      "en",
    )
    expect(progress.notes).toEqual(["chapter-card-closed-by-teacher"])
  })

  it("shows a per-chapter requirement with a bar", () => {
    const unmet = chapter({ meets_requirement: false, score_required: 10, score_maximum: 40 })
    const progress = chapterCardProgress(
      "chapter-1",
      standings([unmet], true),
      lock("chapter-1", "unlocked"),
      false,
      t,
      "en",
    )
    expect(progress.notes).toEqual(["chapter-requirement-points-status:40"])
    expect(progress.requirementBar).toEqual({ given: 3, max: 40, required: 10 })
  })

  it("shows only the points in modules that count overall", () => {
    const progress = chapterCardProgress(
      "chapter-1",
      standings([chapter({ score_required: 10 })]),
      lock("chapter-1", "unlocked"),
      false,
      t,
      "en",
    )
    expect(progress).toEqual({
      points: { awarded: 3, max: 24 },
      requirementBar: null,
      notes: [],
    })
  })
})
