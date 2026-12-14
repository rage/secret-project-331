"use client"

import { css, cx } from "@emotion/css"
import { clamp } from "lodash"
import React from "react"
import { useProgressBar } from "react-aria"

import { omitUndefined } from "../lib/utils/nullability"

export type MeterTone = "neutral" | "success" | "warning" | "danger"

/**
 * What the bar reports: `measure` is a reading within a range, such as disk usage
 * (role="meter"); `progress` is how far a task has advanced toward done, such as points toward
 * a completion (role="progressbar").
 */
export type MeterKind = "measure" | "progress"

/** The track's height: `compact` for a strip of many small bars, `large` for a bar that leads its block. */
export type MeterSize = "compact" | "default" | "large"

/**
 * What the unfilled part is drawn in: `neutral` gray, or `tinted`, a pale tint of the `success`
 * fill for a progress bar whose track should read as the rest of the same thing.
 */
export type MeterTrackTone = "neutral" | "tinted"

/** What the bar draws besides its fill; shared by `Meter` and `MeterInline`. */
interface MeterBarOptions {
  /** Optional reference marker on the same scale as `value` (e.g. a threshold). `null` draws none. */
  threshold?: number | null
  /**
   * End of the "missing" zone, on the same scale as `value`: the zone runs from the minimum to
   * here under the fill, so what shows is how far the value still has to go. `null`, or a value
   * already past it, draws none. The zone is not in the accessible value; say what is missing in
   * `valueLabel`.
   */
  missingUntil?: number | null
  tone?: MeterTone
  trackTone?: MeterTrackTone
  /**
   * Grays the bar for something that cannot advance now, such as a chapter that is not open, and
   * drops the missing zone. The role and value stay, so say why in `valueLabel` or beside the bar.
   */
  isDisabled?: boolean
}

export interface MeterProps extends MeterBarOptions {
  value: number
  minValue?: number
  maxValue: number
  /** Text label. Shown when `showLabel` is true; always used for the accessible name. */
  label: string
  /** Human-readable value, e.g. "1.4 h of 3 h (47%)". Becomes the accessible value text. */
  valueLabel?: string
  /** Shown in place of `valueLabel` when the accessible value says more than fits, e.g. "7 / 12". */
  valueText?: React.ReactNode
  /** Defaults to `measure`. */
  kind?: MeterKind
  size?: MeterSize
  /**
   * Show the label/value row above the bar. When false, the bar is compact and the label is
   * SR-only, so the bar itself carries no visible meaning — only safe on a dashboard where a
   * shared legend already states what every bar in it measures. A bar that stands alone (a table
   * cell, a single card) needs `MeterInline` instead, not `showLabel={false}`.
   */
  showLabel?: boolean
  className?: string
  "data-testid"?: string | undefined
}

// The yellow fill is 1.3:1 on the track, so the warning tone is edged like the missing zone.
const fillToneCss: Record<MeterTone, string> = {
  neutral: css`
    background: var(--color-gray-400);
  `,
  success: css`
    background: var(--tone-progress-fill);
  `,
  warning: css`
    background: var(--color-yellow-700);
    box-shadow: inset 0 0 0 1px var(--tone-warning-border);
  `,
  danger: css`
    background: var(--color-crimson-700);
  `,
}

const disabledFillCss = css`
  background: var(--tone-muted-border);
`

const rootCss = css`
  display: flex;
  flex-direction: column;
  gap: var(--space-2);
  width: 100%;
`

const compactRootCss = css`
  gap: var(--space-1);
`

const labelRowCss = css`
  display: flex;
  justify-content: space-between;
  gap: var(--space-3);
  font-size: var(--font-size-1);
  color: var(--color-gray-600);
`

const valueTextCss = css`
  color: var(--color-gray-700);
  font-weight: 600;
  font-variant-numeric: tabular-nums;
`

const disabledTextCss = css`
  color: var(--text-muted);
`

const trackCss = css`
  position: relative;
  display: block;
  border-radius: 999px;
  background: var(--meter-track);
  overflow: hidden;

  @media (forced-colors: active) {
    border: 1px solid CanvasText;
    background: Canvas;
  }
`

const trackToneCss: Record<MeterTrackTone, string | undefined> = {
  neutral: undefined,
  tinted: css`
    background: var(--tone-progress-track);
  `,
}

const disabledTrackCss = css`
  background: var(--tone-muted-fill);
`

const blockTrackCss = css`
  width: 100%;
`

const trackHeightCss: Record<MeterSize, string> = {
  compact: css`
    height: 6px;
  `,
  default: css`
    height: 8px;
  `,
  large: css`
    height: 16px;
  `,
}

const DIV_ELEMENT = "div" as const
const SPAN_ELEMENT = "span" as const

const fillCss = css`
  position: absolute;
  inset-block: 0;
  inset-inline-start: 0;
  border-radius: 999px;
  transition: width 0.3s ease;

  @media (prefers-reduced-motion: reduce) {
    transition: none;
  }

  @media (forced-colors: active) {
    forced-color-adjust: none;
    background: Highlight;
    box-shadow: none;
  }
`

