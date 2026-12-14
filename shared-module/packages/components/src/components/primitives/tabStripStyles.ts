import { css, cx } from "@emotion/css"

import { atLeast, below } from "../../styles/breakpoints"

export type TabStripOrientation = "horizontal" | "vertical"

export interface TabStripStyleOptions {
  orientation?: TabStripOrientation
  /** Fills the container instead of ending at the last tab. A vertical strip always fills. */
  isFullWidth?: boolean
  /** On phones, wraps onto more rows instead of scrolling sideways. */
  shouldWrapOnPhone?: boolean
}

const stripCss = css`
  display: flex;
  flex-flow: row wrap;
  box-sizing: border-box;
  width: fit-content;
  max-width: 100%;
  margin: 0;
  padding: var(--space-2);
  gap: var(--space-2);
  list-style: none;
  background: var(--color-gray-75);
  border: 1px solid var(--color-gray-100);
  border-radius: var(--radius-3);

  /* Without this a nowrap label cannot shrink and widens the strip past its container. */
  & > * {
    flex: 0 1 auto;
    min-width: 0;
  }
`

const stripFullWidthCss = css`
  width: 100%;
`

const stripScrollOnPhoneCss = css`
  ${below("sm")} {
    flex-wrap: nowrap;
    overflow-x: auto;
    scrollbar-width: thin;

    && > * {
      flex-shrink: 0;
    }
  }
`

const stripVerticalCss = css`
  flex-flow: column nowrap;
  width: 100%;
`

/**
 * The trough a row or column of `tabPillCss` items sits in. Sized to its tabs unless
 * `isFullWidth`; sets no outer margin.
 */
export function tabStripCss({
  orientation = "horizontal",
  isFullWidth = false,
  shouldWrapOnPhone = false,
}: TabStripStyleOptions = {}): string {
  const isVertical = orientation === "vertical"
  return cx(
    stripCss,
    isFullWidth && stripFullWidthCss,
    !isVertical && !shouldWrapOnPhone && stripScrollOnPhoneCss,
    isVertical && stripVerticalCss,
  )
}

/**
 * One tab in a `tabStripCss` strip. State comes from attributes the element must set itself:
 * `aria-current="page"` or `aria-selected="true"` for the current tab, `aria-disabled="true"`,
 * and `data-hovered` and `data-focus-visible` (from `useHover` and `useFocusRing`).
 */
export const tabPillCss = css`
  display: flex;
  align-items: center;
  justify-content: center;
  gap: var(--space-2);
  box-sizing: border-box;
  min-width: 0;
  overflow: hidden;
  padding: var(--space-3) var(--space-3-5);
  border-radius: var(--radius-2);
  color: var(--text-muted);
  background: transparent;
  font-size: var(--font-size-1);
  font-weight: 500;
  line-height: 1.5;
  white-space: nowrap;
  text-decoration: none;
  cursor: pointer;
  transition:
    background-color var(--duration-fast) var(--ease-standard),
    color var(--duration-fast) var(--ease-standard);

  ${atLeast("sm")} {
    padding: var(--space-3) var(--space-4);
  }

  &[data-hovered] {
    color: var(--text-default);
    background: color-mix(in srgb, var(--color-clear-50) 50%, transparent);
  }

  &[aria-current="page"],
  &[aria-selected="true"] {
    color: var(--color-green-700);
    background: var(--color-clear-50);
    box-shadow: var(--elevation-1);
    font-weight: 600;
  }

  &[aria-disabled="true"] {
    color: var(--color-gray-400);
    background: transparent;
    cursor: not-allowed;
  }

  &[data-focus-visible] {
    outline: var(--focus-ring-width) solid var(--focus-ring-color);
    outline-offset: var(--focus-ring-offset);
  }

  @media (prefers-reduced-motion: reduce) {
    transition: none;
  }

  @media (forced-colors: active) {
    &[aria-current="page"],
    &[aria-selected="true"] {
      border: 1px solid Highlight;
    }
  }
`

/** `tabPillCss` in a vertical strip: the label starts at the leading edge. */
export const tabPillVerticalCss = css`
  justify-content: flex-start;
`
