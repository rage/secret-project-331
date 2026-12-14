// The i18next literal-string lint only runs on .tsx, so these presentational literals live here.

import type { BadgeTone } from "../components/Badge"
import type { InfoboxTone } from "../components/Infobox"
import type { LegendTone } from "../components/Legend"
import type { MeterKind, MeterTone, MeterTrackTone } from "../components/Meter"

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

/** Track tones accepted by `Meter` and `MeterInline`. */
export const METER_TRACK_TONE = {
  NEUTRAL: "neutral",
  TINTED: "tinted",
} as const satisfies Record<string, MeterTrackTone>

/** Swatch tones accepted by `Legend` items. */
export const LEGEND_TONE = {
  PROGRESS: "progress",
  MISSING: "missing",
  SUCCESS: "success",
  WARNING: "warning",
  DANGER: "danger",
  NEUTRAL: "neutral",
  INFO: "info",
  MUTED: "muted",
  TRACK: "track",
  TRACK_TINTED: "trackTinted",
  DISABLED: "disabled",
} as const satisfies Record<string, LegendTone>

/** Joins short phrases that lack their own capital or full stop, e.g. "fi, slug". */
export const LIST_SEPARATOR = ", "

/** Joins capitalised facts shown on one line, e.g. "5 ECTS. Completed 2 days ago". */
export const SENTENCE_SEPARATOR = ". "
