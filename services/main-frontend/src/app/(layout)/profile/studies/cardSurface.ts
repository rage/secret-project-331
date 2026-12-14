import { css } from "@emotion/css"

/** `Card.headerClassName` for a completed course: it says so in the band, not only in small print. */
export const completedCardHeaderCss = css`
  border-bottom-color: var(--color-green-200);
  background: var(--color-green-100);
`

/**
 * `DividedList.className` for rows under a card's title band. The gap between two rows has to beat
 * the gaps inside one, or a card of three rows reads as nine lines of equal weight.
 */
export const cardListCss = css`
  > li {
    padding-block: var(--space-3-5);
  }

  > li:last-of-type {
    padding-bottom: 0;
  }
`
