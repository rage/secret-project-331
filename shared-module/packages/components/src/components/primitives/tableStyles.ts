import { css } from "@emotion/css"

/**
 * Width of the checkbox and expand-toggle columns. Fixed so `stickyFirstColumn` can offset the
 * pinned data column by a known amount instead of measuring.
 */
export const CONTROL_COLUMN_WIDTH = "2.5rem"

export const frameCss = css`
  position: relative;
  max-width: 100%;
  min-width: 0;
`

export const scrollCss = css`
  overflow-x: auto;
`

export const tableCss = css`
  width: 100%;
  border-collapse: collapse;
  color: var(--table-fg);
  font-size: var(--table-font-size);
`

export const tableFixedCss = css`
  table-layout: fixed;
`

export const captionCss = css`
  text-align: start;
  padding-bottom: var(--space-3);
  color: var(--table-caption-fg);
  font-size: var(--table-header-font-size);
`

export const cellCss = css`
  text-align: start;
  padding: var(--table-cell-padding-y) var(--table-cell-padding-x);
  border-bottom: 1px solid var(--table-rule);
  vertical-align: top;

  &:focus-visible {
    outline: var(--focus-ring-width) solid var(--table-focus-ring);
    outline-offset: calc(var(--focus-ring-width) * -1);
  }
`

export const headerCellCss = css`
  color: var(--table-header-fg);
  font-size: var(--table-header-font-size);
  font-weight: 600;
  white-space: nowrap;
  vertical-align: bottom;
`

/** The upper row of a two-level header: a label centered over the columns it spans. */
export const groupColumnHeaderCss = css`
  padding-bottom: 0;
  border-bottom: 0;
  text-align: center;
`

export const sortableHeaderCss = css`
  cursor: pointer;

  &:hover {
    color: var(--table-header-fg-hover);
  }
`

export const bodyCellCss = css`
  /* Unlike "anywhere", leaves min-content alone, so auto layout never squeezes a short cell
     (a link, a date) into mid-word breaks. */
  overflow-wrap: break-word;
`

/** For columns of ids and emails: lets auto layout shrink the column below the token's width. */
export const breakAnywhereCss = css`
  overflow-wrap: anywhere;
`

export const nowrapCss = css`
  white-space: nowrap;
`

export const wrapCss = css`
  white-space: normal;
`

export const emptyStateCellCss = css`
  color: var(--table-empty-fg);
`

export const growFixedCss = css`
  width: auto;
`

export const alignCss = {
  start: css`
    text-align: start;
  `,
  center: css`
    text-align: center;
  `,
  /* Tabular figures only here: in Inter they also widen hyphens, which spaces out names, emails
     and dates in text columns. */
  end: css`
    text-align: end;
    font-variant-numeric: tabular-nums;
  `,
} as const

export const rowHoverCss = css`
  & tbody tr[data-table-row="data"]:hover > * {
    background: var(--table-row-hover-surface);
  }
`

export const selectedRowCss = css`
  & > * {
    background: var(--table-row-selected-surface);
  }
`

export const rowFocusCss = css`
  &:focus-visible {
    outline: var(--focus-ring-width) solid var(--table-focus-ring);
    outline-offset: calc(var(--focus-ring-width) * -1);
  }
`

export const pressableRowCss = css`
  cursor: pointer;
`

export const overflowMaskCss = css`
  position: absolute;
  top: 0;
  bottom: 0;
  width: var(--space-5);
  opacity: 0;
  pointer-events: none;
  transition: opacity 0.15s ease;

  @media (prefers-reduced-motion: reduce) {
    transition: none;
  }
`

export const overflowMaskStartCss = css`
  left: 0;
  background: linear-gradient(to right, var(--table-fade-color), transparent);
`

export const overflowMaskEndCss = css`
  right: 0;
  background: linear-gradient(to left, var(--table-fade-color), transparent);
`

export const overflowMaskVisibleCss = css`
  opacity: 1;
`

// Rows are transparent, so a pinned cell needs its own ground to hide what slides under it.
export const stickyCellCss = css`
  position: sticky;
  z-index: 1;
  background: var(--table-sticky-surface);
`

/** Edge shadow for a pinned cell; only earns its place once something has scrolled under it. */
export const stickyCellScrolledCss = css`
  box-shadow: 6px 0 6px -6px var(--table-sticky-shadow-color);
`

