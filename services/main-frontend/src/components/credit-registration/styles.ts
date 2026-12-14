import { css } from "@emotion/css"

import { monospaceFont } from "@/shared-module/common/styles"

/** For a `RouteTabList` in a `Stack`, whose gap replaces the list's own bottom margin. */
export const flushTabListCss = css`
  margin-bottom: 0;
`

/** A row of form controls. `Row` is for badges and buttons. */
export const controlsCss = css`
  display: flex;
  flex-wrap: wrap;
  gap: var(--space-4);
  align-items: start;
`

/** One field in a `controlsCss` row. */
export const controlCss = css`
  /* A field root fills its line, so without a basis each control claims a whole row of the
     toolbar; growing keeps a control from stopping short of the field above it. */
  flex: 1 1 18rem;
  min-width: 12rem;
  max-width: 24rem;

  /* One or two controls to a row down here, where the cap would only leave that ragged gap. */
  @media (max-width: 40rem) {
    max-width: none;
  }
`

/**
 * A button beside a field in a `controlsCss` row, centred on the 56px floating-label input rather
 * than on the whole field, whose message can extend below it.
 */
export const fieldActionCss = css`
  margin-top: calc((56px - var(--control-height-md)) / 2);
`

/** A `Tooltip` trigger in a line of text: its 32px button would otherwise push the line's text down. */
export const inlineTooltipTriggerCss = css`
  margin-block: calc(var(--space-3) * -1);
`

/**
 * A checkbox in a `controlsCss` row. `controlsCss` aligns items to `start`, but a floating-label
 * field is much taller than an inline checkbox, so the checkbox needs centering on its own.
 */
export const toolbarCheckboxCss = css`
  align-self: center;
`

/** Pushed to the far end of a `Row`, for an action that does not move the row forward. */
export const apartCss = css`
  margin-left: auto;
`

/** `Stack.className` for a dialog form whose controls keep their own width instead of stretching. */
export const dialogFormStartCss = css`
  justify-items: start;
`

/**
 * Action bar for a table with selectable rows. Belongs above the table, with the controls that
 * filter it: a bar under the table can only stick as far as its container reaches below it, which
 * on a long table is a row of pagination, so the actions scroll away with the last row.
 */
export const toolbarCss = css`
  position: sticky;
  top: 0;
  z-index: 1;
  padding: var(--space-3) 0;
  border-bottom: 1px solid var(--color-clear-300);
  background: var(--color-clear-50);
`

/** "Nothing here yet"; `metaCss` annotates content that does exist. */
export const emptyStateCss = css`
  margin: 0;
  padding: var(--space-4) 0;
  color: var(--color-gray-500);
  font-size: var(--font-size-2);
`

/** The steps a reader has to take, numbered. */
export const stepsCss = css`
  display: grid;
  gap: var(--space-2);
  margin: 0;
  padding-left: var(--space-5);
`

/** Wraps a status badge that navigates or opens a dialog; the badge keeps its own shape. */
export const statusTriggerCss = css`
  display: inline-flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-2);
  padding: 0;
  border: none;
  background: none;
  color: inherit;
  font: inherit;
  text-align: left;
  text-decoration: none;
  cursor: pointer;

  &:hover span {
    text-decoration: underline;
  }

  &:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring-color);
    outline-offset: var(--focus-ring-offset);
  }
`

/** The arrow and the state a change led to, under the state it left. */
export const stateChangeToCss = css`
  display: flex;
  align-items: center;
  gap: var(--space-2);
`

/** A claimed student number shown as a page's hero value. */
export const studentNumberCss = css`
  font-size: var(--font-size-4);
  font-weight: 600;
  color: var(--color-gray-700);
  font-variant-numeric: tabular-nums;
`

/** A stored request or response body in a `<pre>`: JSON, so it stays monospace. */
export const payloadCss = css`
  font-family: ${monospaceFont};
  font-variant-numeric: tabular-nums;
  overflow-wrap: anywhere;
  margin: 0;
  padding: var(--space-3);
  max-height: 20rem;
  overflow: auto;
  border: 1px solid var(--color-clear-300);
  border-radius: var(--surface-radius);
  background: var(--color-gray-50);
  font-size: var(--font-size-1);
  white-space: pre-wrap;
`
