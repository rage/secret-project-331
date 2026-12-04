// The i18next literal-string lint only runs on .tsx, so these presentational literals live here.

import type { BadgeTone } from "../components/Badge"
import type { InfoboxTone } from "../components/Infobox"
import type { MeterKind, MeterTone } from "../components/Meter"

/**
 * Tone names accepted by `Badge`, `Infobox` and `Meter`; each takes its own subset. Constrained to
 * those unions so a tone no component accepts fails the build instead of lingering as dead copy.
 */
export const TONE = {
  NEUTRAL: "neutral",
  INFO: "info",
  SUCCESS: "success",
  WARNING: "warning",
  DANGER: "danger",
} as const satisfies Record<string, BadgeTone | InfoboxTone | MeterTone>

/** Kinds accepted by `Meter` and `MeterInline`. */
export const METER_KIND = {
  MEASURE: "measure",
  PROGRESS: "progress",
} as const satisfies Record<string, MeterKind>

/** Joins short phrases that lack their own capital or full stop, e.g. "fi, slug". */
export const LIST_SEPARATOR = ", "

/** Joins capitalised facts shown on one line, e.g. "5 ECTS. Completed 2 days ago". */
export const SENTENCE_SEPARATOR = ". "

/** The one glyph for a value that does not exist. Drop the segment instead where a list allows it. */
export const ABSENT_LABEL = "—"
