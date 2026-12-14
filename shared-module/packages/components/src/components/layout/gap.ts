import { css } from "@emotion/css"

/** Named steps of the spacing scale: 0, 4, 8, 16, 24, 32 and 40 px. */
export type Gap = "none" | "xs" | "sm" | "md" | "lg" | "xl" | "2xl"

export const gapCss: Record<Gap, string> = {
  none: css`
    gap: 0;
  `,
  xs: css`
    gap: var(--space-2);
  `,
  sm: css`
    gap: var(--space-3);
  `,
  md: css`
    gap: var(--space-4);
  `,
  lg: css`
    gap: var(--space-4-5);
  `,
  xl: css`
    gap: var(--space-5);
  `,
  "2xl": css`
    gap: var(--space-6);
  `,
}
