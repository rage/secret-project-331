import type { TFunction } from "i18next"

import { describeChapterOpeningShort } from "@/components/course-progress/chapterOpeningText"
import { describeChapterRequirement } from "@/components/course-progress/progressText"
import type { UserChapterLockingStatus } from "@/generated/course-material-api/types.generated"
import type { ChapterStanding } from "@/hooks/course-material/useUserCourseProgress"

/** What a chapter grid card says about the student's standing in its chapter. */
export interface ChapterCardProgress {
  points: { awarded: number; max: number } | null
  /** Drawn only for chapters with a per-chapter completion requirement on points. */
  requirementBar: { given: number; max: number; required: number } | null
  notes: string[]
}

const NO_PROGRESS: ChapterCardProgress = { points: null, requirementBar: null, notes: [] }

export function chapterCardProgress(
  chapterId: string,
  standings: ReadonlyMap<string, ChapterStanding>,
  lockStatus: UserChapterLockingStatus | undefined,
  opensByPoints: boolean,
  t: TFunction,
  locale: string | undefined,
): ChapterCardProgress {
  const standing = standings.get(chapterId)
  const chapter = standing?.chapter
  const points = chapter ? { awarded: chapter.score_given, max: chapter.score_maximum } : null
  const pendingReviewNote = (count: number) =>
    count > 0 ? [t("chapter-card-pending-reviews", { count })] : []

  if (lockStatus?.status === "completed_and_locked" && lockStatus.locked_by_teacher) {
    return { ...NO_PROGRESS, points, notes: [t("chapter-card-closed-by-teacher")] }
  }

  if (opensByPoints && lockStatus?.status === "not_unlocked_yet") {
    const gatingId = chapter?.opens_after_chapter_id ?? null
    const gating = gatingId === null ? undefined : standings.get(gatingId)?.chapter
    if (!gating || (gating.unlock_points_required ?? null) === null) {
      return { ...NO_PROGRESS, points }
    }
    return {
      ...NO_PROGRESS,
      points,
      notes: [
        describeChapterOpeningShort(gating, t, locale),
        ...pendingReviewNote(gating.pending_review_count),
      ],
    }
  }

  const hasRequirement =
    (chapter?.score_required ?? null) !== null || (chapter?.attempted_required ?? null) !== null
  if (!standing?.isPerChapterModule || !chapter || !hasRequirement) {
    return { ...NO_PROGRESS, points }
  }
  const status = describeChapterRequirement(chapter, t, locale)
  const pointsRequired = chapter.score_required ?? null
  return {
    points,
    requirementBar:
      pointsRequired !== null && chapter.score_maximum > 0
        ? { given: chapter.score_given, max: chapter.score_maximum, required: pointsRequired }
        : null,
    notes: [
      ...status.texts,
      ...(status.isMet ? [] : pendingReviewNote(chapter.pending_review_count)),
    ],
  }
}
