"use client"

import { css, cx } from "@emotion/css"
import React from "react"

export interface DividedListProps extends React.HTMLAttributes<
  HTMLUListElement | HTMLOListElement
> {
  /** `ol` when the order carries meaning. Defaults to `ul`. */
  as?: "ul" | "ol"
  /** The rows, each an `li`. */
  children: React.ReactNode
}

const listCss = css`
  display: grid;
  margin: 0;
  padding: 0;
  list-style: none;

  > li {
    min-width: 0;
    padding-block: var(--space-3);
    border-top: 1px solid var(--border-divider);
  }

  > li:first-of-type {
    padding-top: 0;
    border-top: none;
  }
`

/** A list whose rows are separated by rules instead of boxes. */
export const DividedList: React.FC<DividedListProps> = ({ as = "ul", className, ...rest }) =>
  React.createElement(as, { ...rest, className: cx(listCss, className) })
