import type { TFunction } from "i18next"

import type {
  ChapterProgress,
  UserCourseProgress,
} from "@/generated/course-material-api/types.generated"
import { formatPoints, hasThreshold } from "@/utils/completionThresholds"

/** What a progress chart counts. */
export type ProgressUnit = "points" | "exercises"

/** Named `ProgressUnit` values, for JSX where literal strings are linted. */
export const PROGRESS_UNIT = {
  POINTS: "points",
  EXERCISES: "exercises",
} as const satisfies Record<string, ProgressUnit>

/** One measure of a user's progress; `null` means the course does not define that number. */
export interface ProgressMeasure {
  given: number | null
  max: number | null
  /** Threshold in the same unit as `given`; `null` when there is none. */
  required: number | null
}

/** `measure` with a threshold of 0 treated as none, which is how completion treats it. */
export function withoutEmptyThreshold(measure: ProgressMeasure): ProgressMeasure {
  return hasThreshold(measure.required) ? measure : { ...measure, required: null }
}

/** A chart only makes sense against a positive maximum. */
export function hasChartMax(max: number | null): max is number {
  return max !== null && max > 0
}

/** Which part of a chart a tooltip line explains, and so which colour its dot has. */
export type ChartPart = "given" | "required" | "max"

/** One line of a chart's tooltip. */
export interface ChartExplanation {
  part: ChartPart
  text: string
}

/** What a chart says to screen readers and in its tooltip, so the two cannot disagree. */
export interface ProgressText {
  valueText: string
  explanations: ChartExplanation[]
}

/**
 * Builds the strings for one chart. `requiresExam` switches the threshold wording to exam
 * eligibility. Plural forms follow `max` (or `given` when there is no maximum).
 */
export function describeProgress(
  unit: ProgressUnit,
  measure: ProgressMeasure,
  t: TFunction,
  locale: string | undefined,
  requiresExam: boolean,
): ProgressText {
  const format = (value: number) => formatPoints(value, locale)
  const givenCount = measure.given ?? 0
  const given = format(givenCount)
  const max = hasChartMax(measure.max) ? measure.max : null
  const required = measure.required === null ? null : format(measure.required)

  let valueText =
    unit === "points"
      ? t("progress-points-given", { given, count: givenCount })
      : t("progress-exercises-given", { given, count: givenCount })
  if (max !== null) {
    const values = { given, max: format(max), count: max }
    valueText =
      unit === "points"
        ? t("progress-points-valuetext", values)
        : t("progress-exercises-valuetext", values)
  }

  const explanations: ChartExplanation[] = [
    {
      part: "given",
      text:
        unit === "points"
          ? t("progress-your-points", { given })
          : t("progress-exercises-attempted", { given }),
    },
  ]
  if (required !== null) {
    explanations.push({
      part: "required",
      text: requiresExam
        ? t("progress-required-for-exam", { required })
        : t("progress-required-for-completion", { required }),
    })
  }
  if (max !== null) {
    explanations.push({
      part: "max",
      text: t("progress-maximum", { max: format(max) }),
    })
  }

  return { valueText, explanations }
}

/** A whole percentage, 1-100, as the locale writes it: "25%" in English, "25 %" in Finnish. */
export function formatPercentage(percentage: number, locale: string | undefined): string {
  return new Intl.NumberFormat(locale, { style: "percent", maximumFractionDigits: 0 }).format(
    percentage / 100,
  )
}

/** Compared as the backend compares chapter points: to two decimals. */
export const hasEnoughPoints = (given: number, required: number): boolean =>
  Math.round(given * 100) >= Math.round(required * 100)

/** Whether the chapter has a per-chapter completion requirement in its module. */
export const hasChapterRequirement = (chapter: ChapterProgress): boolean =>
  (chapter.score_required ?? null) !== null || (chapter.attempted_required ?? null) !== null

/** Whether a student meets one chapter's per-chapter requirement, and what is left if not. */
export interface ChapterRequirementStatus {
  isMet: boolean
  /** One sentence per unmet part, or the single "met" text. */
  texts: string[]
}

export function describeChapterRequirement(
  chapter: ChapterProgress,
  t: TFunction,
  locale: string | undefined,
): ChapterRequirementStatus {
  if (chapter.meets_requirement) {
    return { isMet: true, texts: [t("chapter-requirement-met")] }
  }
  const format = (value: number) => formatPoints(value, locale)
  const texts: string[] = []
  const pointsRequired = chapter.score_required ?? null
  if (pointsRequired !== null && !hasEnoughPoints(chapter.score_given, pointsRequired)) {
    texts.push(
      t("chapter-requirement-points-status", {
        given: format(chapter.score_given),
        maximum: format(chapter.score_maximum),
        required: format(pointsRequired),
        count: chapter.score_maximum,
      }),
    )
  }
  const attemptedRequired = chapter.attempted_required ?? null
  if (attemptedRequired !== null && chapter.attempted_exercises < attemptedRequired) {
    texts.push(
      t("chapter-requirement-exercises-status", {
        given: chapter.attempted_exercises,
        maximum: chapter.total_exercises,
        required: attemptedRequired,
        count: chapter.total_exercises,
      }),
    )
  }
  return { isMet: false, texts }
}

/**
 * What a per-chapter module asks of every chapter, as one sentence; `null` when it sets no
 * percentage. `requiresExam` words it as exam eligibility.
 */
export function describeModuleChapterRequirement(
  module: Pick<
    UserCourseProgress,
    "chapter_points_percentage_threshold" | "chapter_exercises_attempted_percentage_threshold"
  >,
  t: TFunction,
  locale: string | undefined,
  requiresExam: boolean,
): string | null {
  const pointsPercentage = module.chapter_points_percentage_threshold ?? null
  const exercisesPercentage = module.chapter_exercises_attempted_percentage_threshold ?? null
  const points = pointsPercentage === null ? null : formatPercentage(pointsPercentage, locale)
  const exercises =
    exercisesPercentage === null ? null : formatPercentage(exercisesPercentage, locale)
  if (points !== null && exercises !== null) {
    return requiresExam
      ? t("chapter-requirement-for-exam-both", { points, exercises })
      : t("chapter-requirement-to-pass-both", { points, exercises })
  }
  if (points !== null) {
    return requiresExam
      ? t("chapter-requirement-for-exam-points", { points })
      : t("chapter-requirement-to-pass-points", { points })
  }
  if (exercises !== null) {
    return requiresExam
      ? t("chapter-requirement-for-exam-exercises", { exercises })
      : t("chapter-requirement-to-pass-exercises", { exercises })
  }
  return null
}
