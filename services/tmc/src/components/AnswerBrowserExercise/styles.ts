import { css, cx } from "@emotion/css"

/** A bordered region of the exercise: the editor and the output panel. */
export const regionCss = css`
  border: 1px solid var(--color-clear-400);
  border-radius: var(--radius-2);
  background: var(--color-clear-50);
  overflow: hidden;
`

export const hintCss = css`
  margin: var(--space-2) 0 0;
  font-size: var(--font-size-0);
  color: var(--color-gray-500);
`

/** A sentence that explains the state next to it, such as why a button is unavailable. */
export const stateHintCss = css`
  margin: var(--space-2) 0 0;
  font-size: var(--font-size-1);
  color: var(--color-gray-600);
`

/** Prose whose line breaks must survive, such as a test's message. */
export const preWrapTextCss = css`
  margin: 0;
  white-space: pre-wrap;
  overflow-wrap: break-word;
  font-size: var(--font-size-1);
  color: var(--color-gray-700);
`

/** Program output and other text where spacing must survive. */
export const monospaceBlockCss = cx(
  preWrapTextCss,
  css`
    font-family: var(--font-mono);
  `,
)

/** A paragraph inside an Infobox that has more than one. */
export const infoboxParagraphCss = css`
  margin: 0;

  & + & {
    margin-top: var(--space-2);
  }
`

/** Lets a Button with a long label wrap at phone width instead of overflowing. */
export const wrappingButtonCss = css`
  max-width: 100%;
  height: auto;
  min-height: var(--control-height-md);
  padding-block: var(--space-2);
  white-space: normal;
  line-height: 1.3;
  text-align: start;
`
