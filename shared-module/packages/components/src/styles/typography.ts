import { css } from "@emotion/css"

/** The page's one h1. */
export const pageTitleCss = css`
  margin: 0;
  overflow-wrap: anywhere;
  color: var(--text-default);
  font-size: var(--type-page-title-size);
  font-weight: var(--type-page-title-weight);
  line-height: var(--type-page-title-line-height);
`

/** A section's heading, normally an h2. `Section` applies it. */
export const sectionHeadingCss = css`
  margin: 0;
  color: var(--text-default);
  font-size: var(--type-section-heading-size);
  font-weight: var(--type-section-heading-weight);
  line-height: var(--type-section-heading-line-height);
`

/** A card's title. `Card` applies it. */
export const cardTitleCss = css`
  margin: 0;
  overflow-wrap: anywhere;
  color: var(--text-default);
  font-size: var(--type-card-title-size);
  font-weight: var(--type-card-title-weight);
  line-height: var(--type-card-title-line-height);
`

/** A heading below a section heading or card title: body-sized, set apart by weight. */
export const subheadingCss = css`
  margin: 0;
  overflow-wrap: anywhere;
  color: var(--text-default);
  font-size: var(--type-subheading-size);
  font-weight: var(--type-subheading-weight);
  line-height: var(--type-subheading-line-height);
`

/** The term that names a value: a `dt`, a column header, a field's read-only caption. */
export const labelCss = css`
  margin: 0;
  color: var(--text-muted);
  font-size: var(--type-label-size);
  font-weight: var(--type-label-weight);
`

/** Running text. */
export const bodyCss = css`
  margin: 0;
  color: var(--text-default);
  font-size: var(--type-body-size);
  font-weight: var(--type-body-weight);
`

/** Secondary text, the only tier below body: a note, a caption, a second line in a cell. */
export const metaCss = css`
  margin: 0;
  color: var(--text-muted);
  font-size: var(--type-meta-size);
`

/** Caps the line length of running text on a wide page. */
export const proseCss = css`
  max-width: 42rem;
`

/**
 * For text the page does not control and that can hold one run longer than its box: a name, a
 * title, a server message. The run wraps instead of widening its table or row.
 */
export const breakAnywhereCss = css`
  overflow-wrap: anywhere;
`

/**
 * A code-like value that people read rather than run (an identifier, an error code), in the body
 * font. Real code stays monospace.
 */
export const codeValueCss = css`
  font-family: var(--font-sans);
  font-feature-settings: normal;
  overflow-wrap: anywhere;
`
