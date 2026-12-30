"use client"

import { act, screen, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { axe, toHaveNoViolations } from "jest-axe"
import { useState } from "react"
import { createPortal } from "react-dom"

import type { TableColumnDef, TableProps, UseTableRowVirtualizer } from "../src/components/Table"
import { createTableColumnHelper, Table } from "../src/components/Table"
import { domClick, renderUi } from "./testUtils"

expect.extend(toHaveNoViolations)

interface Row {
  id: string
  module: string
  credits: number
  kind: string
}

const rows: Row[] = [
  { id: "a", module: "Part 1", credits: 5, kind: "required" },
  { id: "b", module: "Part 2", credits: 2, kind: "optional" },
  { id: "c", module: "Part 3", credits: 3, kind: "required" },
]

const columnHelper = createTableColumnHelper<Row>()

const columns: TableColumnDef<Row>[] = [
  columnHelper.accessor("module", { header: "Module" }),
  columnHelper.accessor("credits", { header: "Credits", meta: { align: "end" } }),
]

/** A fresh columns array with an uncontrolled input per row, as a parent rebuilding it would pass. */
const noteColumns = (): TableColumnDef<Row>[] => [
  columnHelper.accessor("module", { header: "Module" }),
  columnHelper.display({
    id: "note",
    header: "Note",
    cell: ({ row }) => <input aria-label={`Note for ${row.original.module}`} />,
  }),
]

type RenderTableProps = Partial<Omit<TableProps<Row>, "caption" | "labelledBy" | "showCaption">> & {
  showCaption?: boolean
}

function renderTable(props?: RenderTableProps) {
  return renderUi(
    <Table
      caption="Completions"
      columns={columns}
      rowKey={(row) => row.id}
      rows={rows}
      {...props}
    />,
  )
}

function bodyRowTexts(): string[] {
  const [, body] = screen.getAllByRole("rowgroup")
  return within(body!)
    .getAllByRole("row")
    .map((row) => row.textContent ?? "")
}

const rowGroup = (row: Row) => ({
  key: row.kind,
  label: row.kind === "required" ? "Required" : "Optional",
})

function SelectableTable(props: { initial?: string[]; onChange?: (keys: Set<string>) => void }) {
  const [selectedKeys, setSelectedKeys] = useState<Set<string>>(new Set(props.initial ?? []))
  return (
    <Table
      caption="Completions"
      columns={[
        ...columns,
        columnHelper.display({
          id: "open",
          header: "Open",
          cell: ({ row }) => <button type="button">Open {row.original.module}</button>,
        }),
      ]}
      rowKey={(row) => row.id}
      rows={rows}
      selection={{
        selectedKeys,
        onChange: (keys) => {
          setSelectedKeys(keys)
          props.onChange?.(keys)
        },
        isRowSelectable: (row) => row.id !== "c",
      }}
    />
  )
}

/** Single selection with the picked row's detail open under it, as a step's picker does. */
function PickerTable(props: { initial?: string | null; onChange?: (keys: Set<string>) => void }) {
  const [picked, setPicked] = useState<string | null>(props.initial ?? null)
  return (
    <>
      <Table
        caption="People on the list"
        columns={[
          ...columns,
          columnHelper.display({
            id: "open",
            header: "Open",
            cell: ({ row }) => <a href={`#${row.original.id}`}>Open {row.original.module}</a>,
          }),
        ]}
        rowKey={(row) => row.id}
        rows={rows}
        selection={{
          mode: "single",
          selectedKeys: picked === null ? [] : [picked],
          onChange: (keys) => {
            setPicked([...keys][0] ?? null)
            props.onChange?.(keys)
          },
          isRowSelectable: (row) => row.id !== "c",
        }}
        expandableRow={(row) => `Detail of ${row.module}`}
        expandedRowKeys={picked === null ? [] : [picked]}
      />
      <button type="button" onClick={() => setPicked(null)}>
        None of these
      </button>
    </>
  )
}

describe("Table", () => {
  test.each([null, undefined, "", false])("draws an empty cell as EmptyValue: %p", (empty) => {
    renderTable({
      columns: [
        columnHelper.accessor("module", { header: "Module" }),
        columnHelper.display({ id: "grade", header: "Grade", cell: () => empty }),
      ],
    })
    expect(screen.getAllByRole("gridcell", { name: "None" })).toHaveLength(rows.length)
    expect(screen.getAllByText("—")).toHaveLength(rows.length)
  })

  test("names an empty cell by the column's emptyLabel and keeps a zero", () => {
    renderTable({
      columns: [
        columnHelper.accessor("module", { header: "Module" }),
        columnHelper.display({
          id: "certificate",
          header: "Certificate",
          cell: () => null,
          meta: { emptyLabel: "No certificate" },
        }),
        columnHelper.display({ id: "points", header: "Points", cell: () => 0 }),
      ],
      rows: [rows[0]!],
    })
    expect(screen.getByRole("gridcell", { name: "No certificate" })).toBeInTheDocument()
    expect(screen.getByRole("gridcell", { name: "0" })).toBeInTheDocument()
  })

  describe("naming and structure", () => {
    test("is a grid named by a caption hidden from sight but not from assistive tech", () => {
      const { container } = renderTable()

      expect(screen.getByRole("grid")).toHaveAccessibleName("Completions")
      const caption = container.querySelector("caption")
      expect(caption).toHaveTextContent("Completions")
      expect(getComputedStyle(caption!).position).toBe("absolute")
    })

    test("shows the caption in place when asked", () => {
      const { container } = renderTable({ showCaption: true })

      expect(getComputedStyle(container.querySelector("caption")!).position).not.toBe("absolute")
    })

    test("takes its name from a heading instead of a caption", () => {
      const { container } = renderUi(
        <>
          <h2 id="completions-heading">Completed modules</h2>
          <Table
            columns={columns}
            labelledBy="completions-heading"
            rowKey={(row) => row.id}
            rows={rows}
          />
        </>,
      )

      expect(screen.getByRole("grid")).toHaveAccessibleName("Completed modules")
      expect(container.querySelector("caption")).toBeNull()
    })

    test("keeps header and body rows in thead and tbody, with the first column as row header", () => {
      const { container } = renderTable()

      expect(container.querySelectorAll("thead tr")).toHaveLength(1)
      expect(container.querySelectorAll("tbody tr")).toHaveLength(rows.length)
      expect(screen.getAllByRole("columnheader").map((header) => header.textContent)).toEqual([
        "Module",
        "Credits",
      ])
      expect(screen.getAllByRole("rowheader").map((cell) => cell.textContent)).toEqual([
        "Part 1",
        "Part 2",
        "Part 3",
      ])
      expect(screen.getByRole("gridcell", { name: "5" })).toBeInTheDocument()
    })

    test("aligns a column's header and its cells the same way", () => {
      renderTable()

      expect(
        getComputedStyle(screen.getByRole("columnheader", { name: "Credits" })).textAlign,
      ).toBe("end")
      expect(getComputedStyle(screen.getByRole("gridcell", { name: "5" })).textAlign).toBe("end")
      expect(getComputedStyle(screen.getByRole("rowheader", { name: "Part 1" })).textAlign).toBe(
        "start",
      )
    })

    test("takes className on the frame and scrolls sideways in the container inside it", () => {
      const { container } = renderTable({ className: "extra" })

      expect(container.firstElementChild).toHaveClass("extra")
      const scroller = container.querySelector("table")!.parentElement!
      expect(getComputedStyle(scroller).overflowX).toBe("auto")
    })

    test("puts data-testid on the frame and every row key on its row", () => {
      const { container } = renderTable({ "data-testid": "completions" })

      expect(screen.getByTestId("completions")).toBe(container.firstElementChild)
      expect(container.querySelector('[data-row-key="b"]')).toHaveTextContent("Part 2")
    })
  })

  describe("empty state", () => {
    test("says something instead of showing headers alone when there are no rows", () => {
      renderTable({ rows: [] })

      expect(screen.getByRole("gridcell", { name: "Nothing to show" })).toBeInTheDocument()
    })

    test("fills the body with the caller's empty state across every column", () => {
      renderTable({ rows: [], emptyState: "No completions yet" })

      expect(screen.getByRole("gridcell", { name: "No completions yet" })).toHaveAttribute(
        "colspan",
        "2",
      )
    })

    test("shows headers alone only when the empty state is explicitly nothing", () => {
      const { container } = renderTable({ rows: [], emptyState: null })

      expect(container.querySelectorAll("tbody tr")).toHaveLength(0)
      expect(screen.getAllByRole("columnheader")).toHaveLength(2)
    })
  })

  describe("layout", () => {
    test("lays itself out as an auto table until a column asks for a width", () => {
      const { container } = renderTable()

      expect(getComputedStyle(container.querySelector("table")!).tableLayout).not.toBe("fixed")
      expect(container.querySelector("colgroup")).toBeNull()
    })

    test("switches to a fixed layout and declares the widths when a column asks for one", () => {
      const { container } = renderTable({
        columns: [
          columnHelper.accessor("module", { header: "Module", meta: { grow: true } }),
          columnHelper.accessor("credits", { header: "Credits", meta: { width: 120 } }),
        ],
      })

      expect(getComputedStyle(container.querySelector("table")!).tableLayout).toBe("fixed")
      const cols = container.querySelectorAll("col")
      expect(getComputedStyle(cols[1]!).width).toBe("120px")
    })

    test("splits the slack between growing columns in proportion to their weights", () => {
      const { container } = renderTable({
        columns: [
          columnHelper.accessor("module", { header: "Module", meta: { grow: 2 } }),
          columnHelper.accessor("credits", { header: "Credits", meta: { grow: 1 } }),
        ],
      })

      const cols = container.querySelectorAll("col")
      expect(getComputedStyle(cols[0]!).width).toBe("66.6667%")
      expect(getComputedStyle(cols[1]!).width).toBe("33.3333%")
    })

    test("puts a numeric minWidth on the column's cells in pixels", () => {
      renderTable({
        columns: [
          columnHelper.accessor("module", { header: "Module", meta: { minWidth: 200 } }),
          columnHelper.accessor("credits", { header: "Credits" }),
        ],
      })

      expect(getComputedStyle(screen.getByRole("rowheader", { name: "Part 1" })).minWidth).toBe(
        "200px",
      )
    })

    test("keeps a nowrap column's cells on one line and lets a wrap column's header wrap", () => {
      renderTable({
        columns: [
          columnHelper.accessor("module", { header: "Module", meta: { nowrap: true } }),
          columnHelper.accessor("credits", { header: "Credits", meta: { nowrap: false } }),
        ],
      })

      expect(getComputedStyle(screen.getByRole("rowheader", { name: "Part 1" })).whiteSpace).toBe(
        "nowrap",
      )
      expect(
        getComputedStyle(screen.getByRole("columnheader", { name: "Credits" })).whiteSpace,
      ).toBe("normal")
    })

    test("fades both edges only once there is something to scroll to", () => {
      const { container } = renderTable()

      const masks = container.querySelectorAll(':scope > div > span[aria-hidden="true"]')
      expect(masks).toHaveLength(2)
      for (const mask of masks) {
        expect(getComputedStyle(mask).opacity).toBe("0")
      }
    })

    test("leaves out the overflow cue when the caller turns it off", () => {
      const { container } = renderTable({ overflowCue: false })

      expect(container.querySelectorAll(':scope > div > span[aria-hidden="true"]')).toHaveLength(0)
    })

    test("pins the first column when asked and leaves it alone otherwise", () => {
      const { unmount } = renderTable()
      expect(getComputedStyle(screen.getByRole("rowheader", { name: "Part 1" })).position).not.toBe(
        "sticky",
      )
      unmount()

      renderTable({ stickyFirstColumn: true })

      expect(getComputedStyle(screen.getByRole("rowheader", { name: "Part 1" })).position).toBe(
        "sticky",
      )
      expect(getComputedStyle(screen.getByRole("gridcell", { name: "5" })).position).not.toBe(
        "sticky",
      )
    })

    test("labels every cell with its column when it can stack", () => {
      const { container } = renderTable({ responsive: "stack" })

      expect(container.querySelectorAll('[data-table-stack-label="true"]')).toHaveLength(
        rows.length * columns.length,
      )
      // The visible label repeats the real column header, so it stays out of the accessible name.
      expect(screen.getByRole("rowheader", { name: "Part 1" })).toHaveTextContent("ModulePart 1")
    })
  })

  describe("keyboard", () => {
    test("is one tab stop, with arrow keys moving between rows and cells", async () => {
      const user = userEvent.setup()
      renderUi(
        <>
          <button type="button">Before</button>
          <Table caption="Completions" columns={columns} rowKey={(row) => row.id} rows={rows} />
          <button type="button">After</button>
        </>,
      )

      await user.click(screen.getByRole("button", { name: "Before" }))
      await user.tab()
      expect(screen.getByRole("row", { name: /Part 1/ })).toHaveFocus()

      await user.keyboard("{ArrowDown}")
      expect(screen.getByRole("row", { name: /Part 2/ })).toHaveFocus()

      await user.keyboard("{ArrowRight}")
      expect(screen.getByRole("rowheader", { name: "Part 2" })).toHaveFocus()

      await user.keyboard("{ArrowRight}")
      expect(screen.getByRole("gridcell", { name: "2" })).toHaveFocus()

      await user.keyboard("{ArrowUp}")
      expect(screen.getByRole("gridcell", { name: "5" })).toHaveFocus()

      await user.tab()
      expect(screen.getByRole("button", { name: "After" })).toHaveFocus()
    })

    test("leaves arrow keys to a text field inside a cell", async () => {
      const user = userEvent.setup()
      renderTable({
        columns: [
          columnHelper.accessor("module", { header: "Module" }),
          columnHelper.display({
            id: "note",
            header: "Note",
            cell: ({ row }) => (
              <input aria-label={`Note for ${row.original.module}`} defaultValue="ab" />
            ),
          }),
        ],
      })

      const input = screen.getByRole("textbox", { name: "Note for Part 1" })
      await user.click(input)
      await user.keyboard("{ArrowLeft}{ArrowDown}")

      expect(input).toHaveFocus()
    })

    test("keeps a cell's state when the columns array is rebuilt", async () => {
      const user = userEvent.setup()
      const { rerender } = renderUi(
        <Table
          caption="Completions"
          columns={noteColumns()}
          rowKey={(row) => row.id}
          rows={rows}
        />,
      )
      await user.type(screen.getByRole("textbox", { name: "Note for Part 1" }), "typed")

      rerender(
        <Table
          caption="Completions"
          columns={noteColumns()}
          rowKey={(row) => row.id}
          rows={rows}
        />,
      )

      expect(screen.getByRole("textbox", { name: "Note for Part 1" })).toHaveValue("typed")
    })
  })

  describe("sorting", () => {
    const sortableColumns = [
      columnHelper.accessor("module", { header: "Module", enableSorting: true }),
      columnHelper.accessor("credits", { header: "Credits", enableSorting: true }),
      columnHelper.accessor("kind", { header: "Kind" }),
    ]

    test("sorts rows on a header press and reports the direction", async () => {
      const user = userEvent.setup()
      renderTable({ columns: sortableColumns })

      const credits = screen.getByRole("columnheader", { name: "Credits" })
      expect(credits).toHaveAttribute("aria-sort", "none")
      expect(screen.getByRole("columnheader", { name: "Kind" })).not.toHaveAttribute("aria-sort")

      await user.click(credits)
      expect(credits).toHaveAttribute("aria-sort", "ascending")
      expect(bodyRowTexts()).toEqual(["Part 22optional", "Part 33required", "Part 15required"])

      await user.click(credits)
      expect(credits).toHaveAttribute("aria-sort", "descending")
      expect(bodyRowTexts()[0]).toBe("Part 15required")
    })

    test("sorts from the keyboard", async () => {
      const user = userEvent.setup()
      renderTable({ columns: sortableColumns, defaultSorting: [{ id: "module", desc: false }] })

      act(() => screen.getByRole("columnheader", { name: "Module" }).focus())
      await user.keyboard("{Enter}")

      expect(screen.getByRole("columnheader", { name: "Module" })).toHaveAttribute(
        "aria-sort",
        "descending",
      )
      expect(bodyRowTexts()[0]).toBe("Part 33required")
    })

    test("leaves the order to a caller that sorts the rows itself", async () => {
      const user = userEvent.setup()
      const onSortingChange = jest.fn()
      renderTable({
        columns: sortableColumns,
        manualSorting: true,
        sorting: [{ id: "module", desc: false }],
        onSortingChange,
      })

      await user.click(screen.getByRole("columnheader", { name: "Module" }))

      expect(onSortingChange).toHaveBeenCalledWith([{ id: "module", desc: true }])
      expect(bodyRowTexts()[0]).toBe("Part 15required")
    })

    test("lets a caller that sorts the rows itself sort a display column", async () => {
      const user = userEvent.setup()
      const onSortingChange = jest.fn()
      renderTable({
        columns: [
          columnHelper.display({
            id: "name",
            header: "Name",
            cell: ({ row }) => row.original.module,
            enableSorting: true,
          }),
          columnHelper.accessor("kind", { header: "Kind" }),
        ],
        manualSorting: true,
        sorting: [{ id: "kind", desc: false }],
        onSortingChange,
      })

      const name = screen.getByRole("columnheader", { name: "Name" })
      expect(name).toHaveAttribute("aria-sort", "none")
      await user.click(name)

      expect(onSortingChange).toHaveBeenCalledWith([{ id: "name", desc: false }])
    })
  })

  describe("expandable rows", () => {
    test("reveals a row's detail as a full-width row from a toggle that names it", async () => {
      const user = userEvent.setup()
      renderTable({ expandableRow: (row) => (row.id === "a" ? "Graded on 1 May" : null) })

      expect(screen.getAllByRole("button", { name: "Show more" })).toHaveLength(1)
      const toggle = screen.getByRole("button", { name: "Show more" })
      expect(toggle).toHaveAttribute("aria-expanded", "false")
      expect(screen.queryByText("Graded on 1 May")).not.toBeInTheDocument()

      await user.click(toggle)

      const detail = screen.getByRole("gridcell", { name: "Graded on 1 May" })
      expect(detail).toHaveAttribute("id", toggle.getAttribute("aria-controls"))
      expect(detail).toHaveAttribute("colspan", "3")
      expect(toggle).toHaveAttribute("aria-expanded", "true")
      expect(toggle).toHaveAccessibleName("Show less")

      await user.click(toggle)
      expect(screen.queryByText("Graded on 1 May")).not.toBeInTheDocument()
    })

    test("opens the rows named in defaultExpandedRowKeys on first render", () => {
      renderTable({
        expandableRow: (row) => `Detail of ${row.module}`,
        defaultExpandedRowKeys: ["b"],
      })

      expect(screen.getByText("Detail of Part 2")).toBeInTheDocument()
      expect(screen.queryByText("Detail of Part 1")).not.toBeInTheDocument()
    })

    test("toggles from a press on the row when asked, but not from a link in it", async () => {
      const user = userEvent.setup()
      renderTable({
        expandOnRowPress: true,
        expandableRow: (row) => `Detail of ${row.module}`,
        columns: [
          columnHelper.accessor("module", { header: "Module" }),
          columnHelper.display({
            id: "open",
            header: "Open",
            cell: ({ row }) => <a href={`#${row.original.id}`}>Open {row.original.module}</a>,
          }),
        ],
      })

      await user.click(screen.getByRole("link", { name: "Open Part 2" }))
      expect(screen.queryByText("Detail of Part 2")).not.toBeInTheDocument()

      await user.click(screen.getByRole("rowheader", { name: "Part 2" }))
      expect(screen.getByText("Detail of Part 2")).toBeInTheDocument()
    })
  })

  describe("row groups", () => {
    test("lists rows under a heading row per group", () => {
      renderTable({ rowGroup })

      expect(bodyRowTexts()).toEqual(["Required", "Part 15", "Part 33", "Optional", "Part 22"])
      expect(screen.getByRole("rowheader", { name: "Required" })).toHaveAttribute("colspan", "2")
    })

    test("shows a collapsed group as one stub row that opens it", async () => {
      const user = userEvent.setup()
      renderTable({ rowGroup, defaultCollapsedGroupKeys: ["required"] })

      expect(bodyRowTexts()).toEqual(["2 rowsShow all", "Optional", "Part 22"])

      await user.click(screen.getByRole("button", { name: "2 rows Show all" }))

      expect(bodyRowTexts()).toEqual(["Required", "Part 15", "Part 33", "Optional", "Part 22"])
    })

    test("says what a collapsed group hides in the caller's words and reports the press", async () => {
      const user = userEvent.setup()
      const onCollapsedGroupKeysChange = jest.fn()
      renderTable({
        rowGroup: (row) => ({
          ...rowGroup(row),
          collapsedSummary: "2 passed",
          expandLabel: "Show all 3 checks",
        }),
        collapsedGroupKeys: ["required"],
        onCollapsedGroupKeysChange,
      })

      await user.click(screen.getByRole("button", { name: "2 passed Show all 3 checks" }))

      expect(onCollapsedGroupKeysChange).toHaveBeenCalledWith(new Set())
      // Controlled: the group stays collapsed until the caller says otherwise.
      expect(screen.getByRole("button", { name: "2 passed Show all 3 checks" })).toBeInTheDocument()
    })

    test("puts a status icon before the first cell's content", () => {
      renderTable({
        rowStatusIcon: (row) => <svg aria-label={`Status of ${row.module}`} role="img" />,
      })

      const firstCell = screen.getByRole("rowheader", { name: /Part 1/ })
      expect(within(firstCell).getByRole("img", { name: "Status of Part 1" })).toBeInTheDocument()
      expect(screen.getByRole("gridcell", { name: "5" }).querySelector("svg")).toBeNull()
    })
  })

  describe("selection", () => {
    test("shows a visible checkbox per row, named after the row", () => {
      renderUi(<SelectableTable />)

      const checkboxes = screen.getAllByRole("checkbox")
      expect(checkboxes).toHaveLength(4)
      for (const checkbox of checkboxes) {
        // The native input is transparent; the box drawn beside it is what shows.
        expect(checkbox.nextElementSibling).toBeVisible()
      }
      expect(screen.getByRole("checkbox", { name: "Select row Part 1" })).not.toBeChecked()
      expect(screen.getByRole("checkbox", { name: "Select row Part 3" })).toBeDisabled()
    })

    test("picks every selectable row from the header checkbox and passes over the rest", async () => {
      const user = userEvent.setup()
      const onChange = jest.fn()
      renderUi(<SelectableTable onChange={onChange} />)

      await user.click(screen.getByRole("checkbox", { name: "Select every row on this page" }))

      expect(onChange).toHaveBeenLastCalledWith(new Set(["a", "b"]))
      expect(screen.getByRole("checkbox", { name: "Select row Part 2" })).toBeChecked()
      expect(screen.getByRole("row", { name: /Part 1/ })).toHaveAttribute("aria-selected", "true")
    })

    test("marks the header checkbox indeterminate while only some rows are picked", () => {
      renderUi(<SelectableTable initial={["a"]} />)

      const selectAll = screen.getByRole("checkbox", {
        name: "Select every row on this page",
      }) as HTMLInputElement
      expect(selectAll.indeterminate).toBe(true)
      expect(selectAll.checked).toBe(false)
    })

    test("picks a row from its checkbox or Space, but not from a button in the row", async () => {
      const user = userEvent.setup()
      const onChange = jest.fn()
      renderUi(<SelectableTable onChange={onChange} />)

      await user.click(screen.getByRole("button", { name: "Open Part 2" }))
      expect(onChange).not.toHaveBeenCalled()

      await user.click(screen.getByRole("checkbox", { name: "Select row Part 2" }))
      expect(onChange).toHaveBeenLastCalledWith(new Set(["b"]))

      act(() => screen.getByRole("row", { name: /Part 1/ }).focus())
      await user.keyboard(" ")
      expect(onChange).toHaveBeenLastCalledWith(new Set(["b", "a"]))
    })

    test("keeps picks from other pages through a select-all", async () => {
      const user = userEvent.setup()
      const onChange = jest.fn()
      renderTable({
        pagination: { pageSize: 2 },
        selection: { selectedKeys: ["c"], onChange },
      })

      await user.click(screen.getByRole("checkbox", { name: "Select every row on this page" }))

      expect(onChange).toHaveBeenCalledWith(new Set(["c", "a", "b"]))
    })
  })

  describe("single selection", () => {
    test("draws a radio per row under a named pick column, with no select-all", () => {
      renderUi(<PickerTable />)

      expect(screen.getByRole("columnheader", { name: "Pick" })).toBeInTheDocument()
      expect(screen.queryByRole("checkbox")).not.toBeInTheDocument()
      const radios = screen.getAllByRole("radio")
      expect(radios).toHaveLength(3)
      expect(screen.getByRole("radio", { name: "Select row Part 1" })).not.toBeChecked()
      expect(screen.getByRole("radio", { name: "Select row Part 3" })).toBeDisabled()
    })

    test("picks one row at a time from its radio, a press on the row, or Space", async () => {
      const user = userEvent.setup()
      const onChange = jest.fn()
      renderUi(<PickerTable onChange={onChange} />)

      await user.click(screen.getByRole("radio", { name: "Select row Part 1" }))
      expect(onChange).toHaveBeenLastCalledWith(new Set(["a"]))
      expect(screen.getByRole("row", { name: "Part 1" })).toHaveAttribute("aria-selected", "true")

      await user.click(screen.getByRole("rowheader", { name: "Part 2" }))
      expect(onChange).toHaveBeenLastCalledWith(new Set(["b"]))
      expect(screen.getByRole("radio", { name: "Select row Part 2" })).toBeChecked()
      expect(screen.getByRole("radio", { name: "Select row Part 1" })).not.toBeChecked()

      act(() => screen.getByRole("row", { name: "Part 1" }).focus())
      await user.keyboard(" ")
      expect(onChange).toHaveBeenLastCalledWith(new Set(["a"]))
    })

    test("keeps the pick on a second press and leaves links and unpickable rows alone", async () => {
      const user = userEvent.setup()
      const onChange = jest.fn()
      renderUi(<PickerTable initial="a" onChange={onChange} />)

      await user.click(screen.getByRole("rowheader", { name: "Part 1" }))
      act(() => screen.getByRole("row", { name: "Part 1" }).focus())
      await user.keyboard(" ")
      await user.click(screen.getByRole("link", { name: "Open Part 2" }))
      await user.click(screen.getByRole("rowheader", { name: "Part 3" }))

      expect(onChange).not.toHaveBeenCalled()
      expect(screen.getByRole("radio", { name: "Select row Part 1" })).toBeChecked()
    })

    test("opens the picked row's detail only, without a toggle, and clears with the pick", async () => {
      const user = userEvent.setup()
      renderUi(<PickerTable />)

      expect(screen.queryByRole("button", { name: "Show more" })).not.toBeInTheDocument()
      expect(screen.queryByRole("columnheader", { name: "Details" })).not.toBeInTheDocument()
      expect(screen.queryByText(/Detail of/)).not.toBeInTheDocument()

      await user.click(screen.getByRole("rowheader", { name: "Part 2" }))
      const detail = screen.getByRole("gridcell", { name: "Detail of Part 2" })
      expect(detail).toHaveAttribute("colspan", "4")
      expect(screen.queryByText("Detail of Part 1")).not.toBeInTheDocument()

      await user.click(screen.getByRole("button", { name: "None of these" }))
      expect(screen.queryByText(/Detail of/)).not.toBeInTheDocument()
      expect(screen.getByRole("radio", { name: "Select row Part 2" })).not.toBeChecked()
    })

    test("starts the detail at the first data column", () => {
      renderUi(<PickerTable initial="a" />)

      const detail = screen.getByRole("gridcell", { name: "Detail of Part 1" })
      expect(getComputedStyle(detail).paddingInlineStart).toBe(
        "calc(2.5rem * 1 + var(--table-cell-padding-x))",
      )
    })

    test("has no axe violations with a pick and its detail open", async () => {
      const { container } = renderUi(<PickerTable initial="b" />)
      expect(await axe(container)).toHaveNoViolations()
    })
  })

  describe("columns", () => {
    test("hides the columns the caller turns off", () => {
      renderTable({ columnVisibility: { credits: false } })

      expect(screen.getAllByRole("columnheader").map((header) => header.textContent)).toEqual([
        "Module",
      ])
      expect(screen.queryByRole("gridcell", { name: "5" })).not.toBeInTheDocument()
    })

    test("draws a two-level header over grouped columns", () => {
      const { container } = renderTable({
        columns: [
          columnHelper.accessor("module", { header: "Module" }),
          columnHelper.group({
            id: "points",
            header: "Points",
            columns: columnHelper.columns([
              columnHelper.accessor("credits", { header: "Credits" }),
              columnHelper.accessor("kind", { header: "Kind" }),
            ]),
          }),
        ],
      })

      const headerRows = container.querySelectorAll("thead tr")
      expect(headerRows).toHaveLength(2)
      expect(screen.getByRole("columnheader", { name: "Points" })).toHaveAttribute("colspan", "2")
      const leafHeaders = within(headerRows[1] as HTMLElement).getAllByRole("columnheader")
      expect(leafHeaders.map((header) => header.textContent)).toEqual(["Module", "Credits", "Kind"])
    })

    test("adds a footer row from the columns' footers", () => {
      const { container } = renderTable({
        columns: [
          columnHelper.accessor("module", { header: "Module", footer: "Total" }),
          columnHelper.accessor("credits", {
            header: "Credits",
            footer: ({ table }) =>
              table.getCoreRowModel().rows.reduce((sum, row) => sum + row.original.credits, 0),
          }),
        ],
      })

      const footer = container.querySelector("tfoot")!
      expect(within(footer).getByRole("row")).toHaveTextContent("Total10")
    })
  })

  describe("filtering and paging", () => {
    test("keeps only the rows that match the global filter", () => {
      renderTable({ globalFilter: "part 2" })

      expect(bodyRowTexts()).toEqual(["Part 22"])
    })

    test("keeps only the rows that pass the column filters", () => {
      renderTable({ columnFilters: [{ id: "module", value: "3" }] })

      expect(bodyRowTexts()).toEqual(["Part 33"])
    })

    test("shows the empty state when a filter leaves nothing", () => {
      renderTable({ globalFilter: "nothing like this" })

      expect(screen.getByRole("gridcell", { name: "Nothing to show" })).toBeInTheDocument()
    })

    test("pages the rows on the client with the shared pagination", async () => {
      const user = userEvent.setup()
      renderTable({ pagination: { pageSize: 2 } })

      expect(bodyRowTexts()).toEqual(["Part 15", "Part 22"])
      const navigation = screen.getByRole("navigation", { name: "Pagination" })

      await user.click(within(navigation).getByRole("button", { name: "Go to next page" }))

      expect(bodyRowTexts()).toEqual(["Part 33"])
    })

    test("shows every row without pagination", () => {
      renderTable({
        rows: Array.from({ length: 30 }, (_, index) => ({ ...rows[0]!, id: `r${index}` })),
      })

      expect(bodyRowTexts()).toHaveLength(30)
      expect(screen.queryByRole("navigation")).not.toBeInTheDocument()
    })
  })

  describe("row virtualization", () => {
    const ROW_HEIGHT_PX = 40
    /** Renders the rows at `indexes`, each `ROW_HEIGHT_PX` tall. */
    const fixedRows =
      (indexes: number[]): UseTableRowVirtualizer =>
      (rowKeys) => ({
        rows: indexes
          .filter((index) => index < rowKeys.length)
          .map((index) => ({
            index,
            start: index * ROW_HEIGHT_PX,
            end: (index + 1) * ROW_HEIGHT_PX,
          })),
        totalSize: rowKeys.length * ROW_HEIGHT_PX,
        measureRow: () => {},
      })

    test("renders only the rows the hook asks for, and names the full row count", () => {
      renderTable({ useRowVirtualizer: fixedRows([1]) })

      expect(bodyRowTexts()).toEqual(["Part 22"])
      const grid = screen.getByRole("grid")
      expect(grid).toHaveAttribute("aria-rowcount", "4")
      expect(screen.getByRole("row", { name: /Part 2/ })).toHaveAttribute("aria-rowindex", "3")
    })

    test("holds the place of the rows it leaves out", () => {
      const { container } = renderTable({ useRowVirtualizer: fixedRows([1]) })

      const spacers = container.querySelectorAll<HTMLElement>('tr[data-table-row="spacer"] > td')
      expect([...spacers].map((cell) => cell.style.height)).toEqual(["40px", "40px"])
    })

    test("renders every row while the table has groups", () => {
      renderTable({ useRowVirtualizer: fixedRows([1]), rowGroup })

      expect(bodyRowTexts()).toHaveLength(5)
    })

    describe("with scrollIntoView", () => {
      const scrollIntoView = jest.fn()
      // jsdom has no scrollIntoView to spy on.
      beforeEach(() => {
        scrollIntoView.mockClear()
        Object.defineProperty(Element.prototype, "scrollIntoView", {
          value: scrollIntoView,
          configurable: true,
        })
      })
      afterEach(() => {
        delete (Element.prototype as Partial<Element>).scrollIntoView
      })

      test("scrolls to the row the keyboard moves to, not when rows above it go away", async () => {
        const user = userEvent.setup()
        const virtualizer = fixedRows([0, 1, 2])
        const { rerender } = renderTable({ useRowVirtualizer: virtualizer })
        act(() => screen.getByRole("row", { name: /Part 2/ }).focus())
        await user.keyboard("{ArrowDown}")
        scrollIntoView.mockClear()
        await user.keyboard("{ArrowUp}{ArrowDown}")
        expect(scrollIntoView).toHaveBeenCalledTimes(2)

        rerender(
          <Table
            caption="Completions"
            columns={columns}
            rowKey={(row) => row.id}
            rows={rows.slice(1)}
            useRowVirtualizer={virtualizer}
          />,
        )

        expect(screen.getByRole("row", { name: /Part 3/ })).toHaveFocus()
        expect(scrollIntoView).toHaveBeenCalledTimes(2)
      })
    })

    test("keeps a row rendered while focus is in a dialog it opened", () => {
      const keptIndexes: (readonly number[])[] = []
      const virtualizer: UseTableRowVirtualizer = (rowKeys, body, kept) => {
        keptIndexes.push(kept)
        return fixedRows([0])(rowKeys, body, kept)
      }
      renderTable({
        useRowVirtualizer: virtualizer,
        columns: [
          ...columns,
          columnHelper.display({
            id: "dialog",
            header: "Dialog",
            cell: ({ row }) =>
              createPortal(
                <input aria-label={`Reason for ${row.original.module}`} />,
                document.body,
              ),
          }),
        ],
      })

      act(() => screen.getByRole("textbox", { name: "Reason for Part 1" }).focus())

      expect(keptIndexes.at(-1)).toEqual([0])
    })
  })

  describe("accessibility", () => {
    test("has no axe violations as a plain table", async () => {
      const { container } = renderTable({ showCaption: true })

      expect(await axe(container)).toHaveNoViolations()
    })

    test("has no axe violations with selection, expansion, groups, footer and a grouped header", async () => {
      const { container } = renderUi(
        <Table
          caption="Completions"
          columns={[
            columnHelper.accessor("module", { header: "Module", footer: "Total" }),
            columnHelper.group({
              id: "points",
              header: "Points",
              columns: columnHelper.columns([
                columnHelper.accessor("credits", { header: "Credits", footer: "10" }),
                columnHelper.accessor("kind", { header: "Kind" }),
              ]),
            }),
          ]}
          defaultCollapsedGroupKeys={["optional"]}
          expandableRow={(row) => `Detail of ${row.module}`}
          rowGroup={(row) => ({ key: row.kind, label: row.kind })}
          rowKey={(row) => row.id}
          rows={rows}
          selection={{ selectedKeys: ["a"], onChange: jest.fn() }}
        />,
      )
      domClick(screen.getAllByRole("button", { name: "Show more" })[0]!)

      expect(await axe(container)).toHaveNoViolations()
    })

    test("has no axe violations when empty", async () => {
      const { container } = renderTable({ rows: [] })

      expect(await axe(container)).toHaveNoViolations()
    })
  })
})
