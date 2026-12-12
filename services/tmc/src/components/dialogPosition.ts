import { css } from "@emotion/css"

const DIALOG_MIN_TOP_PX = 16

/**
 * Where a dialog opened from `anchor` starts: level with it, but high enough for `dialogHeightPx`
 * to fit above the iframe's bottom.
 */
export function dialogTopPx(anchor: HTMLElement | null, dialogHeightPx: number): number {
  const anchorTopPx = anchor?.getBoundingClientRect().top ?? 0
  return Math.max(DIALOG_MIN_TOP_PX, Math.min(anchorTopPx, window.innerHeight - dialogHeightPx))
}

/**
 * The iframe is as tall as its content, so a centered dialog would open far from the button that
 * opened it in a long answer. This places it at `topPx` from `dialogTopPx` instead.
 */
export const dialogAtTopCss = (topPx: number) => css`
  align-self: flex-start;
  margin-top: ${topPx}px;
  max-height: calc(100vh - ${topPx}px - ${DIALOG_MIN_TOP_PX}px);
  overflow-y: auto;
`
