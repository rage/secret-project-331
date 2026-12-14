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
