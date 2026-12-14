"use client"

import { css, cx } from "@emotion/css"
import React from "react"

import { type Gap, gapCss } from "./gap"

export type StackElement =
  | "div"
  | "section"
  | "article"
  | "aside"
  | "header"
  | "footer"
  | "main"
  | "nav"
  | "form"
  | "ul"
  | "ol"
  | "li"
  | "span"

export interface StackProps extends React.HTMLAttributes<HTMLElement> {
  /** Space between children. Defaults to `md` (16 px). */
  gap?: Gap
  /** The element to render. Defaults to `div`. */
  as?: StackElement
  ref?: React.Ref<HTMLElement>
}

const stackCss = css`
  display: grid;

  /* A grid item refuses to shrink below its content, so without this one wide child widens the
     page instead of scrolling inside itself. */
  > * {
    min-width: 0;
  }
`

/**
 * The class `Stack` applies, for an element another component renders and only takes a
 * `className` for. Render a `Stack` wherever you own the element.
 */
export const stackClassName = (gap: Gap = "md"): string => cx(stackCss, gapCss[gap])

/**
 * Children in a column with one gap between them.
 *
 * Children stretch to the column's width; for a wrapping line of items use `Row`.
 */
export const Stack: React.FC<StackProps> = ({ gap = "md", as = "div", className, ...rest }) =>
  React.createElement(as, { ...rest, className: cx(stackClassName(gap), className) })
