import { css, cx } from "@emotion/css"

import { proseCss } from "@/shared-module/components"

import { controlsCss, sectionCss } from "../styles"

/** Where a table's radio column starts: the cell's own inline padding. */
export const CONTROL_COLUMN_INSET = "var(--table-cell-padding-x)"

/** A field with its buttons beside it, wrapping under it on a narrow row. */
export const fieldWithActionsCss = cx(
  controlsCss,
  css`
    gap: var(--space-3) var(--space-4);
  `,
)

/** Body text and fields that would otherwise run the dialog's full width. */
export const lookIntoProseCss = cx(sectionCss, proseCss)

/** A step's sections, one under another. */
export const lookIntoStepCss = css`
  display: grid;

  > * {
    min-width: 0;
  }
`

/** The detail under a picked table row: the comparison and what to do about it. */
export const pickedDetailCss = css`
  display: grid;
  gap: var(--space-4);
  padding: var(--space-2) 0;
`
