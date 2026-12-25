import { css } from "@emotion/css"

/** Drops the browser's own frame around a `<fieldset>`. */
export const optionGroupCss = css`
  margin: 0;
  padding: 0;
  border: 0;
`

/**
 * A rendered `<legend>` sits outside its fieldset's formatting context, so the grid `gap` never
 * lands under it and the options end up flush against the label. The UA's 2px inline padding
 * would also push it off the options' left edge.
 *
 * It captions a block of rows rather than labelling one control, so it gets more room beneath it
 * than a field label does.
 */
export const optionGroupLegendCss = css`
  padding: 0;
  margin-bottom: var(--space-3);
`

/** The clearance that a message below the options needs, so it does not read as part of the last one. */
export const optionGroupMessagesCss = css`
  margin-top: var(--space-3-5);
`
