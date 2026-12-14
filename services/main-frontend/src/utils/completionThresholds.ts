/** Points are stored to two decimals, so a whole score must not render as "5.00". */
export const formatPoints = (points: number, locale: string | undefined): string =>
  points.toLocaleString(locale, { maximumFractionDigits: 2 })

/** `points` to two decimals, without float noise. */
export const roundPoints = (points: number): number => Math.round(points * 100) / 100

/** An automatic-completion threshold of 0 or none asks nothing, so it is not shown. */
export const hasThreshold = (required: number | null | undefined): required is number =>
  required !== null && required !== undefined && required > 0

/** Whether `given` meets `required`; the backend compares both rounded to two decimals. */
export const meetsThreshold = (required: number, given: number): boolean =>
  roundPoints(given) >= roundPoints(required)

/** How many points `given` is short of `required`, rounded; 0 without a threshold or once met. */
export const missingPoints = (required: number | null, given: number): number =>
  required === null || meetsThreshold(required, given) ? 0 : roundPoints(required - given)

/** How many exercises `attempted` is short of `required`; 0 without a threshold or once met. */
export const missingExercises = (required: number | null, attempted: number): number =>
  required === null ? 0 : Math.max(required - attempted, 0)

/** The fields of a module's progress that decide whether its requirements are met. */
export interface ModuleRequirementStanding {
  per_chapter?: unknown
  chapter_requirement_counts: { total: number; unmet_chapter_numbers: number[] }
  score_required?: number | null
  score_given: number
  attempted_exercises_required?: number | null
  attempted_exercises?: number | null
}

/**
 * Whether the student meets every requirement of an automatically completed module. A `by_exam`
 * module also needs the exam passed, which this does not check.
 */
export const meetsCompletionRequirements = (standing: ModuleRequirementStanding): boolean => {
  const counts = standing.chapter_requirement_counts
  if ((standing.per_chapter ?? null) !== null && counts.total > 0) {
    return counts.unmet_chapter_numbers.length === 0
  }
  const pointsRequired = standing.score_required
  const exercisesRequired = standing.attempted_exercises_required
  return (
    (!hasThreshold(pointsRequired) || meetsThreshold(pointsRequired, standing.score_given)) &&
    (!hasThreshold(exercisesRequired) || (standing.attempted_exercises ?? 0) >= exercisesRequired)
  )
}
