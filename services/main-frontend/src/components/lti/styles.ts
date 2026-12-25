import { css } from "@emotion/css"

export const stackCss = css`
  display: grid;
  gap: var(--space-4);
`

/** A list whose rows are not marked. */
export const plainListCss = css`
  margin: 0;
  padding: 0;
  list-style: none;
`

/** Grid items stretch by default, which would run a button the full width. */
export const startCss = css`
  justify-self: start;
`

export const rowCss = css`
  display: flex;
  flex-wrap: wrap;
  gap: var(--space-4);
  align-items: center;
`
