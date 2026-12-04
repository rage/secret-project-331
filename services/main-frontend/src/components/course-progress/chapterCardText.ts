import type { TFunction } from "i18next"

import type { ChapterProgress } from "@/generated/course-material-api/types.generated"
import type { ChapterStanding } from "@/hooks/course-material/useUserCourseProgress"
import { formatPoints } from "@/utils/completionThresholds"

import {
  type ChapterAvailability,
  type ChapterRowNote,
  describeChapterNotes,
  describeExercisesMeasure,
  describePointsMeasure,
} from "./chapterRowText"
import { hasChapterRequirement } from "./progressText"

/** A chapter card's points pill. */
export interface ChapterCardPoints {
  /** The visible "7.5 / 12", which screen readers skip for `label`. */
  givenText: string
  maxText: string
  /** "7.5 of 12 points, completion requirement not met yet". */
  label: string
  /** What the toggletip says and whether to show the check; `null` makes the pill plain text. */
  requirement: { countSentence: string; sentences: string[]; isMet: boolean } | null
}

/** Everything a chapter card's badges say, in their left-to-right order. */
export interface ChapterCardText {
  /** Why the student can't answer the chapter, then a pending review: the progress rows' notes. */
  notes: ChapterRowNote[]
  points: ChapterCardPoints | null
}

/** What `describeChapterCard` describes; `standing` is `null` for a chapter without exercises. */
export interface ChapterCardInput {
  chapter: { opens_at?: string | null }
  standing: ChapterStanding | null
  availability: ChapterAvailability
  /** The chapter whose points open this one, if any. */
  gating: ChapterProgress | null
  /** False where the card hides points, such as a chapter that has not opened. */
  showsPoints: boolean
}

/**
 * Describes a chapter grid card's badges with the progress block's builders, so the two can't
 * disagree. `standing` is `null` before progress loads.
 */
export function describeChapterCard(
  { chapter, standing, availability, gating, showsPoints }: ChapterCardInput,
  t: TFunction,
  locale: string | undefined,
): ChapterCardText {
  const progress = standing?.chapter ?? null
  const { pendingReview, access } = describeChapterNotes(
    {
      opens_at: chapter.opens_at ?? null,
      pending_review_count: progress?.pending_review_count ?? 0,
    },
    availability,
    gating,
    t,
    locale,
  )
  return {
    notes: [access, pendingReview].filter((note) => note !== null),
    points:
      showsPoints && progress
        ? describePoints(
            progress,
            standing?.completionMethod === "by_exam",
            availability,
            t,
            locale,
          )
        : null,
  }
}

function describePoints(
  chapter: ChapterProgress,
  requiresExam: boolean,
  availability: ChapterAvailability,
  t: TFunction,
  locale: string | undefined,
): ChapterCardPoints {
  const values = {
    given: formatPoints(chapter.score_given, locale),
    max: formatPoints(chapter.score_maximum, locale),
    count: chapter.score_maximum,
  }
  const visible = { givenText: values.given, maxText: values.max }
  if (!hasChapterRequirement(chapter)) {
    return { ...visible, label: t("chapter-row-points-count", values), requirement: null }
  }

  const points = describePointsMeasure(chapter, availability, requiresExam, t, locale)
  const exercises = describeExercisesMeasure(chapter, availability, requiresExam, t, locale)
  const isMet = chapter.meets_requirement
  const labelKey = isMet
    ? requiresExam
      ? "chapter-card-points-met-exam"
      : "chapter-card-points-met"
    : requiresExam
      ? "chapter-card-points-not-met-exam"
      : "chapter-card-points-not-met"
  // The points sentence carries the requirement; the exercises one is added when it says more.
  const sentences = [
    points.requirementSentence,
    points.requirementSentence === null || exercises.missingText !== null
      ? exercises.requirementSentence
      : null,
  ].filter((sentence): sentence is string => sentence !== null)
  return {
    ...visible,
    label: t(labelKey, values),
    requirement: { countSentence: points.countSentence, sentences, isMet },
  }
}
