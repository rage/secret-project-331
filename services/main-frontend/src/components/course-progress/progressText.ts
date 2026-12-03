import type { TFunction } from "i18next"

import type { ChapterProgress } from "@/generated/course-material-api/types.generated"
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

/** Whether the chapter has a per-chapter completion requirement in its module. */
export const hasChapterRequirement = (chapter: ChapterProgress): boolean =>
  (chapter.score_required ?? null) !== null || (chapter.attempted_required ?? null) !== null

/** The words for each pair of per-chapter percentages a module can set, already formatted. */
export interface PerChapterRequirementWords {
  both: (points: string, exercises: string) => string
  points: (points: string) => string
  exercises: (exercises: string) => string
}

/** A module's per-chapter requirement in `words`; `null` when it sets neither percentage. */
export function describePerChapterRequirement(
  pointsPercentage: number | null | undefined,
  exercisesPercentage: number | null | undefined,
  formatPercentage: (percentage: number) => string,
  words: PerChapterRequirementWords,
): string | null {
  const points = typeof pointsPercentage === "number" ? formatPercentage(pointsPercentage) : null
  const exercises =
    typeof exercisesPercentage === "number" ? formatPercentage(exercisesPercentage) : null
  if (points !== null && exercises !== null) {
    return words.both(points, exercises)
  }
  if (points !== null) {
    return words.points(points)
  }
  return exercises === null ? null : words.exercises(exercises)
}

/** The per-chapter requirement as a phrase that teacher views fit into a longer sentence. */
export const perChapterRequirementPhrase = (t: TFunction): PerChapterRequirementWords => ({
  both: (points, exercises) => t("requirement-phrase-per-chapter-both", { points, exercises }),
  points: (percentage) => t("requirement-phrase-per-chapter-points", { percentage }),
  exercises: (percentage) => t("requirement-phrase-per-chapter-exercises", { percentage }),
})
