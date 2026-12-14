// The i18next literal-string lint only runs on .tsx, so the `Intl` option literals live here.

const PERCENT = 100

/** Unit label for percentage inputs. */
export const PERCENT_UNIT = "%"

const FRACTION_SEPARATOR = " / "

const SHORT_DATE_OPTIONS = { day: "numeric", month: "short", year: "numeric" } as const
const LONG_DATE_TIME_OPTIONS = { dateStyle: "long", timeStyle: "short" } as const
const TIME_PART_TYPES: ReadonlySet<Intl.DateTimeFormatPartTypes> = new Set([
  "hour",
  "minute",
  "dayPeriod",
])

/**
 * Bare English resolves to US formats in `Intl`, which put the month first; the product writes
 * dates day first in every language.
 */
const dateLocale = (locale: string): string => (locale === "en" ? "en-GB" : locale)

/** A date with the month abbreviated: "20 Nov 2026", "20.11.2026" in Finnish. */
export const formatShortDate = (at: Date, locale: string): string =>
  new Intl.DateTimeFormat(dateLocale(locale), SHORT_DATE_OPTIONS).format(at)

/**
 * A date and time of day to the minute, in the viewer's time zone: "10 Dec 2026 at 18:42",
 * "10.12.2026 klo 18.42" in Finnish. The date part matches `formatShortDate`.
 */
export const formatShortDateTime = (at: Date, locale: string): string => {
  const date = formatShortDate(at, locale)
  // Only the long style joins date and time with the locale's word for "at"; its date spells the
  // month out, so just the join and the time are taken from it.
  const parts = new Intl.DateTimeFormat(dateLocale(locale), LONG_DATE_TIME_OPTIONS).formatToParts(
    at,
  )
  const timeStart = parts.findIndex((part) => TIME_PART_TYPES.has(part.type))
  const time = parts
    .slice(timeStart)
    .map((part) => part.value)
    .join("")
  const before = parts[timeStart - 1]
  const join = before?.type === "literal" ? before.value : " "
  // Ukrainian ends both the short date and the join with the same year suffix.
  const [firstJoinWord, ...otherJoinWords] = join.trim().split(/\s+/)
  const isRepeated = otherJoinWords.length > 0 && firstJoinWord && date.endsWith(firstJoinWord)
  const joinText = isRepeated ? ` ${otherJoinWords.join(" ")} ` : join
  return `${date}${joinText}${time}`
}

/** `items` as one phrase the way `locale` lists things: "A, B and C". */
export const formatList = (items: readonly string[], locale: string): string =>
  new Intl.ListFormat(locale, { type: "conjunction" }).format(items)

/** `part` out of `whole` as two numbers in `locale`'s digits and grouping: "235 / 520". */
export const formatFraction = (part: number, whole: number, locale?: string): string => {
  const numberFormat = new Intl.NumberFormat(locale)
  return `${numberFormat.format(part)}${FRACTION_SEPARATOR}${numberFormat.format(whole)}`
}

/** A percent value (0-100) as display text, in `locale`'s own percent convention. */
export const formatPercent = (percent: number, locale?: string): string =>
  new Intl.NumberFormat(locale, { style: "percent", maximumFractionDigits: 0 }).format(
    percent / PERCENT,
  )

/** `part` out of `whole` as whole percent. `whole` must be non-zero. */
export const formatSharePercent = (part: number, whole: number, locale?: string): string =>
  formatPercent((part / whole) * PERCENT, locale)
