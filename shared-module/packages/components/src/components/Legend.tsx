"use client"

import { css, cx } from "@emotion/css"
import React from "react"

import { colorSwatchCss, toneSwatchCss } from "./primitives/legendStyles"

/**
 * What a swatch stands for. The tone roles draw that tone's fill inside its border; `track`,
 * `trackTinted` and `disabled` are the parts of a `Meter` that are not a tone.
 */
export type LegendTone =
  | "progress"
  | "missing"
  | "success"
  | "warning"
  | "danger"
  | "neutral"
  | "info"
  | "muted"
  | "track"
  | "trackTinted"
  | "disabled"

/** `color` is any CSS color, for a series that has no tone, such as a chart library's palette. */
export type LegendSwatch = { tone: LegendTone; color?: never } | { color: string; tone?: never }

export type LegendItem = LegendSwatch & {
  key: string
  label: React.ReactNode
}

export type LegendOrientation = "horizontal" | "vertical"

export interface LegendProps {
  items: LegendItem[]
  /** Defaults to `horizontal`, which wraps. */
  orientation?: LegendOrientation
  /** Accessible name for the list, when no visible heading names it. */
  "aria-label"?: string
  "aria-labelledby"?: string
  className?: string
}

const listCss = css`
  display: flex;
  flex-wrap: wrap;
  gap: var(--space-2) var(--space-4);
  margin: 0;
  padding: 0;
  list-style: none;
  font-size: var(--font-size-1);
  color: var(--text-default);
  text-align: start;
`

const verticalCss = css`
  flex-direction: column;
  flex-wrap: nowrap;
`

const itemCss = css`
  display: flex;
  align-items: center;
  gap: var(--space-3);
`

const swatchCss = css`
  flex: none;
  display: inline-block;
  width: var(--space-4);
  height: var(--space-3);
  border-radius: 999px;

  @media (forced-colors: active) {
    forced-color-adjust: none;
    border: 1px solid CanvasText;
  }
`

/**
 * The key to a chart's colors: one swatch and label per part. The swatches are decorative, so
 * each label must make sense without its color.
 */
export const Legend: React.FC<LegendProps> = ({
  items,
  orientation = "horizontal",
  "aria-label": ariaLabel,
  "aria-labelledby": ariaLabelledBy,
  className,
}) => (
  <ul
    // oxlint-disable-next-line jsx-a11y/no-redundant-roles -- list-style: none makes VoiceOver drop the implicit list role; this restores it
    role="list"
    aria-label={ariaLabel}
    aria-labelledby={ariaLabelledBy}
    className={cx(listCss, orientation === "vertical" && verticalCss, className)}
  >
    {items.map((item) => (
      <li key={item.key} className={itemCss}>
        <span
          aria-hidden="true"
          className={cx(
            swatchCss,
            item.tone !== undefined ? toneSwatchCss[item.tone] : colorSwatchCss(item.color),
          )}
          data-legend-swatch={item.tone ?? "color"}
        />
        <span>{item.label}</span>
      </li>
    ))}
  </ul>
)