export function stickyOffsetCss(offset: string): string {
  return css`
    left: ${offset};
  `
}

export const controlCellCss = css`
  /* An auto table layout treats a width as a preference and shrinks the column to its content
     when the row is tight, which slides the pinned column off its sticky offset and over the
     neighboring column. A min-width is the floor that offset needs. */
  width: ${CONTROL_COLUMN_WIDTH};
  min-width: ${CONTROL_COLUMN_WIDTH};
  padding-right: 0;
  vertical-align: middle;
`

export const controlColumnWidthCss = css`
  width: ${CONTROL_COLUMN_WIDTH};
`

export const checkboxShellCss = css`
  position: relative;
  display: inline-flex;
  vertical-align: middle;
  cursor: pointer;

  &[data-disabled="true"] {
    cursor: not-allowed;
  }

  & input:focus-visible + span {
    outline: var(--focus-ring-width) solid var(--table-focus-ring);
    outline-offset: var(--focus-ring-offset);
  }
`

export const sortIndicatorCss = css`
  display: inline-block;
  width: 8px;
  height: 6px;
  margin-inline-start: var(--space-2);
  flex: none;
  vertical-align: middle;
  background: currentColor;
  clip-path: polygon(50% 0%, 0% 100%, 100% 100%);
  opacity: 0.3;
  transition:
    transform 0.15s ease,
    opacity 0.15s ease;

  &[data-direction="ascending"] {
    opacity: 1;
  }

  &[data-direction="descending"] {
    opacity: 1;
    transform: rotate(180deg);
  }

  @media (prefers-reduced-motion: reduce) {
    transition: none;
  }
`

export const iconButtonCss = css`
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: var(--space-4-5);
  height: var(--space-4-5);
  padding: 0;
  border: 0;
  border-radius: var(--radius-1);
  background: none;
  color: var(--table-control-fg);
  cursor: pointer;

  &:focus-visible {
    outline: var(--focus-ring-width) solid var(--table-focus-ring);
    outline-offset: 0;
  }

  &:hover {
    background: var(--table-control-surface-hover);
    color: var(--table-control-fg-hover);
  }
`

export const expandIconCss = css`
  display: inline-flex;
  transition: transform 0.15s ease;

  &[data-expanded="true"] {
    transform: rotate(90deg);
  }

  @media (prefers-reduced-motion: reduce) {
    transition: none;
  }
`

export const detailCellCss = css`
  padding: var(--space-3) var(--table-cell-padding-x);
  border-bottom: 1px solid var(--table-rule);
  background: var(--table-detail-surface);
`

/** Starts a detail row's content at the first data column, past `columns` control columns. */
export function detailCellInsetCss(columns: number) {
  return css`
    padding-inline-start: calc(${CONTROL_COLUMN_WIDTH} * ${columns} + var(--table-cell-padding-x));
  `
}

/** A row group's heading row: spans the table and introduces the rows under it. */
export const groupHeaderCellCss = css`
  padding: var(--space-4) var(--table-cell-padding-x) var(--space-2);
  border-bottom: 1px solid var(--table-rule);
  color: var(--table-group-fg);
  font-weight: 600;
  text-align: start;
`

/** Stands in for a collapsed group: one line that says what is hidden and opens it. */
export const groupStubCellCss = css`
  padding: 0;
  border-bottom: 1px solid var(--table-rule);
`

export const groupStubButtonCss = css`
  display: flex;
  align-items: center;
  gap: var(--space-3);
  width: 100%;
  min-height: var(--space-5);
  padding: var(--table-cell-padding-y) var(--table-cell-padding-x);
  border: 0;
  background: none;
  color: var(--table-stub-fg);
  font: inherit;
  text-align: start;
  cursor: pointer;

  &:hover {
    background: var(--table-row-hover-surface);
  }

  &:focus-visible {
    outline: var(--focus-ring-width) solid var(--table-focus-ring);
    outline-offset: calc(var(--focus-ring-width) * -1);
  }
`

export const groupStubActionCss = css`
  color: var(--table-stub-action-fg);
`

export const footerCellCss = css`
  border-top: 1px solid var(--table-footer-rule);
  border-bottom: 0;
  font-weight: 600;
`

/** Lines a status icon up with the first line of the cell's text, whatever the cell wraps to. */
export const statusCellContentCss = css`
  display: flex;
  align-items: flex-start;
  gap: var(--space-3);
`

