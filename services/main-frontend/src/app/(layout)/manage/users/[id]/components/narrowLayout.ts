import { css } from "@emotion/css"

/** Below this a course card lays its module completions out as records instead of a table. */
export const NARROW = "@media (max-width: 40rem)"

/**
 * Turns a `row` DescriptionList into a label column beside a value column on a narrow screen.
 * Every list on the card shares the label width, so the course facts line up with the module
 * records under them.
 */
export const narrowFieldListCss = css`
  ${NARROW} {
    display: grid;
    grid-template-columns: 8.5rem minmax(0, 1fr);
    gap: var(--space-2) var(--space-3-5);

    & > div {
      display: contents;
    }
  }
`