const disabledFillForcedColorsCss = css`
  @media (forced-colors: active) {
    background: GrayText;
  }
`

// Told from the track by its edge, not its hue: the yellow is 1.1:1 on either track.
const missingZoneCss = css`
  position: absolute;
  inset-block: 0;
  inset-inline-start: 0;
  box-sizing: border-box;
  border-start-start-radius: 999px;
  border-end-start-radius: 999px;
  background: var(--tone-missing-fill);
  box-shadow: inset 0 0 0 1px var(--tone-missing-border);
  border-inline-end: 2px solid var(--tone-missing-border);

  @media (forced-colors: active) {
    forced-color-adjust: none;
    background: Canvas;
    box-shadow: none;
    border: 1px dashed CanvasText;
  }
`

// Threshold marker sits above the fill; keep it outside the clipped track so it stays visible.
const trackWithTickCss = css`
  overflow: visible;
`

const tickCss = css`
  position: absolute;
  top: -2px;
  bottom: -2px;
  width: 2px;
  background: var(--color-gray-600);

  @media (forced-colors: active) {
    background: CanvasText;
  }
`

function inlineSizePctCss(pct: number): string {
  return css`
    width: ${pct}%;
  `
}

/**
 * The bar: the missing zone, the tone fill out to `fillPct`, and the threshold tick when there is
 * one.
 *
 * `as` is the track's element, because the inline meter lives inside a `span` and the block one
 * inside a `div`; `tickClassName` differs only in how far the tick overhangs each track's height.
 */
const MeterTrack: React.FC<{
  as: "div" | "span"
  className: string
  fillPct: number
  thresholdPct: number | null
  missingPct: number | null
  tickClassName: string
  tone: MeterTone
  trackTone: MeterTrackTone
  isDisabled: boolean
}> = ({
  as: Track,
  className,
  fillPct,
  thresholdPct,
  missingPct,
  tickClassName,
  tone,
  trackTone,
  isDisabled,
}) => (
  <Track
    className={cx(
      trackCss,
      trackToneCss[trackTone],
      isDisabled && disabledTrackCss,
      thresholdPct !== null && trackWithTickCss,
      className,
    )}
    aria-hidden="true"
  >
    {!isDisabled && missingPct !== null && missingPct > fillPct ? (
      <span
        className={cx(missingZoneCss, inlineSizePctCss(missingPct))}
        data-meter-missing="true"
      />
    ) : null}
    <span
      className={cx(
        isDisabled ? disabledFillCss : fillToneCss[tone],
        fillCss,
        isDisabled && disabledFillForcedColorsCss,
        inlineSizePctCss(fillPct),
      )}
      data-meter-fill="true"
    />
    {thresholdPct !== null ? (
      <span
        className={cx(
          tickClassName,
          css`
            inset-inline-start: ${thresholdPct}%;
          `,
        )}
        data-meter-tick="true"
      />
    ) : null}
  </Track>
)

function clampPct(value: number, min: number, max: number): number {
  if (max <= min) {
    return 0
  }
  return clamp(((value - min) / (max - min)) * 100, 0, 100)
}

function clampPctOrNull(value: number | null | undefined, min: number, max: number): number | null {
  return typeof value === "number" ? clampPct(value, min, max) : null
}

/**
 * Horizontal bar for a value in a range, with optional threshold marker and missing zone. `kind`
 * picks the role; the visual bar is `aria-hidden`.
 */
export const Meter: React.FC<MeterProps> = ({
  value,
  minValue = 0,
  maxValue,
  label,
  valueLabel,
  valueText,
  threshold,
  missingUntil,
  tone = "neutral",
  trackTone = "neutral",
  kind = "measure",
  size = "default",
  isDisabled = false,
  showLabel = true,
  className,
  "data-testid": dataTestId,
}) => {
  const { progressBarProps, labelProps } = useProgressBar({
    label,
    value,
    minValue,
    maxValue,
    ...omitUndefined({ valueLabel }),
    ...(showLabel ? {} : { "aria-label": label }),
  })
  const visibleValue = valueText ?? valueLabel

  return (
    // useMeter would add nothing but role="meter progressbar", a multi-role fallback axe-core
    // rejects, so both kinds share useProgressBar and the role comes from `kind`.
    // oxlint-disable-next-line jsx-a11y/role-has-required-aria-props -- aria-valuenow is in progressBarProps
    <div
      {...progressBarProps}
      role={kind === "progress" ? "progressbar" : "meter"}
      className={cx(rootCss, size === "compact" && compactRootCss, className)}
      data-testid={dataTestId}
    >
      {showLabel ? (
        <div className={cx(labelRowCss, isDisabled && disabledTextCss)}>
          <span {...labelProps}>{label}</span>
          {visibleValue ? (
            <span className={cx(valueTextCss, isDisabled && disabledTextCss)}>{visibleValue}</span>
          ) : null}
        </div>
      ) : null}
      <MeterTrack
        as={DIV_ELEMENT}
        className={cx(blockTrackCss, trackHeightCss[size])}
        fillPct={clampPct(value, minValue, maxValue)}
        thresholdPct={clampPctOrNull(threshold, minValue, maxValue)}
        missingPct={clampPctOrNull(missingUntil, minValue, maxValue)}
        tickClassName={tickCss}
        tone={tone}
        trackTone={trackTone}
        isDisabled={isDisabled}
      />
    </div>
  )
}

