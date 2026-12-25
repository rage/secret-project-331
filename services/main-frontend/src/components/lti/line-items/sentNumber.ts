import { formatNumber } from "@/shared-module/common/utils/numbers"

const LONGEST_IN_FULL = 1e9

/** A number that a tool sent. A huge one is shortened, since written out it can fill hundreds of digits. */
export const sentNumber = (value: number, locale: string): string =>
  Math.abs(value) < LONGEST_IN_FULL
    ? formatNumber(value, locale)
    : new Intl.NumberFormat(locale, {
        notation: "scientific",
        maximumSignificantDigits: 3,
      }).format(value)
