import { css } from "@emotion/css"

import { secondaryFont } from "@/shared-module/common/styles"
import { LEGEND_TONE, type LegendTone } from "@/shared-module/components"

import type { ChartPart } from "./progressText"

/** Colors shared by the course progress charts and the exercise list. */
export const progressColors = {
  fill: "var(--tone-progress-fill)",
  /** The donut's ring under the points. */
  track: "var(--color-green-200)",
  /** The donut's threshold arc. */
  required: "var(--tone-missing-fill)",
  heading: "var(--color-green-700)",
  text: "var(--text-default)",
  mutedText: "var(--text-muted)",
  rule: "var(--color-clear-400)",
  panel: "var(--color-blue-50)",
  error: "var(--color-crimson-700)",
}

/** The key swatch for each part of a bar drawn with the shared `Meter` on a tinted track. */
export const CHART_PART_TONE: Record<ChartPart, LegendTone> = {
  given: LEGEND_TONE.PROGRESS,
  required: LEGEND_TONE.MISSING,
  max: LEGEND_TONE.TRACK_TINTED,
}

/** Screen-reader-only text sits inside paragraphs and list items, so it must be inline. */
export const INLINE_ELEMENT = "span"

/** The small gray "?" that opens a chart's or the requirements' explanation. */
export const helpButtonCss = css`
  --btn-icon-fg: var(--color-gray-400);
  --btn-icon-fg-hover: var(--color-gray-600);
  --btn-icon-fg-pressed: var(--color-gray-700);

  width: 1.5rem;
  height: 1.5rem;
  min-width: 0;
  padding: 0;
  font: 700 0.9375rem/1 ${secondaryFont};
  text-transform: none;
`
