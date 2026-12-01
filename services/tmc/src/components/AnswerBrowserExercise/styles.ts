import { css } from "@emotion/css"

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

/** Program output and other text where spacing must survive. */
export const monospaceBlockCss = css`
  margin: 0;
  white-space: pre-wrap;
  overflow-wrap: break-word;
  font-family: var(--font-mono);
  font-size: var(--font-size-1);
  color: var(--color-gray-700);
`

export const visuallyHiddenCss = css`
  position: absolute;
  width: 1px;
  height: 1px;
  padding: 0;
  margin: -1px;
  overflow: hidden;
  clip: rect(0, 0, 0, 0);
  white-space: nowrap;
  border: 0;
`
