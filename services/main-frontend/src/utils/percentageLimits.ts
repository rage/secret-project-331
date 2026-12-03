/** Inclusive limits of a percentage input; the backend rejects values outside them. */
interface PercentageRange {
  min: number
  max: number
}

/** A module's per-chapter completion percentages and its chapter unlock percentage. */
export const MODULE_CHAPTER_PERCENTAGE_RANGE: PercentageRange = { min: 1, max: 100 }

/** A chapter's unlock and completion percentage overrides. */
export const CHAPTER_OVERRIDE_PERCENTAGE_RANGE: PercentageRange = { min: 0, max: 100 }

/** Whether `value` is a number within `range`. */
export const isWithinPercentageRange = (range: PercentageRange, value: unknown): boolean =>
  typeof value === "number" && value >= range.min && value <= range.max
