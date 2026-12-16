import { expect, type Locator, type Page } from "@playwright/test"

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

/**
 * `row`, a row of the virtualized `Table` `table`, once scrolling down has rendered it. Such a
 * table renders only the rows near the viewport, so a row further down is not in the DOM until
 * scrolled to. Leaves the scroll alone when the row is already rendered; fails at the table's end.
 */
export async function scrollToTableRow(table: Locator, row: Locator): Promise<Locator> {
  await expect(table).toBeVisible()
  let lastRowIndex: string | null = null
  for (;;) {
    if ((await row.count()) > 0) {
      return row
    }
    const lastRow = table.getByRole("row").last()
    const rowIndex = await lastRow.getAttribute("aria-rowindex")
    if (rowIndex === lastRowIndex) {
      throw new Error(`Scrolled to the end of the table without finding ${row}`)
    }
    lastRowIndex = rowIndex
    await lastRow.evaluate(
      (element) =>
        new Promise<void>((resolve) => {
          element.scrollIntoView({ block: "start", behavior: "instant" })
          // The table renders the rows a scroll brings near on the frames after it.
          requestAnimationFrame(() => requestAnimationFrame(() => resolve()))
        }),
    )
  }
}
