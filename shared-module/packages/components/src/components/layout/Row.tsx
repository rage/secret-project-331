"use client"

import { css, cx } from "@emotion/css"
import React from "react"

import { type Gap, gapCss } from "./gap"
import type { StackElement } from "./Stack"

export type RowAlign = "start" | "center" | "end" | "baseline" | "stretch"
export type RowJustify = "start" | "center" | "end" | "between"

export interface RowProps extends React.HTMLAttributes<HTMLElement> {
  /** Space between items, and between lines once they wrap. Defaults to `sm` (8 px). */
  gap?: Gap
  /** Cross-axis alignment. Defaults to `center`. */
  align?: RowAlign
  /** Main-axis distribution. `between` pushes the first and last items to the two ends. */
  justify?: RowJustify
  /** Set to keep the items on one line; they wrap by default. */
  isSingleLine?: boolean
  /** The element to render. Defaults to `div`. */
  as?: StackElement
  ref?: React.Ref<HTMLElement>
}

const rowCss = css`
  display: flex;
  flex-wrap: wrap;
`

const singleLineCss = css`
  flex-wrap: nowrap;
`

const alignCss: Record<RowAlign, string> = {
  start: css`
    align-items: flex-start;
  `,
  center: css`
    align-items: center;
  `,
  end: css`
    align-items: flex-end;
  `,
  baseline: css`
    align-items: baseline;
  `,
  stretch: css`
    align-items: stretch;
  `,
}

const justifyCss: Record<RowJustify, string> = {
  start: css`
    justify-content: flex-start;
  `,
  center: css`
    justify-content: center;
  `,
  end: css`
    justify-content: flex-end;
  `,
  between: css`
    justify-content: space-between;
  `,
}

/** Items side by side on a line that wraps: badges, buttons, a name and its status. */
export const Row: React.FC<RowProps> = ({
  gap = "sm",
  align = "center",
  justify = "start",
  isSingleLine = false,
  as = "div",
  className,
  ...rest
}) =>
  React.createElement(as, {
    ...rest,
    className: cx(
      rowCss,
      gapCss[gap],
      alignCss[align],
      justifyCss[justify],
      isSingleLine && singleLineCss,
      className,
    ),
  })
