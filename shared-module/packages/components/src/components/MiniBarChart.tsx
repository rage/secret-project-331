"use client"

import { css, cx } from "@emotion/css"
import React, { useId, useState } from "react"
import {
  mergeProps,
  useFocusRing,
  useHover,
  useKeyboard,
  useLocale,
  usePress,
  VisuallyHidden,
} from "react-aria"

export interface MiniBarChartBar {
  key: string
  /** Full name of the bar, e.g. "Week of 3 Nov 2026"; the table row header and the readout. */
  label: string
  /** Negative values draw as zero. */
  value: number
  /** The value as text, e.g. "12 answers". Defaults to the number. */
  valueLabel?: string
  /** Axis label under this bar, e.g. "Nov". Give one to a few bars only; they do not wrap. */
  tick?: string
}

export interface MiniBarChartProps {
  /** In reading order. */
  bars: MiniBarChartBar[]
  /** Names the chart: the caption of the table and the name of an interactive plot. */
  label: string
  /** Header of the table's first column, over the bars' labels. */
  labelHeader: string
  /** Header of the table's second column, over the values. */
  valueHeader: string
  /** One sentence that sums the series up, read before the table. */
  summary?: string
  /** The value a full-height bar stands for. Defaults to the largest value. */
  maxValue?: number
  /** The scale's upper end as text beside the plot's top, e.g. "24". */
  maxValueLabel?: string
  /** Plot height in pixels. */
  height?: number
  /**
   * Lets hover, touch and the arrow keys pick a bar, and shows its label and value above the
   * plot. Leave off for a decorative strip.
   */
  isInteractive?: boolean
  className?: string
  "data-testid"?: string | undefined
}

const DEFAULT_HEIGHT_PX = 64
/* oxlint-disable i18next/no-literal-string -- key names */
const KEY = { LEFT: "ArrowLeft", RIGHT: "ArrowRight", HOME: "Home", END: "End", ESCAPE: "Escape" }
/* oxlint-enable i18next/no-literal-string */
const TABLE_ELEMENT = "div" as const

const rootCss = css`
  display: grid;
  gap: var(--space-2);
  min-width: 0;
`

const readoutCss = css`
  display: flex;
  gap: var(--space-3);
  /* One line stays reserved, so picking a bar never moves the plot. */
  min-height: 1.4em;
  margin: 0;
  font-size: var(--font-size-1);
  line-height: 1.4;
  color: var(--text-muted);
`

const readoutValueCss = css`
  color: var(--text-default);
  font-weight: 600;
  font-variant-numeric: tabular-nums;
`

const frameCss = css`
  display: flex;
  gap: var(--space-3);
  min-width: 0;
`

const scaleCss = css`
  flex: none;
  font-size: var(--font-size-0);
  line-height: 1;
  color: var(--text-muted);
  font-variant-numeric: tabular-nums;
`

const plotAreaCss = css`
  flex: 1;
  display: grid;
  gap: var(--space-2);
  min-width: 0;
`

function columnsCss(count: number): string {
  return css`
    display: grid;
    grid-template-columns: repeat(${count}, minmax(0, 1fr));
    gap: var(--space-1);
  `
}

const plotCss = css`
  align-items: stretch;
  border-block-end: 1px solid var(--border-indicator);
  border-radius: var(--radius-1) var(--radius-1) 0 0;

  &[data-focus-visible="true"] {
    outline: var(--focus-ring-width) solid var(--focus-ring-color);
    outline-offset: var(--focus-ring-offset);
  }

  @media (forced-colors: active) {
    border-block-end-color: CanvasText;
  }
`

function plotHeightCss(heightPx: number): string {
  return css`
    height: ${heightPx}px;
  `
}

// The column, not the bar, takes the pointer, so a short or empty bar is as easy to hit.
const columnCss = css`
  display: flex;
  align-items: flex-end;
  border-radius: var(--radius-1) var(--radius-1) 0 0;

  /* The picked bar is told by the band behind it as well as its darker fill. */
  &[data-active="true"] {
    background: var(--tone-progress-track);
  }

  @media (forced-colors: active) {
    &[data-active="true"] {
      forced-color-adjust: none;
      background: Canvas;
      outline: 1px solid Highlight;
    }
  }
`

const barCss = css`
  width: 100%;
  border-radius: var(--radius-1) var(--radius-1) 0 0;
  background: var(--tone-progress-fill);

  [data-active="true"] > & {
    background: var(--tone-progress-border);
  }

  @media (forced-colors: active) {
    forced-color-adjust: none;
    background: CanvasText;

    [data-active="true"] > & {
      background: Highlight;
    }
  }
`

// A value too small for a pixel still shows as present.
const nonZeroBarCss = css`
  min-height: 2px;
`

const ticksCss = css`
  font-size: var(--font-size-0);
  line-height: 1.2;
  color: var(--text-muted);
  min-height: 1.2em;

  span {
    white-space: nowrap;
  }
`

function barHeightCss(heightPct: number): string {
  return css`
    height: ${heightPct}%;
  `
}

function tickColumnCss(index: number): string {
  return css`
    grid-column: ${index + 1};
    grid-row: 1;
  `
}

const valueTextOf = (bar: MiniBarChartBar): string => bar.valueLabel ?? String(bar.value)

