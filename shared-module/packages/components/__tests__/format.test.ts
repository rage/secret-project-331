import {
  formatFraction,
  formatList,
  formatPercent,
  formatSharePercent,
  formatShortDate,
  formatShortDateTime,
} from "../src/lib/utils/format"

// No zone suffix: parsed as local time, so the expected clock time holds in any zone.
const AT = new Date("2026-12-10T18:42:00")

describe("formatShortDate", () => {
  test("writes English day first with an abbreviated month", () => {
    expect(formatShortDate(new Date("2026-11-20T12:00:00"), "en")).toBe("20 Nov 2026")
  })

  test("follows the locale's own date order", () => {
    expect(formatShortDate(AT, "fi")).toBe("10.12.2026")
    expect(formatShortDate(AT, "en-US")).toBe("Dec 10, 2026")
  })
})

describe("formatShortDateTime", () => {
  test("joins date and time with the locale's word", () => {
    expect(formatShortDateTime(AT, "en")).toBe("10 Dec 2026 at 18:42")
    expect(formatShortDateTime(AT, "fi")).toBe("10.12.2026 klo 18.42")
    expect(formatShortDateTime(AT, "sv")).toBe("10 dec. 2026 kl. 18:42")
  })

  test("does not repeat the Ukrainian year suffix", () => {
    expect(formatShortDateTime(AT, "uk")).toBe("10 груд. 2026 р. о 18:42")
  })
})

describe("formatList", () => {
  test("joins with the locale's conjunction", () => {
    expect(formatList(["A", "B", "C"], "fi")).toBe("A, B ja C")
    expect(formatList(["A", "B"], "en")).toBe("A and B")
  })

  test("returns a single item unchanged", () => {
    expect(formatList(["A"], "en")).toBe("A")
  })
})

describe("formatFraction", () => {
  test("shows part and whole", () => {
    expect(formatFraction(235, 520, "en")).toBe("235 / 520")
  })

  test("groups digits the locale's way", () => {
    expect(formatFraction(1235, 5200, "en")).toBe("1,235 / 5,200")
  })
})

describe("percent helpers", () => {
  test("formatPercent rounds to whole percent", () => {
    expect(formatPercent(49.6, "en")).toBe("50%")
  })

  test("formatSharePercent divides part by whole", () => {
    expect(formatSharePercent(1, 4, "en")).toBe("25%")
  })
})
