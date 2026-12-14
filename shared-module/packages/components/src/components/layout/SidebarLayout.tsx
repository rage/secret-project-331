"use client"

import { css, cx } from "@emotion/css"
import React from "react"

import { atLeast } from "../../styles/breakpoints"

export interface SidebarLayoutProps {
  /** The side column. It comes first in the DOM, so a page whose h1 is here keeps its outline. */
  side: React.ReactNode
  /**
   * Names the side column and makes it a complementary landmark. Leave unset when the column
   * holds only a landmark of its own, such as a `nav`.
   */
  sideLabel?: string
  /**
   * Keeps the side column in view while the content scrolls, on screens wide enough for two
   * columns. `--sidebar-layout-sticky-top` sets how far below the viewport's top it rests.
   */
  isSideSticky?: boolean
  /** The main content. */
  children: React.ReactNode
  className?: string
}

const rootCss = css`
  display: grid;
  gap: var(--space-4-5);
  width: 100%;
  max-width: var(--layout-page-max-width);
  margin-inline: auto;

  > * {
    min-width: 0;
  }

  ${atLeast("lg")} {
    grid-template-columns: var(--layout-side-column-width) minmax(0, 1fr);
    gap: var(--layout-column-gap);
    align-items: start;
  }
`

const stickySideCss = css`
  ${atLeast("lg")} {
    position: sticky;
    top: var(--sidebar-layout-sticky-top, var(--space-4-5));
  }
`

/**
 * A page frame with a fixed-width side column beside the content. Below the `lg` breakpoint the
 * side column stacks above the content.
 *
 * Sets no page padding and renders no `main`; both belong to the app shell around it.
 */
export const SidebarLayout: React.FC<SidebarLayoutProps> = ({
  side,
  sideLabel,
  isSideSticky = false,
  children,
  className,
}) => {
  const sideClassName = isSideSticky ? stickySideCss : undefined
  return (
    <div className={cx(rootCss, className)}>
      {sideLabel ? (
        <aside aria-label={sideLabel} className={sideClassName}>
          {side}
        </aside>
      ) : (
        <div className={sideClassName}>{side}</div>
      )}
      <div>{children}</div>
    </div>
  )
}
