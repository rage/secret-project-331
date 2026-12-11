import { css } from "@emotion/css"

/** Heading of a section of the graded view: test results, model solution. */
export const sectionHeadingCss = css`
  margin: 0 0 var(--space-3);
  font-size: var(--font-size-3);
  font-weight: 600;
  color: var(--color-gray-700);
`

/** Space between the graded view's sections. */
export const sectionCss = css`
  margin-top: var(--space-5);
`

/**
 * A text link. The shared `Link` needs next/link, which this service does not have, so links are
 * plain anchors in its look.
 */
export const linkCss = css`
  color: var(--link-fg);
  text-underline-offset: 0.15em;
  overflow-wrap: anywhere;

  &:hover {
    color: var(--link-fg-hover);
  }

  &:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring-color);
    outline-offset: var(--focus-ring-offset);
  }
`