/** How much room the bar is given: a short fixed length, or everything the row has left. */
export type MeterInlineTrackWidth = "compact" | "fill"

export interface MeterInlineProps extends MeterBarOptions {
  value: number
  minValue?: number
  maxValue: number
  /** Accessible name. Not displayed — the visible text is `valueText`. */
  label: string
  /** Short visible text beside the bar, e.g. "26 d". Used as the accessible value text too when `valueLabel` is omitted and this is a string. */
  valueText: React.ReactNode
  /** Full accessible value text, e.g. "26 days, past the 1 day threshold". */
  valueLabel?: string
  /** Short visible text after the bar, e.g. the threshold restated as "1 d". */
  secondaryText?: React.ReactNode
  /** Defaults to `measure`. */
  kind?: MeterKind
  /**
   * `compact`, the default, keeps the bar short and sizes the meter to its own content, for a
   * dense table cell. `fill` spreads the meter across the width it is given and hands the bar
   * whatever the text leaves over, so a column of them can be compared bar to bar. Both hold the
   * bar at the length below which a fill and a threshold tick stop reading.
   */
  trackWidth?: MeterInlineTrackWidth
  className?: string
}

const inlineRootCss = css`
  display: inline-flex;
  align-items: center;
  gap: var(--space-2);
  max-width: 100%;
`

const inlineRootFillCss = css`
  display: flex;
  width: 100%;
`

const inlineValueCss = css`
  color: var(--color-gray-700);
  font-weight: 600;
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
  /* Reserves the width of the longest short value and right-aligns inside it, so a column of
     these starts every track at the same x rather than stepping with the digit count. A value
     longer than the reservation still takes the room it needs. */
  min-width: 4ch;
  text-align: right;
`

const inlineSecondaryCss = css`
  color: var(--color-gray-500);
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
`

const inlineTrackCss = css`
  /* Narrower than this and the fill reads as either empty or full and a threshold tick has
     nowhere to sit; it may still give way when the row is tight. */
  flex: 0 1 auto;
  width: 6rem;
  min-width: 3rem;
  height: 6px;
`

const inlineTrackFillCss = css`
  flex: 1 1 6rem;
  width: auto;
`

const inlineRootWidthCss: Record<MeterInlineTrackWidth, string | undefined> = {
  compact: undefined,
  fill: inlineRootFillCss,
}

const inlineTrackWidthCss: Record<MeterInlineTrackWidth, string | undefined> = {
  compact: undefined,
  fill: inlineTrackFillCss,
}

const inlineTickCss = css`
  position: absolute;
  top: -1px;
  bottom: -1px;
  width: 2px;
  background: var(--color-gray-600);

  @media (forced-colors: active) {
    background: CanvasText;
  }
`

/**
 * A `Meter`'s value as text beside a short bar, for a table cell or another dense row where a
 * bare bar (`Meter` with `showLabel={false}`) would carry no visible meaning. The value is always
 * shown — there is no `showLabel` toggle.
 */
export const MeterInline: React.FC<MeterInlineProps> = ({
  value,
  minValue = 0,
  maxValue,
  label,
  valueText,
  valueLabel,
  secondaryText,
  threshold,
  missingUntil,
  tone = "neutral",
  trackTone = "neutral",
  kind = "measure",
  isDisabled = false,
  trackWidth = "compact",
  className,
}) => {
  const resolvedValueLabel = valueLabel ?? (typeof valueText === "string" ? valueText : undefined)
  const { progressBarProps } = useProgressBar({
    label,
    value,
    minValue,
    maxValue,
    ...omitUndefined({ valueLabel: resolvedValueLabel }),
    "aria-label": label,
  })

  const rootClassName = cx(inlineRootCss, inlineRootWidthCss[trackWidth], className)

  return (
    // oxlint-disable-next-line jsx-a11y/role-has-required-aria-props -- aria-valuenow is in progressBarProps
    <span
      {...progressBarProps}
      role={kind === "progress" ? "progressbar" : "meter"}
      className={rootClassName}
    >
      <span className={cx(inlineValueCss, isDisabled && disabledTextCss)}>{valueText}</span>
      <MeterTrack
        as={SPAN_ELEMENT}
        className={cx(inlineTrackCss, inlineTrackWidthCss[trackWidth])}
        fillPct={clampPct(value, minValue, maxValue)}
        thresholdPct={clampPctOrNull(threshold, minValue, maxValue)}
        missingPct={clampPctOrNull(missingUntil, minValue, maxValue)}
        tickClassName={inlineTickCss}
        tone={tone}
        trackTone={trackTone}
        isDisabled={isDisabled}
      />
      {secondaryText ? <span className={inlineSecondaryCss}>{secondaryText}</span> : null}
    </span>
  )
}
