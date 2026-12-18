/// <reference types="jest" />

import { computeModuleTimings } from "../durations"

describe("computeModuleTimings", () => {
  test("measures each completion from enrolling and from the one before it, in date order", () => {
    const enrolledAt = new Date("2026-09-02T00:00:00Z")
    const day = 24 * 60 * 60
    const timings = computeModuleTimings(
      ["2026-11-28T00:00:00Z", "2026-11-12T00:00:00Z"],
      (at) => new Date(at),
      enrolledAt,
    )
    expect(
      timings.map(({ sinceEnrollmentSeconds, gapSeconds }) => ({
        sinceEnrollmentSeconds,
        gapSeconds,
      })),
    ).toEqual([
      { sinceEnrollmentSeconds: 71 * day, gapSeconds: null },
      { sinceEnrollmentSeconds: 87 * day, gapSeconds: 16 * day },
    ])
  })
})