const BarColumn: React.FC<{
  heightPct: number
  isActive: boolean
  isInteractive: boolean
  onActivate: () => void
  onDeactivate: () => void
}> = ({ heightPct, isActive, isInteractive, onActivate, onDeactivate }) => {
  const { hoverProps } = useHover({
    isDisabled: !isInteractive,
    onHoverStart: onActivate,
    onHoverEnd: onDeactivate,
  })
  // Touch has no hover, so a tap picks the bar.
  const { pressProps } = usePress({ isDisabled: !isInteractive, onPress: onActivate })
  return (
    <span
      {...(isInteractive ? mergeProps(hoverProps, pressProps) : {})}
      className={columnCss}
      data-active={isActive ? "true" : undefined}
      data-mini-bar="true"
    >
      <span className={cx(barCss, barHeightCss(heightPct), heightPct > 0 && nonZeroBarCss)} />
    </span>
  )
}

/**
 * A small bar chart for a short series, such as activity per week. Screen readers get a table
 * in place of the bars, so `label`, `labelHeader` and `valueHeader` are required. For axes,
 * several series or more than a few dozen bars, use a full chart.
 */
export const MiniBarChart: React.FC<MiniBarChartProps> = ({
  bars,
  label,
  labelHeader,
  valueHeader,
  summary,
  maxValue,
  maxValueLabel,
  height = DEFAULT_HEIGHT_PX,
  isInteractive = false,
  className,
  "data-testid": dataTestId,
}) => {
  const readoutId = useId()
  const { direction } = useLocale()
  const [activeIndex, setActiveIndex] = useState<number | null>(null)
  const { focusProps, isFocused, isFocusVisible } = useFocusRing()

  const scaleMax = Math.max(maxValue ?? 0, ...bars.map((bar) => bar.value), 0)
  // Rounded so that close values share a class.
  const heightPctOf = (value: number) =>
    scaleMax > 0 ? Math.round(Math.min(100, (Math.max(0, value) / scaleMax) * 100)) : 0

  const stepActive = (step: 1 | -1) =>
    setActiveIndex((previous) => {
      if (previous === null) {
        return step === 1 ? 0 : bars.length - 1
      }
      return Math.min(bars.length - 1, Math.max(0, previous + step))
    })
  const isRtl = direction === "rtl"
  const forward = isRtl ? KEY.LEFT : KEY.RIGHT
  const backward = isRtl ? KEY.RIGHT : KEY.LEFT
  const { keyboardProps } = useKeyboard({
    onKeyDown: (event) => {
      if (event.key === forward) {
        stepActive(1)
      } else if (event.key === backward) {
        stepActive(-1)
      } else if (event.key === KEY.HOME) {
        setActiveIndex(0)
      } else if (event.key === KEY.END) {
        setActiveIndex(bars.length - 1)
      } else if (event.key === KEY.ESCAPE && activeIndex !== null) {
        setActiveIndex(null)
      } else {
        event.continuePropagation()
        return
      }
      event.preventDefault()
    },
  })

  const activeBar = activeIndex === null ? undefined : bars[activeIndex]
  const hasTicks = bars.some((bar) => bar.tick !== undefined)
  const hasBars = bars.length > 0

  const columns = bars.map((bar, index) => (
    <BarColumn
      key={bar.key}
      heightPct={heightPctOf(bar.value)}
      isActive={index === activeIndex}
      isInteractive={isInteractive}
      onActivate={() => setActiveIndex(index)}
      onDeactivate={() => setActiveIndex((previous) => (previous === index ? null : previous))}
    />
  ))
  const plotClassName = cx(columnsCss(bars.length), plotCss, plotHeightCss(height))

  return (
    <div className={cx(rootCss, className)} data-testid={dataTestId}>
      {isInteractive ? (
        // Announced only while the plot has focus: hovering must not talk over a screen reader.
        <p id={readoutId} className={readoutCss} aria-live={isFocused ? "polite" : "off"}>
          {activeBar ? (
            <>
              <span>{activeBar.label}</span>
              <span className={readoutValueCss}>{valueTextOf(activeBar)}</span>
            </>
          ) : null}
        </p>
      ) : null}
      <div className={frameCss}>
        {maxValueLabel !== undefined ? (
          <span className={scaleCss} aria-hidden="true">
            {maxValueLabel}
          </span>
        ) : null}
        <div className={plotAreaCss}>
          {isInteractive && hasBars ? (
            <div
              {...mergeProps(focusProps, keyboardProps, { onBlur: () => setActiveIndex(null) })}
              role="group"
              aria-label={label}
              aria-describedby={readoutId}
              // oxlint-disable-next-line jsx-a11y/no-noninteractive-tabindex -- one tab stop for the plot; the arrow keys move between its bars
              tabIndex={0}
              className={plotClassName}
              data-focus-visible={isFocusVisible ? "true" : undefined}
            >
              {columns}
            </div>
          ) : (
            <div className={plotClassName} aria-hidden="true">
              {columns}
            </div>
          )}
          {hasTicks ? (
            <div className={cx(columnsCss(bars.length), ticksCss)} aria-hidden="true">
              {bars.map((bar, index) =>
                bar.tick === undefined ? null : (
                  <span key={bar.key} className={tickColumnCss(index)}>
                    {bar.tick}
                  </span>
                ),
              )}
            </div>
          ) : null}
        </div>
      </div>
      <VisuallyHidden elementType={TABLE_ELEMENT}>
        {summary !== undefined ? <p>{summary}</p> : null}
        <table>
          <caption>{label}</caption>
          <thead>
            <tr>
              <th scope="col">{labelHeader}</th>
              <th scope="col">{valueHeader}</th>
            </tr>
          </thead>
          <tbody>
            {bars.map((bar) => (
              <tr key={bar.key}>
                <th scope="row">{bar.label}</th>
                <td>{valueTextOf(bar)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </VisuallyHidden>
    </div>
  )
}
