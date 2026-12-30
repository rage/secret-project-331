import { css } from "@emotion/css"

/** An h3-headed block: its header over the table or list it introduces. */
export const sisuBlockCss = css`
  display: grid;
  gap: var(--space-3);
  min-width: 0;
`

/** A block's h3 with a caption or control beside it. */
export const sisuBlockHeaderCss = css`
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: var(--space-2) var(--space-3);
`

export const sisuHeadingCss = css`
  margin: 0;
  font-size: var(--font-size-2);
  font-weight: 600;
`

/** Secondary text at the surrounding size; `noteCss` is the smaller caption. */
export const secondaryCss = css`
  color: var(--text-secondary);
`
