import { css, cx } from "@emotion/css"

import type { LegendTone } from "../Legend"

function swatchOf(fill: string, border: string): string {
  return css`
    background: var(${fill});
    box-shadow: inset 0 0 0 1px var(${border});

    @media (forced-colors: active) {
      box-shadow: none;
    }
  `
}

/**
 * A swatch's fill and ring per `LegendTone`. Forced colors repeat what `Meter` draws there, so
 * the key still matches the bar.
 */
export const toneSwatchCss: Record<LegendTone, string> = {
  progress: cx(
    swatchOf("--tone-progress-fill", "--tone-progress-border"),
    css`
      @media (forced-colors: active) {
        background: Highlight;
      }
    `,
  ),
  missing: cx(
    swatchOf("--tone-missing-fill", "--tone-missing-border"),
    css`
      @media (forced-colors: active) {
        background: Canvas;
        border-style: dashed;
      }
    `,
  ),
  success: swatchOf("--tone-success-fill", "--tone-success-border"),
  warning: swatchOf("--tone-warning-fill", "--tone-warning-border"),
  danger: swatchOf("--tone-danger-fill", "--tone-danger-border"),
  neutral: swatchOf("--tone-neutral-fill", "--tone-neutral-border"),
  info: swatchOf("--tone-info-fill", "--tone-info-border"),
  muted: swatchOf("--tone-muted-fill", "--tone-muted-border"),
  track: cx(
    swatchOf("--meter-track", "--border-indicator"),
    css`
      @media (forced-colors: active) {
        background: Canvas;
      }
    `,
  ),
  trackTinted: cx(
    swatchOf("--tone-progress-track", "--border-indicator"),
    css`
      @media (forced-colors: active) {
        background: Canvas;
      }
    `,
  ),
  disabled: cx(
    swatchOf("--tone-muted-border", "--tone-muted-border"),
    css`
      @media (forced-colors: active) {
        background: GrayText;
      }
    `,
  ),
}

/** A swatch in a CSS color that is not a tone, ringed so a pale one still shows. */
export function colorSwatchCss(color: string): string {
  return css`
    background: ${color};
    box-shadow: inset 0 0 0 1px var(--border-indicator);

    @media (forced-colors: active) {
      box-shadow: none;
    }
  `
}