export const statusIconSlotCss = css`
  display: inline-flex;
  flex: none;
  align-items: center;
  width: 16px;
  height: 1lh;
  color: var(--table-status-icon-fg);
`

/** Hidden until the table stacks, where it becomes the row's label for that cell. */
export const stackLabelCss = css`
  display: none;
`

/** Hidden until the table stacks, where the toggle loses the column header that named it. */
export const expandLabelCss = css`
  display: none;
`

/** Width below which a table stacks; the wrapper and the cards it draws must agree on it. */
const STACK_BELOW_PX = 640

/** Neutral until the table stacks, so the wrapper does not change a wide table's layout. */
export const stackValueCss = css`
  display: contents;
`

export const paginationCss = css`
  margin-top: var(--space-3);
`

/**
 * Below `STACK_BELOW_PX` each row reads as a labeled list instead of scrolling sideways. Done in
 * CSS rather than at a JS breakpoint so a server-rendered page does not flip layouts after
 * hydration; the grid's explicit ARIA roles survive the `display: block` that would otherwise
 * strip a table's implicit ones.
 */
export const stackCss = css`
  @media (max-width: ${STACK_BELOW_PX - 0.02}px) {
    & table {
      display: block;
      width: 100%;
    }

    & colgroup {
      display: none;
    }

    & tbody,
    & tfoot {
      display: block;
    }

    & tr {
      display: block;
      padding: var(--space-3);
      border: 1px solid var(--table-stack-border);
      border-radius: var(--surface-radius);
    }

    & tr + tr,
    & tbody + tfoot tr {
      margin-top: var(--space-3);
    }

    & th,
    & td {
      position: static;
      box-shadow: none;
    }

    /* Blocks rather than table parts: table layout sizes a header row from its columns and
       ignores the 1px clip, which pushed the header cells right off the viewport. */
    & thead {
      position: absolute;
      display: block;
      width: 1px;
      height: 1px;
      margin: -1px;
      padding: 0;
      overflow: hidden;
      clip-path: inset(50%);
      white-space: nowrap;
      border: 0;
    }

    & thead tr {
      display: block;
    }

    & thead th,
    & thead td {
      display: block;
      width: 1px;
      padding: 0;
      overflow: hidden;
    }

    & td:not([data-table-control="true"], [data-table-full-width="true"]) {
      display: flex;
      flex-wrap: wrap;
      gap: var(--space-1) var(--space-3);
      align-items: baseline;
      min-width: 0;
      padding: var(--space-2) 0;
      border: 0;
      white-space: normal;
    }

    & td[data-table-control="true"] {
      display: inline-flex;
      width: auto;
      padding: 0 var(--space-3) var(--space-2) 0;
      border-bottom: 0;
    }

    & [data-table-expand="true"] {
      width: auto;
      gap: var(--space-2);
      padding: 0 var(--space-2);
    }

    & [data-table-expand-label="true"] {
      display: inline;
    }

    & td[data-table-full-width="true"] {
      display: block;
      border-bottom: 0;
    }

    & tr[data-table-row="detail"] {
      margin-top: 0;
      border-top: 0;
      border-top-left-radius: 0;
      border-top-right-radius: 0;
    }

    & tr[data-table-row="group"] {
      padding: var(--space-3) 0 0;
      border: 0;
    }

    & tr[data-table-row="spacer"] {
      margin-top: 0;
      padding: 0;
      border: 0;
    }

    & tr[data-table-row="spacer"] > td {
      display: block;
      padding: 0;
      border: 0;
    }

    & td[data-table-full-width="true"][data-table-cell="group"] {
      padding: 0;
    }

    & [data-table-stack-label="true"] {
      display: block;
      flex: 0 0 40%;
      color: var(--table-header-fg);
      font-size: var(--table-header-font-size);
      font-weight: 600;
      /* A numeric column's end alignment lands on the label too, sending it to the opposite
         edge from the labels beside it. */
      text-align: start;
      overflow-wrap: anywhere;
    }

    /* Keeping the flex default min-width wraps a value too wide to sit beside its label — a
       status pill, a badge and an arrow — onto a line of its own instead of past the card's
       edge; breaking anywhere stops ordinary text doing that for want of a break point. */
    & [data-table-stack-value="true"] {
      display: block;
      flex: 1 1 0;
      overflow-wrap: anywhere;
    }
  }
`
