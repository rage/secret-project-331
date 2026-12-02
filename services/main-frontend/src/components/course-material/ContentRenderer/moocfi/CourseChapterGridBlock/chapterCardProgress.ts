import type { TFunction } from "i18next"

import { describeChapterOpeningShort } from "@/components/course-progress/chapterOpeningText"
import {
  describeChapterRequirement,
  hasChapterRequirement,
} from "@/components/course-progress/progressText"
import type { UserChapterLockingStatus } from "@/generated/course-material-api/types.generated"
import { isClosedByTeacher } from "@/hooks/course-material/useUserChapterLocks"
import {
  type ChapterStanding,
  gatingChapterOf,
} from "@/hooks/course-material/useUserCourseProgress"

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

  if (isClosedByTeacher(lockStatus)) {
    return { ...NO_PROGRESS, points, notes: [t("chapter-card-closed-by-teacher")] }
  }

  if (opensByPoints && lockStatus?.status === "not_unlocked_yet") {
    const gating = gatingChapterOf(standings, chapterId)
    if (!gating) {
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

  if (!standing?.isPerChapterModule || !chapter || !hasChapterRequirement(chapter)) {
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
