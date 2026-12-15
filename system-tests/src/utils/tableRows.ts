import type { Locator, Page } from "@playwright/test"

/**
 * A cell named `name` in a plain table or in the shared `Table`'s grid, whose cells are
 * `gridcell`s and whose row-header column is `rowheader`s.
 */
export function tableCell(
  scope: Page | Locator,
  name: string | RegExp,
  options: { exact?: boolean } = {},
): Locator {
  return scope
    .getByRole("gridcell", { name, ...options })
    .or(scope.getByRole("rowheader", { name, ...options }))
    .or(scope.getByRole("cell", { name, ...options }))
}

/** Every cell under `scope` in document order, whichever cell role each one has. */
export function tableCells(scope: Page | Locator): Locator {
  return scope.getByRole("gridcell").or(scope.getByRole("rowheader")).or(scope.getByRole("cell"))
}

/**
 * The table row with a cell whose text is exactly `cellText`, in any table under `scope`.
 *
 * Matches the cell alone: a row's accessible name also carries every other cell and action button,
 * which change with unrelated UI work. Pick a `cellText` unique to one row (an email, a title).
 */
export function tableRowByCell(scope: Page | Locator, cellText: string): Locator {
  // `has` is resolved from the row, so the inner locator must not repeat `scope`'s own chain.
  const page = "page" in scope ? scope.page() : scope
  return scope.getByRole("row").filter({ has: tableCell(page, cellText, { exact: true }) })
}
