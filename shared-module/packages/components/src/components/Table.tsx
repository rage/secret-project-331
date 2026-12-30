"use client"

import { css, cx } from "@emotion/css"
import {
  Cell as AriaCell,
  Column as AriaColumn,
  Row as AriaRow,
  TableBody as AriaTableBody,
  TableHeader as AriaTableHeader,
  type CellProps,
  type ColumnProps,
  type RowProps,
  type TableState,
  useTableState,
} from "@react-stately/table"
import { useToggleState } from "@react-stately/toggle"
import type { Key, Selection, SortDescriptor } from "@react-types/shared"
import {
  type Column,
  type ColumnDef,
  type ColumnFiltersState,
  type ColumnVisibilityState,
  type ExpandedState,
  type PaginationState,
  type Row as TanStackRow,
  type RowData,
  type RowSelectionState,
  type SortingState,
  columnFilteringFeature,
  columnGroupingFeature,
  columnVisibilityFeature,
  createColumnHelper,
  createExpandedRowModel,
  createFilteredRowModel,
  createGroupedRowModel,
  createPaginatedRowModel,
  createSortedRowModel,
  filterFns,
  flexRender,
  functionalUpdate,
  globalFilteringFeature,
  rowExpandingFeature,
  rowPaginationFeature,
  rowSelectionFeature,
  rowSortingFeature,
  sortFns,
  tableFeatures,
  useTable as useTanStackTable,
} from "@tanstack/react-table"
import React, {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useId,
  useMemo,
  useRef,
  useState,
} from "react"
import {
  type AriaCheckboxProps,
  mergeProps,
  useCheckbox,
  useFocusVisible,
  useTable,
  useTableCell,
  useTableColumnHeader,
  useTableHeaderRow,
  useTableRow,
  useTableRowGroup,
  useTableSelectAllCheckbox,
  useTableSelectionCheckbox,
  VisuallyHidden,
} from "react-aria"
import { useTranslation } from "react-i18next"

import { useControllableState } from "../lib/utils/controllable"
import { includeIf, omitUndefined } from "../lib/utils/nullability"
import { EmptyValue } from "./EmptyValue"
import { Pagination } from "./Pagination"
import {
  checkableInputCss,
  checkboxMarkCss,
  choiceMarkCss,
  choiceMarkVisibleCss,
  indeterminateMarkCss,
  radioMarkCss,
  resolveChoiceIndicatorCss,
} from "./primitives/checkableStyles"
import { ChevronIcon } from "./primitives/ChevronIcon"
import {
  alignCss,
  bodyCellCss,
  breakAnywhereCss,
  captionCss,
  cellCss,
  checkboxShellCss,
  CONTROL_COLUMN_WIDTH,
  controlCellCss,
  controlColumnWidthCss,
  detailCellCss,
  detailCellInsetCss,
  emptyStateCellCss,
  expandIconCss,
  expandLabelCss,
  footerCellCss,
  frameCss,
  groupColumnHeaderCss,
  groupHeaderCellCss,
  groupStubActionCss,
  groupStubButtonCss,
  groupStubCellCss,
  growFixedCss,
  headerCellCss,
  iconButtonCss,
  nowrapCss,
  overflowMaskCss,
  overflowMaskEndCss,
  overflowMaskStartCss,
  overflowMaskVisibleCss,
  paginationCss,
  pressableRowCss,
  rowFocusCss,
  rowHoverCss,
  scrollCss,
  selectedRowCss,
  sortableHeaderCss,
  sortIndicatorCss,
  stackCss,
  stackLabelCss,
  stackValueCss,
  statusCellContentCss,
  statusIconSlotCss,
  stickyCellCss,
  stickyCellScrolledCss,
  stickyOffsetCss,
  tableCss,
  tableFixedCss,
  wrapCss,
} from "./primitives/tableStyles"
import { ScrollRegion } from "./ScrollRegion"

/** Horizontal alignment of a column's header and cells. */
export type TableAlign = "start" | "center" | "end"

/** `stack` turns each row into a labeled list on a narrow screen instead of scrolling sideways. */
export type TableResponsive = "stack"

/** Layout hints a column carries in its definition's `meta`. */
export interface TableColumnMeta {
  /** Applies to the header and every cell. Defaults to the reading direction. */
  align?: TableAlign
  /**
   * The column's width, as a CSS length; a number is pixels. Giving any column a width switches
   * the whole table to `table-layout: fixed`, where the columns without one share what is left
   * and `minWidth` no longer applies.
   */
  width?: string | number
  /**
   * The column's lower bound, as a CSS length; a number is pixels. Ignored once any column sets
   * `width`, because a fixed layout takes its widths from the columns alone.
   */
  minWidth?: string | number
  /**
   * This column's share of the table's width, as a weight against the other growing columns:
   * `true` counts as `1`. Belongs on the columns whose content deserves the room, such as a name
   * or a title, and never on a column that also sets `width`, which wins outright.
   */
  grow?: boolean | number
  /**
   * Keeps the column on one line. Left unset, the header stays on one line and the cells wrap;
   * pass `false` where a wide label should wrap so the column can be narrower than it.
   */
  nowrap?: boolean
  /**
   * Lets the cell break an unbreakable token (an id, an email) anywhere, so the column can shrink
   * below it. Leave unset for words and dates.
   */
  breakAnywhere?: boolean
  /**
   * Makes this column's cells the row's name for assistive tech. Defaults to the first data
   * column; set it on a later column when that one identifies the row better.
   */
  isRowHeader?: boolean
  /**
   * What a screen reader hears in an empty cell, e.g. "No certificate". Defaults to "None". A
   * `cell` that returns `null`, `undefined`, `false` or `""` draws as `EmptyValue`.
   */
  emptyLabel?: string
}

const features = tableFeatures({
  columnVisibilityFeature,
  columnFilteringFeature,
  globalFilteringFeature,
  filteredRowModel: createFilteredRowModel(),
  filterFns,
  columnGroupingFeature,
  groupedRowModel: createGroupedRowModel(),
  rowSortingFeature,
  sortedRowModel: createSortedRowModel(),
  sortFns,
  rowExpandingFeature,
  expandedRowModel: createExpandedRowModel(),
  rowPaginationFeature,
  paginatedRowModel: createPaginatedRowModel(),
  rowSelectionFeature,
  columnMeta: {} as TableColumnMeta,
})

/** The TanStack feature set `Table` registers; column definitions are typed against it. */
export type TableFeatures = typeof features

/**
 * One column of a `Table`: a TanStack column definition with `TableColumnMeta` as its `meta`.
 * Give every display column an `id`; an accessor column gets one from `accessorKey`. A column
 * sorts only when it sets `enableSorting: true`, and a display column only under `manualSorting`.
 */
// oxlint-disable-next-line typescript/no-explicit-any -- one list mixes columns of different value types
export type TableColumnDef<Row extends RowData> = ColumnDef<TableFeatures, Row, any>

/**
 * Typed builder for `Table` columns: `accessor`, `display`, and `group` for a two-level header.
 * Wrap a group's children in `columns([...])` so accessors of different value types fit together.
 */
export function createTableColumnHelper<Row extends RowData>() {
  return createColumnHelper<TableFeatures, Row>()
}

/** Sort order, most significant column first, by column id. */
export type TableSortingState = SortingState

/** Filter values by column id; only columns with an accessor filter. */
export type TableColumnFiltersState = ColumnFiltersState

/** Column ids mapped to whether they show; a column left out shows. */
export type TableColumnVisibilityState = ColumnVisibilityState

/**
 * `multiple` picks rows with checkboxes and a select-all in the header. `single` picks one row
 * with a radio, or a press anywhere on the row outside its controls, and has no select-all.
 */
export type TableSelectionMode = "multiple" | "single"

/**
 * Row selection through a leading checkbox or radio column. Controlled: hand it the picked keys.
 *
 * @example
 * <Table
 *   caption={t("people-on-the-list")}
 *   columns={columns}
 *   rows={people}
 *   rowKey={(person) => person.id}
 *   selection={{
 *     mode: "single",
 *     selectedKeys: picked === null ? [] : [picked],
 *     onChange: (keys) => setPicked([...keys][0] ?? null),
 *   }}
 *   expandableRow={(person) => <PersonDetail person={person} />}
 *   expandedRowKeys={picked === null ? [] : [picked]}
 * />
 */
export interface TableSelection<Row> {
  /** Defaults to `multiple`. */
  mode?: TableSelectionMode
  /**
   * The picked rows, keyed by `String(rowKey(row, index))`. Keys of rows not on screen are kept
   * through a select-all, which only adds or drops the keys on screen.
   */
  selectedKeys: Iterable<string>
  /**
   * Called with every picked key, on this page and off it. In `single` mode, the table never
   * empties the set once a row is picked; clear it through `selectedKeys`, e.g. when a "None of
   * these" option outside the table is picked.
   */
  onChange: (selectedKeys: Set<string>) => void
  /** Rows that cannot be picked. Their box is disabled and select-all passes over them. */
  isRowSelectable?: (row: Row) => boolean
  /** Accessible name for the select-all checkbox of `multiple` mode. Defaults to a shared string. */
  selectAllLabel?: string
  /**
   * Accessible name for one row's checkbox or radio. Defaults to "Select row" followed by the row
   * header cell's text.
   */
  rowLabel?: (row: Row) => string
}

/** The group a row is listed under. */
export interface TableRowGroup {
  /** Identity of the group; rows with the same key are listed together. */
  key: string
  /** Heading shown above the group's rows. */
  label: React.ReactNode
  /** What the stub of a collapsed group says it hides. Defaults to a row count. */
  collapsedSummary?: React.ReactNode
  /** The stub's action text. Defaults to a translated "Show all". */
  expandLabel?: React.ReactNode
}

/** Client-side paging; renders the shared `Pagination` under the table. */
export interface TablePagination {
  /** Rows on one page, group headings included. */
  pageSize: number
  /** Page sizes to offer. Leave out for a fixed page size. */
  pageSizeOptions?: readonly number[]
}

/** A body row to render, with its offsets in px from the top of the first body row. */
export interface TableVirtualRow {
  index: number
  start: number
  end: number
}

/** What a `UseTableRowVirtualizer` tells the table body to render. */
export interface TableRowVirtualizer {
  /** Ascending by index; the gaps between them become spacer rows. */
  rows: readonly TableVirtualRow[]
  /** Height in px of every body row together. */
  totalSize: number
  /** Measures a rendered row, which carries its index in `data-index`. */
  measureRow: (element: HTMLTableRowElement | null) => void
}

/**
 * A hook the table body calls to render only the rows near the viewport, for a table too long to
 * render whole. The caller owns scrolling and row offsets, so this package needs no
 * virtualization library, and a scroll re-renders only the body. Find in page only sees the
 * rendered rows.
 *
 * `rowKeys` names the row at each index; a measured height belongs to the key, so it follows a row
 * that moves when rows above it come or go. `keptIndexes` must stay rendered wherever the
 * viewport is, in any order: the row with keyboard focus, so arrow keys and Ctrl+Home/End reach
 * rows that were off screen, and a row whose menu or dialog holds focus, which unmounting the row
 * would close.
 */
export type UseTableRowVirtualizer = (
  rowKeys: readonly Key[],
  body: React.RefObject<HTMLTableSectionElement | null>,
  keptIndexes: readonly number[],
) => TableRowVirtualizer

/**
 * How the table is named for assistive tech: its own caption, visually hidden unless
 * `showCaption`, or the id of a visible heading that already names it, so the name is not read
 * twice.
 */
export type TableName =
  | { caption: React.ReactNode; showCaption?: boolean; labelledBy?: never }
  | { labelledBy: string; caption?: never; showCaption?: never }

/** Props of `Table`: how it is named, plus `TableOptions`. */
export type TableProps<Row extends RowData> = TableName & TableOptions<Row>

/** Everything about a `Table` except its name. */
export interface TableOptions<Row extends RowData> {
  /**
   * Column definitions; see `TableColumnDef`. A column with `columns` becomes a header over them,
   * giving the table a two-level header. A leaf column's `footer` adds a footer row.
   */
  columns: TableColumnDef<Row>[]
  /** The data, one entry per row, in the order to show unless the table sorts it. */
  rows: Row[]
  /**
   * Stable identity per row; also the selection key and the row's `data-row-key`, so a test can
   * scope to one row.
   */
  rowKey: (row: Row, index: number) => React.Key
  /**
   * Lists rows under group headings. Groups come in the order of their first row, and rows with
   * the same key are listed together even when they were apart.
   */
  rowGroup?: (row: Row) => TableRowGroup
  /** Groups shown as one stub row instead of their rows. Controlled when given. */
  collapsedGroupKeys?: Iterable<string>
  /** Groups collapsed on first render when `collapsedGroupKeys` is not given. */
  defaultCollapsedGroupKeys?: Iterable<string>
  /** Called when a stub's action asks to open its group. */
  onCollapsedGroupKeysChange?: (collapsedGroupKeys: Set<string>) => void
  /**
   * Detail for one row, revealed by a toggle in a leading column as a full-width row under it.
   * Return `null` for a row with nothing to reveal and it gets no toggle. `Table` owns which
   * rows are open.
   */
  expandableRow?: (row: Row) => React.ReactNode
  /** Rows whose detail is open on first render, e.g. the row a deep link points at. */
  defaultExpandedRowKeys?: Iterable<React.Key>
  /**
   * Rows whose detail is open, for a caller that ties the detail to something else, such as the
   * picked row in `single` selection. The caller then owns expansion: there is no toggle column,
   * `defaultExpandedRowKeys` and `expandOnRowPress` are ignored, and the detail starts at the
   * first data column so it reads as part of its row.
   */
  expandedRowKeys?: Iterable<React.Key>
  /** Lets a press anywhere on an expandable row, outside its controls, toggle its detail. */
  expandOnRowPress?: boolean
  /** An icon placed before the first data cell's content, such as the row's status. */
  rowStatusIcon?: (row: Row) => React.ReactNode
  /** Adds a leading checkbox column. */
  selection?: TableSelection<Row>
  /** Sort order. Controlled when given; otherwise starts from `defaultSorting`. */
  sorting?: TableSortingState
  /** Sort order on first render when `sorting` is not given. */
  defaultSorting?: TableSortingState
  /** Called with the order a header press asks for. */
  onSortingChange?: (sorting: TableSortingState) => void
  /** Leaves the order of `rows` alone, for a caller that sorts them itself or on the server. */
  manualSorting?: boolean
  /** Hides columns by id. */
  columnVisibility?: TableColumnVisibilityState
  /** Keeps rows where any filterable column's value contains this text, ignoring case. */
  globalFilter?: string
  /** Keeps rows that pass every column filter. */
  columnFilters?: TableColumnFiltersState
  /** Pages the rows on the client. Without it every row shows. */
  pagination?: TablePagination
  /**
   * Renders only the rows near the viewport; see `UseTableRowVirtualizer`. Must stay the same
   * function for the table's lifetime. Ignored while the table has groups, expanded details or no
   * rows, which then render whole.
   */
  useRowVirtualizer?: UseTableRowVirtualizer
  /**
   * Fills the body with this when there are no rows. Defaults to a translated line, so a
   * forgotten prop still says something; pass `null` for headers alone.
   */
  emptyState?: React.ReactNode
  /** Fades the edge a scrollable table runs off, so a clipped column is visible as clipped. */
  overflowCue?: boolean
  /** Pins the leading column while the rest scrolls under it, checkbox and toggle included. */
  stickyFirstColumn?: boolean
  /** How the table adapts to a narrow screen; see `TableResponsive`. Scrolls sideways by default. */
  responsive?: TableResponsive
  /** Tints the row under the pointer. On by default. */
  rowHover?: boolean
  /** Class for the frame around the scroll container. */
  className?: string
  /** Test id for the frame. */
  "data-testid"?: string | undefined
}

const GROUP_COLUMN_ID = "__table-group"
const SELECT_COLUMN_ID = "__table-select"
const EXPAND_COLUMN_ID = "__table-expand"
// TanStack names a group row `<grouping column id>:<group value>`.
const GROUP_ROW_PREFIX = `${GROUP_COLUMN_ID}:`
const STUB_ROW_PREFIX = "__table-stub:"
const DETAIL_ROW_PREFIX = "__table-detail:"
const FOOTER_ROW_KEY = "__table-footer"
const EMPTY_ROW_KEY = "__table-empty"
const SPACER_ROW_PREFIX = "__table-spacer:"
// Instant: a smooth scroll is cut short when the virtualizer corrects for a row's measured height.
const SCROLL_TO_KEPT_ROW: ScrollIntoViewOptions = { block: "nearest", behavior: "instant" }

const CHECKBOX_SIZE = "md" as const
const CHECKBOX_SHAPE = "checkbox" as const
const CHEVRON_RIGHT = "right" as const
const SPAN_ELEMENT = "span" as const
const SELECTION_MULTIPLE = "multiple" as const
const SELECTION_SINGLE = "single" as const
const RADIO_SHAPE = "radio" as const
const SELECTION_NONE = "none" as const
const SELECTION_BEHAVIOR_TOGGLE = "toggle" as const
const DISABLED_BEHAVIOR_SELECTION = "selection" as const
const ESCAPE_KEY_BEHAVIOR_NONE = "none" as const

const ROW_DATA = "data" as const
const ROW_DETAIL = "detail" as const
const ROW_GROUP = "group" as const
const ROW_STUB = "stub" as const
const ROW_FOOTER = "footer" as const
const ROW_EMPTY = "empty" as const
const ROW_SPACER = "spacer" as const

type RowKind =
  | typeof ROW_DATA
  | typeof ROW_DETAIL
  | typeof ROW_GROUP
  | typeof ROW_STUB
  | typeof ROW_FOOTER
  | typeof ROW_EMPTY

interface RowView {
  kind: RowKind
  toggleExpanded?: () => void
  /** A press on the row, outside its controls, picks it. */
  isPickable?: boolean
}

interface ColumnView {
  cellClass: string | undefined
  header: React.ReactNode
}

interface TableView {
  rows: Map<Key, RowView>
  columns: Map<Key, ColumnView>
  stickyClassFor: (columnKey: Key) => string | undefined
  isStacking: boolean
  /** Control columns a detail row's content is indented past; 0 runs it from the table's edge. */
  detailInsetColumns: number
}

type GridNode = TableState<unknown>["collection"]["headerRows"][number]

const TableStateContext = createContext<TableState<unknown> | null>(null)

function useTableStateContext(): TableState<unknown> {
  const state = useContext(TableStateContext)
  if (state === null) {
    throw new Error("Table parts must render inside Table")
  }
  return state
}

function cssLength(value: string | number): string {
  return typeof value === "number" ? `${value}px` : value
}

function widthCss(width: string) {
  return css`
    width: ${width};
  `
}

function minWidthCss(minWidth: string | number) {
  return css`
    min-width: ${cssLength(minWidth)};
  `
}

function growWeightOf(meta: TableColumnMeta | undefined): number {
  if (meta?.width !== undefined || meta?.grow === undefined || meta.grow === false) {
    return 0
  }
  return meta.grow === true ? 1 : Math.max(meta.grow, 0)
}

function wrapFor(meta: TableColumnMeta | undefined): string | undefined {
  if (meta?.nowrap === undefined) {
    return undefined
  }
  return meta.nowrap ? nowrapCss : wrapCss
}

function stickyOffsetFor(precedingControlColumns: number): string {
  return precedingControlColumns === 0
    ? "0"
    : `calc(${CONTROL_COLUMN_WIDTH} * ${precedingControlColumns})`
}

const POINTER_HANDLERS = new Set([
  "onClick",
  "onDoubleClick",
  "onDragStart",
  "onMouseDown",
  "onMouseUp",
  "onPointerDown",
  "onPointerUp",
  "onTouchStart",
  "onTouchEnd",
  "onTouchMove",
  "onTouchCancel",
])
const PRESS_KEY_HANDLERS = ["onKeyDown", "onKeyUp"] as const
const NAVIGATION_KEY_HANDLERS = ["onKeyDown", "onKeyDownCapture"] as const

type KeyboardHandler = (event: React.KeyboardEvent) => void

/**
 * Renders a column's `cell` through one component per column id that calls the newest `cell`
 * function. TanStack mounts a `cell` function as a component of its own, so a `columns` array
 * built anew on every render would otherwise remount every cell and lose its state. So a `cell`
 * that calls hooks itself must call the same ones whatever function a column passes later; put
 * mode-dependent state in a component the cell returns.
 */
function useStableCellRenderer() {
  const latestRenderers = useRef(new Map<string, (context: unknown) => React.ReactNode>())
  const components = useRef(new Map<string, React.FC<{ context: unknown }>>())
  return (columnId: string, renderer: unknown, context: unknown): React.ReactNode => {
    if (typeof renderer !== "function") {
      // oxlint-disable-next-line typescript/no-explicit-any -- a string or nothing, rendered as is
      return flexRender(renderer as any, context as any)
    }
    latestRenderers.current.set(columnId, renderer as (context: unknown) => React.ReactNode)
    let Cell = components.current.get(columnId)
    if (Cell === undefined) {
      Cell = function ColumnCell({ context: cellContext }) {
        const content = latestRenderers.current.get(columnId)?.(cellContext)
        if (content === null || content === undefined || content === false || content === "") {
          const { column } = cellContext as { column: { columnDef: { meta?: TableColumnMeta } } }
          return <EmptyValue {...omitUndefined({ label: column.columnDef.meta?.emptyLabel })} />
        }
        return content
      }
      components.current.set(columnId, Cell)
    }
    return <Cell context={context} />
  }
}

/**
 * Drops React Aria's press-to-select from a row or cell: only the checkbox picks a row, so a
 * press on a link or button in a cell must not toggle the row as well.
 */
function withoutPointerSelection<P extends object>(props: P): P {
  const copy: Record<string, unknown> = Object.fromEntries(
    Object.entries(props).filter(([name]) => !POINTER_HANDLERS.has(name)),
  )
  for (const handler of PRESS_KEY_HANDLERS) {
    const original = copy[handler] as KeyboardHandler | undefined
    if (original !== undefined) {
      copy[handler] = (event: React.KeyboardEvent) => {
        // Enter on a link inside the cell follows the link; it must not pick the row too.
        if (event.target === event.currentTarget) {
          original(event)
        }
      }
    }
  }
  return copy as unknown as P
}

const NON_TEXT_INPUT_TYPES = new Set(["checkbox", "radio", "button", "submit", "reset"])

function isTextEntryTarget(target: EventTarget): boolean {
  if (!(target instanceof HTMLElement)) {
    return false
  }
  if (
    target.isContentEditable ||
    target instanceof HTMLTextAreaElement ||
    target instanceof HTMLSelectElement
  ) {
    return true
  }
  return target instanceof HTMLInputElement && !NON_TEXT_INPUT_TYPES.has(target.type)
}

/** Leaves arrow keys, Home and End to a text field inside a cell instead of moving the grid. */
function withoutTextEntryNavigation<P extends object>(props: P): P {
  const copy = { ...props } as Record<string, unknown>
  for (const handler of NAVIGATION_KEY_HANDLERS) {
    const original = copy[handler] as KeyboardHandler | undefined
    if (original !== undefined) {
      copy[handler] = (event: React.KeyboardEvent) => {
        if (!isTextEntryTarget(event.target)) {
          original(event)
        }
      }
    }
  }
  return copy as unknown as P
}

const INTERACTIVE_SELECTOR =
  'a, button, input, select, textarea, label, summary, [role="button"], [role="link"], [role="checkbox"]'

/**
 * A row's or the header's selection control. The radio shape is a native radio driven by React
 * Aria's checkbox props: it only ever turns on, which is all single selection asks of it.
 */
function TableCheckbox({
  shape = CHECKBOX_SHAPE,
  ...props
}: AriaCheckboxProps & { shape?: typeof CHECKBOX_SHAPE | typeof RADIO_SHAPE }) {
  const inputRef = useRef<HTMLInputElement>(null)
  const toggleState = useToggleState(props)
  const { inputProps, isSelected, isDisabled } = useCheckbox(props, toggleState, inputRef)
  const isIndeterminate = props.isIndeterminate ?? false
  const isRadio = shape === RADIO_SHAPE

  return (
    // The indicator below is positioned, so it paints over the transparent input and eats the
    // click; a label ancestor is what forwards that click to the input.
    // oxlint-disable-next-line jsx-a11y/label-has-associated-control -- the input is the child
    <label className={checkboxShellCss} data-disabled={isDisabled ? "true" : "false"}>
      <input
        {...inputProps}
        className={checkableInputCss}
        ref={inputRef}
        type={isRadio ? RADIO_SHAPE : CHECKBOX_SHAPE}
      />
      <span
        aria-hidden="true"
        className={resolveChoiceIndicatorCss(CHECKBOX_SIZE, shape)}
        data-disabled={isDisabled ? "true" : "false"}
        data-indeterminate={isIndeterminate ? "true" : "false"}
        data-selected={isSelected ? "true" : "false"}
      >
        {isRadio ? (
          <span className={cx(choiceMarkCss, radioMarkCss, isSelected && choiceMarkVisibleCss)} />
        ) : (
          <>
            <span
              className={cx(
                choiceMarkCss,
                checkboxMarkCss,
                isSelected && !isIndeterminate && choiceMarkVisibleCss,
              )}
            />
            <span
              className={cx(
                choiceMarkCss,
                indeterminateMarkCss,
                isIndeterminate && choiceMarkVisibleCss,
              )}
            />
          </>
        )}
      </span>
    </label>
  )
}

function SelectAllCheckbox({ label }: { label: string }) {
  const state = useTableStateContext()
  const { checkboxProps } = useTableSelectAllCheckbox(state)
  return <TableCheckbox {...checkboxProps} aria-label={label} />
}

function RowCheckbox({
  rowKey,
  label,
  isRadio,
}: {
  rowKey: Key
  label: string | undefined
  isRadio: boolean
}) {
  const state = useTableStateContext()
  const { t } = useTranslation("shared-module")
  const { checkboxProps } = useTableSelectionCheckbox({ key: rowKey }, state)
  const shape = isRadio ? RADIO_SHAPE : CHECKBOX_SHAPE
  if (label === undefined) {
    // React Aria labels the box by itself plus the row header cell, so this reads "Select row Ada".
    return <TableCheckbox {...checkboxProps} aria-label={t("table.selectRow")} shape={shape} />
  }
  const { "aria-labelledby": _rowHeaderLabel, ...unlabeled } = checkboxProps
  return <TableCheckbox {...unlabeled} aria-label={label} shape={shape} />
}

/**
 * Fills the upper header row above a column outside every column group. A plain cell, not a
 * columnheader: it names nothing, and an empty header is announced as one.
 */
function PlaceholderHeaderView({ node }: { node: GridNode }) {
  return (
    // oxlint-disable-next-line jsx-a11y/control-has-associated-label -- an empty spacer cell, not a control
    <td
      aria-colspan={node.colSpan ?? undefined}
      className={cx(cellCss, groupColumnHeaderCss)}
      colSpan={node.colSpan ?? undefined}
    />
  )
}

function ColumnHeaderView({ node, view }: { node: GridNode; view: TableView }) {
  const state = useTableStateContext()
  const ref = useRef<HTMLTableCellElement>(null)
  const { columnHeaderProps } = useTableColumnHeader({ node }, state, ref)
  const isGroupHeader = node.type === "column" && node.hasChildNodes
  const allowsSorting = node.props?.allowsSorting === true
  const sortDirection =
    state.sortDescriptor?.column === node.key ? state.sortDescriptor.direction : undefined

  return (
    <th
      {...columnHeaderProps}
      className={cx(
        cellCss,
        headerCellCss,
        view.columns.get(node.key)?.cellClass,
        isGroupHeader && groupColumnHeaderCss,
        allowsSorting && sortableHeaderCss,
        view.stickyClassFor(node.key),
      )}
      colSpan={node.colSpan ?? undefined}
      ref={ref}
    >
      {node.rendered}
      {allowsSorting ? (
        <span aria-hidden="true" className={sortIndicatorCss} data-direction={sortDirection} />
      ) : null}
    </th>
  )
}

function HeaderRowView({ node, children }: { node: GridNode; children: React.ReactNode }) {
  const state = useTableStateContext()
  const ref = useRef<HTMLTableRowElement>(null)
  const { rowProps } = useTableHeaderRow({ node, isVirtualized: false }, state, ref)
  return (
    <tr {...rowProps} ref={ref}>
      {children}
    </tr>
  )
}

function BodyCellView({
  node,
  rowKind,
  view,
}: {
  node: GridNode
  rowKind: RowKind
  view: TableView
}) {
  const state = useTableStateContext()
  const ref = useRef<HTMLTableCellElement>(null)
  const { gridCellProps } = useTableCell({ node }, state, ref)
  const columnKey = node.column?.key
  const isFullWidth = rowKind !== ROW_DATA && rowKind !== ROW_FOOTER
  const isControl = columnKey === SELECT_COLUMN_ID || columnKey === EXPAND_COLUMN_ID
  const columnView = columnKey === undefined ? undefined : view.columns.get(columnKey)

  const className = isFullWidth
    ? cx(
        rowKind === ROW_DETAIL && detailCellCss,
        rowKind === ROW_DETAIL &&
          view.detailInsetColumns > 0 &&
          detailCellInsetCss(view.detailInsetColumns),
        rowKind === ROW_GROUP && groupHeaderCellCss,
        rowKind === ROW_STUB && groupStubCellCss,
        rowKind === ROW_EMPTY && cx(cellCss, emptyStateCellCss),
      )
    : cx(
        cellCss,
        bodyCellCss,
        isControl ? controlCellCss : columnView?.cellClass,
        rowKind === ROW_FOOTER && footerCellCss,
        columnKey === undefined ? undefined : view.stickyClassFor(columnKey),
      )

  let content: React.ReactNode = node.rendered
  if (!isFullWidth && !isControl && columnView !== undefined && view.isStacking) {
    content = (
      <>
        <span aria-hidden="true" className={stackLabelCss} data-table-stack-label="true">
          {columnView.header}
        </span>
        <span className={stackValueCss} data-table-stack-value="true">
          {content}
        </span>
      </>
    )
  }

  return (
    <td
      {...withoutTextEntryNavigation(withoutPointerSelection(gridCellProps))}
      className={className}
      data-table-cell={rowKind}
      data-table-control={isControl ? "true" : undefined}
      data-table-full-width={isFullWidth ? "true" : undefined}
      id={(node.props as { id?: string } | undefined)?.id ?? gridCellProps.id}
      ref={ref}
      // A full-width cell stands for the whole row, whichever column React Aria filed it under.
      role={rowKind === ROW_GROUP ? "rowheader" : isFullWidth ? "gridcell" : gridCellProps.role}
    >
      {content}
    </td>
  )
}

function BodyRowView({
  node,
  view,
  virtualIndex,
  measureRow,
  onFocusWithin,
  onBlurWithin,
}: {
  node: GridNode
  view: TableView
  /** Set on a virtualized body's rows; also turns on React Aria's row count and indexes. */
  virtualIndex?: number
  measureRow?: (element: HTMLTableRowElement | null) => void
  /** Focus entered the row's React tree, which includes the menus and dialogs it portals out. */
  onFocusWithin?: (rowKey: Key) => void
  onBlurWithin?: () => void
}) {
  const state = useTableStateContext()
  const ref = useRef<HTMLTableRowElement>(null)
  const { rowProps } = useTableRow({ node, isVirtualized: virtualIndex !== undefined }, state, ref)
  const setRef = useCallback(
    (element: HTMLTableRowElement | null) => {
      ref.current = element
      measureRow?.(element)
    },
    [measureRow],
  )
  const rowView = view.rows.get(node.key)
  const kind = rowView?.kind ?? ROW_DATA
  const isSelected = kind === ROW_DATA && state.selectionManager.isSelected(node.key)
  const toggleExpanded = rowView?.toggleExpanded
  const isPickable = rowView?.isPickable === true
  const isPressable = toggleExpanded !== undefined || isPickable
  const ariaRowProps = mergeProps(withoutPointerSelection(rowProps), {
    onFocus: onFocusWithin && (() => onFocusWithin(node.key)),
    onBlur: onBlurWithin,
  })

  const handleClick = (event: React.MouseEvent<HTMLTableRowElement>) => {
    const interactive = (event.target as Element).closest(INTERACTIVE_SELECTOR)
    if (interactive === null || !event.currentTarget.contains(interactive)) {
      toggleExpanded?.()
      if (isPickable) {
        state.selectionManager.replaceSelection(node.key)
      }
    }
  }

  const handleKeyDown = (event: React.KeyboardEvent<HTMLTableRowElement>) => {
    if (
      toggleExpanded !== undefined &&
      event.key === "Enter" &&
      event.target === event.currentTarget
    ) {
      event.preventDefault()
      toggleExpanded()
      return
    }
    const ariaKeyDown = ariaRowProps.onKeyDown as KeyboardHandler | undefined
    ariaKeyDown?.(event)
  }

  return (
    <tr
      {...ariaRowProps}
      className={cx(rowFocusCss, isSelected && selectedRowCss, isPressable && pressableRowCss)}
      data-row-key={kind === ROW_DATA ? String(node.key) : undefined}
      data-table-row={kind}
      onClick={isPressable ? handleClick : undefined}
      onKeyDown={handleKeyDown}
      ref={setRef}
      data-index={virtualIndex}
    >
      {[...node.childNodes].map((cell) => (
        <BodyCellView key={cell.key} node={cell} rowKind={kind} view={view} />
      ))}
    </tr>
  )
}

const spacerCellCss = css`
  padding: 0;
  border: 0;
`

/** Holds the place of virtualized rows that are not rendered. */
function SpacerRow({ columnCount, height }: { columnCount: number; height: number }) {
  return (
    <tr aria-hidden="true" data-table-row={ROW_SPACER}>
      {/* oxlint-disable-next-line jsx-a11y/control-has-associated-label, react/forbid-dom-props -- an empty, hidden placeholder whose height changes on every scroll */}
      <td className={spacerCellCss} colSpan={columnCount} style={{ height }} />
    </tr>
  )
}

const MemoizedBodyRowView = React.memo(BodyRowView)

/** The body of a virtualized table: the rows `useRowVirtualizer` asks for, spacers between. */
function VirtualTableBody({
  rowGroupProps,
  rowNodes,
  view,
  columnCount,
  focusedRowKey,
  useRowVirtualizer,
}: {
  rowGroupProps: React.HTMLAttributes<HTMLTableSectionElement>
  rowNodes: GridNode[]
  view: TableView
  columnCount: number
  /** The row holding the grid's focus, if any. */
  focusedRowKey: Key | null
  useRowVirtualizer: UseTableRowVirtualizer
}) {
  const bodyRef = useRef<HTMLTableSectionElement>(null)
  const [heldRowKey, setHeldRowKey] = useState<Key | null>(null)
  const releaseTimer = useRef<ReturnType<typeof setTimeout>>(undefined)
  const holdRow = useCallback((rowKey: Key) => {
    clearTimeout(releaseTimer.current)
    setHeldRowKey(rowKey)
  }, [])
  // Focus moving inside a row's dialog blurs before it focuses again; releasing at once would
  // unmount an off-screen row, and the dialog with it, in between.
  const releaseRow = useCallback(() => {
    releaseTimer.current = setTimeout(() => setHeldRowKey(null))
  }, [])
  useEffect(() => () => clearTimeout(releaseTimer.current), [])

  const rowKeys = useMemo(() => rowNodes.map((node) => node.key), [rowNodes])
  const keptIndexes = useMemo(
    () =>
      [focusedRowKey, heldRowKey].flatMap((rowKey) => {
        const index = rowKey === null ? -1 : rowKeys.indexOf(rowKey)
        return index === -1 ? [] : [index]
      }),
    [rowKeys, focusedRowKey, heldRowKey],
  )
  const { rows, totalSize, measureRow } = useRowVirtualizer(rowKeys, bodyRef, keptIndexes)
  const { isFocusVisible } = useFocusVisible()
  // React Aria scrolls a newly focused row into view only if it was rendered when focus moved;
  // a row Ctrl+End brings in from far away mounts later. Keyed by row, not index, and only for
  // keyboard focus as React Aria does, so a poll moving or removing rows above does not scroll the
  // reader back.
  useEffect(() => {
    if (focusedRowKey === null || !isFocusVisible) {
      return
    }
    ;[...(bodyRef.current?.children ?? [])]
      .find(
        (element) =>
          element instanceof HTMLElement && element.dataset.rowKey === String(focusedRowKey),
      )
      ?.scrollIntoView(SCROLL_TO_KEPT_ROW)
  }, [focusedRowKey, isFocusVisible])
  const rendered: React.ReactNode[] = []
  let renderedUpTo = 0
  for (const row of rows) {
    const node = rowNodes[row.index]
    if (node === undefined) {
      continue
    }
    if (row.start > renderedUpTo) {
      rendered.push(
        <SpacerRow
          key={`${SPACER_ROW_PREFIX}${row.index}`}
          columnCount={columnCount}
          height={row.start - renderedUpTo}
        />,
      )
    }
    rendered.push(
      <MemoizedBodyRowView
        key={node.key}
        node={node}
        view={view}
        virtualIndex={row.index}
        measureRow={measureRow}
        onFocusWithin={holdRow}
        onBlurWithin={releaseRow}
      />,
    )
    renderedUpTo = Math.max(renderedUpTo, row.end)
  }
  if (totalSize > renderedUpTo) {
    rendered.push(
      <SpacerRow
        key={SPACER_ROW_PREFIX}
        columnCount={columnCount}
        height={totalSize - renderedUpTo}
      />,
    )
  }
  return (
    <tbody {...rowGroupProps} ref={bodyRef}>
      {rendered}
    </tbody>
  )
}

function ExpandButton({
  isExpanded,
  controls,
  onToggle,
  showLabel,
}: {
  isExpanded: boolean
  controls: string
  onToggle: () => void
  showLabel: boolean
}) {
  const { t } = useTranslation("shared-module")
  const label = isExpanded ? t("table.collapseRow") : t("table.expandRow")
  return (
    <button
      // Only while expanded: the detail row it names is not in the document until then, and a
      // dangling target is worse than none.
      aria-controls={isExpanded ? controls : undefined}
      aria-expanded={isExpanded}
      aria-label={label}
      className={iconButtonCss}
      data-table-expand="true"
      onClick={onToggle}
      type="button"
    >
      <span className={expandIconCss} data-expanded={isExpanded ? "true" : "false"}>
        <ChevronIcon direction={CHEVRON_RIGHT} />
      </span>
      {showLabel ? (
        <span aria-hidden="true" className={expandLabelCss} data-table-expand-label="true">
          {label}
        </span>
      ) : null}
    </button>
  )
}

function GroupStub({
  group,
  count,
  onExpand,
}: {
  group: TableRowGroup
  count: number
  onExpand: () => void
}) {
  const { t } = useTranslation("shared-module")
  return (
    <button className={groupStubButtonCss} onClick={onExpand} type="button">
      <ChevronIcon direction={CHEVRON_RIGHT} />
      <span>{group.collapsedSummary ?? t("table.groupRowCount", { count })}</span>
      <span className={groupStubActionCss}>{group.expandLabel ?? t("table.showGroupRows")}</span>
    </button>
  )
}

/**
 * Data table rendered as an ARIA grid: one tab stop, with arrow keys moving between cells.
 * TanStack Table builds the rows (sorting, grouping, expansion, filtering, paging and selection);
 * columns are TanStack column definitions with `TableColumnMeta` for layout.
 *
 * @example
 * const columnHelper = createTableColumnHelper<User>()
 * const columns = [
 *   columnHelper.accessor("name", { header: t("name"), enableSorting: true, meta: { grow: true } }),
 *   columnHelper.display({
 *     id: "open",
 *     header: t("open"),
 *     cell: ({ row }) => <Link href={userHref(row.original)}>{t("open")}</Link>,
 *   }),
 * ]
 * <Table caption={t("users")} columns={columns} rows={users} rowKey={(user) => user.id} />
 */
export function Table<Row extends RowData>({
  columns,
  rows,
  rowKey,
  caption,
  showCaption = false,
  labelledBy,
  rowGroup,
  collapsedGroupKeys,
  defaultCollapsedGroupKeys,
  onCollapsedGroupKeysChange,
  expandableRow,
  defaultExpandedRowKeys,
  expandedRowKeys,
  expandOnRowPress = false,
  rowStatusIcon,
  selection,
  sorting: sortingProp,
  defaultSorting,
  onSortingChange,
  manualSorting = false,
  columnVisibility,
  globalFilter,
  columnFilters,
  pagination,
  useRowVirtualizer,
  emptyState,
  overflowCue = true,
  stickyFirstColumn = false,
  responsive,
  rowHover = true,
  className,
  "data-testid": dataTestId,
}: TableProps<Row>) {
  const { t } = useTranslation("shared-module")
  const idPrefix = useId()
  const captionId = `${idPrefix}-caption`
  const gridRef = useRef<HTMLTableElement>(null)
  const [overflow, setOverflow] = useState({ start: false, end: false })
  const updateOverflow = useCallback(
    (next: { start: boolean; end: boolean }) =>
      setOverflow((previous) =>
        previous.start === next.start && previous.end === next.end ? previous : next,
      ),
    [],
  )

  const [sorting, setSorting] = useControllableState<SortingState>({
    value: sortingProp,
    defaultValue: defaultSorting ?? [],
    onChange: onSortingChange,
  })
  const controlledCollapsedGroups = useMemo(
    () => (collapsedGroupKeys === undefined ? undefined : new Set(collapsedGroupKeys)),
    [collapsedGroupKeys],
  )
  const [collapsedGroups, setCollapsedGroups] = useControllableState<ReadonlySet<string>>({
    value: controlledCollapsedGroups,
    defaultValue: new Set(defaultCollapsedGroupKeys ?? []),
    onChange:
      onCollapsedGroupKeysChange === undefined
        ? undefined
        : (next) => onCollapsedGroupKeysChange(new Set(next)),
  })
  // Keyed like the selection, not by row index: the rows under a paged or re-sorted table are not
  // the ones an index pointed at, and an expanded index would open a different row's detail.
  const [uncontrolledExpandedRowIds, setExpandedRowIds] = useState<ReadonlySet<string>>(
    () => new Set([...(defaultExpandedRowKeys ?? [])].map(String)),
  )
  const isExpansionControlled = expandedRowKeys !== undefined
  const controlledExpandedRowIds = useMemo(
    () => (expandedRowKeys === undefined ? undefined : new Set([...expandedRowKeys].map(String))),
    [expandedRowKeys],
  )
  const expandedRowIds = controlledExpandedRowIds ?? uncontrolledExpandedRowIds
  const [paginationState, setPaginationState] = useState<PaginationState>(() => ({
    pageIndex: 0,
    pageSize: pagination?.pageSize ?? Number.POSITIVE_INFINITY,
  }))

  const groupsByKey = useMemo(() => {
    const groups = new Map<string, TableRowGroup>()
    if (rowGroup !== undefined) {
      for (const row of rows) {
        const group = rowGroup(row)
        if (!groups.has(group.key)) {
          groups.set(group.key, group)
        }
      }
    }
    return groups
  }, [rowGroup, rows])

  const allColumns = useMemo<TableColumnDef<Row>[]>(
    () =>
      rowGroup === undefined
        ? columns
        : [
            ...columns,
            {
              id: GROUP_COLUMN_ID,
              accessorFn: (row: Row) => rowGroup(row).key,
              enableGlobalFilter: false,
            },
          ],
    [columns, rowGroup],
  )

  const expanded = useMemo<ExpandedState>(() => {
    const record: Record<string, boolean> = {}
    for (const key of groupsByKey.keys()) {
      if (!collapsedGroups.has(key)) {
        record[`${GROUP_ROW_PREFIX}${key}`] = true
      }
    }
    for (const id of expandedRowIds) {
      record[id] = true
    }
    return record
  }, [collapsedGroups, expandedRowIds, groupsByKey])

  const selectedKeys = useMemo(
    () => new Set(selection?.selectedKeys ?? []),
    [selection?.selectedKeys],
  )
  const rowSelection = useMemo<RowSelectionState>(
    () => Object.fromEntries([...selectedKeys].map((key) => [key, true])),
    [selectedKeys],
  )
  const visibility = useMemo<ColumnVisibilityState>(
    () =>
      rowGroup === undefined
        ? { ...columnVisibility }
        : { ...columnVisibility, [GROUP_COLUMN_ID]: false },
    [columnVisibility, rowGroup],
  )
  const grouping = useMemo(() => (rowGroup === undefined ? [] : [GROUP_COLUMN_ID]), [rowGroup])
  const tableState = useMemo(
    () => ({
      sorting,
      columnVisibility: visibility,
      columnFilters: columnFilters ?? [],
      globalFilter: globalFilter ?? "",
      grouping,
      expanded,
      pagination: paginationState,
      rowSelection,
    }),
    [
      columnFilters,
      expanded,
      globalFilter,
      grouping,
      paginationState,
      rowSelection,
      sorting,
      visibility,
    ],
  )

  const renderCell = useStableCellRenderer()

  const table = useTanStackTable({
    features,
    columns: allColumns,
    data: rows,
    getRowId: (row, index) => String(rowKey(row, index)),
    state: tableState,
    onSortingChange: setSorting,
    onPaginationChange: setPaginationState,
    onExpandedChange: (updater) => {
      const next = functionalUpdate(updater, expanded)
      const isExpanded = (id: string) => next === true || next[id] === true
      if (next !== true && !isExpansionControlled) {
        setExpandedRowIds(
          new Set(
            Object.keys(next).filter((id) => next[id] === true && !id.startsWith(GROUP_ROW_PREFIX)),
          ),
        )
      }
      const nextCollapsed = new Set(
        [...groupsByKey.keys()].filter((key) => !isExpanded(`${GROUP_ROW_PREFIX}${key}`)),
      )
      const hasChanged =
        nextCollapsed.size !== collapsedGroups.size ||
        [...nextCollapsed].some((key) => !collapsedGroups.has(key))
      if (hasChanged) {
        setCollapsedGroups(nextCollapsed)
      }
    },
    onRowSelectionChange: (updater) => {
      const next = functionalUpdate(updater, rowSelection)
      selection?.onChange(new Set(Object.keys(next).filter((key) => next[key] === true)))
    },
    manualSorting,
    manualPagination: pagination === undefined,
    paginateExpandedRows: true,
    autoResetExpanded: false,
    autoResetPageIndex: false,
    enableSortingRemoval: false,
    groupedColumnMode: false,
    defaultColumn: { enableSorting: false },
    getRowCanExpand: (row) =>
      row.getIsGrouped() || (expandableRow?.(row.original) ?? null) !== null,
    enableRowSelection: (row) =>
      !row.getIsGrouped() && (selection?.isRowSelectable?.(row.original) ?? true),
  })

  const pageCount = pagination === undefined ? 1 : Math.max(table.getPageCount(), 1)
  useEffect(() => {
    if (paginationState.pageIndex > pageCount - 1) {
      setPaginationState((previous) => ({ ...previous, pageIndex: pageCount - 1 }))
    }
  }, [pageCount, paginationState.pageIndex])

  const isStacking = responsive === "stack"
  const hasSelection = selection !== undefined
  const isSingleSelection = selection?.mode === SELECTION_SINGLE
  const hasExpandable = expandableRow !== undefined
  const hasExpandToggle = hasExpandable && !isExpansionControlled
  const controlColumnCount = (hasSelection ? 1 : 0) + (hasExpandToggle ? 1 : 0)
  const leafColumns = table.getVisibleLeafColumns()
  const totalColumnCount = leafColumns.length + controlColumnCount

  const headerContent = new Map<string, React.ReactNode>()
  for (const header of table.getFlatHeaders()) {
    if (!header.isPlaceholder && !headerContent.has(header.column.id)) {
      headerContent.set(
        header.column.id,
        flexRender(header.column.columnDef.header, header.getContext()),
      )
    }
  }
  const leafHeaders = new Map(table.getLeafHeaders().map((header) => [header.column.id, header]))

  const metas = leafColumns.map((column) => column.columnDef.meta)
  const isFixedLayout = metas.some((meta) => meta?.width !== undefined)
  const growWeights = metas.map((meta) => growWeightOf(meta))
  const totalGrowWeight = growWeights.reduce((sum, weight) => sum + weight, 0)
  const hasUnevenGrowth = new Set(growWeights.filter((weight) => weight > 0)).size > 1
  const explicitWidths = metas.flatMap((meta) =>
    meta?.width === undefined ? [] : [cssLength(meta.width)],
  )
  const isSized = isFixedLayout || totalGrowWeight > 0 || controlColumnCount > 0

  const colFor = (meta: TableColumnMeta | undefined, columnIndex: number): string | undefined => {
    if (meta?.width !== undefined) {
      return widthCss(cssLength(meta.width))
    }
    const weight = growWeights[columnIndex] ?? 0
    if (weight === 0) {
      return undefined
    }
    if (isFixedLayout) {
      // A fixed layout already hands the leftover to the `auto` columns in equal parts, so the
      // weights only need spelling out when they differ.
      return hasUnevenGrowth
        ? widthCss(
            `calc((100% - (${explicitWidths.join(" + ")})) * ${weight} / ${totalGrowWeight})`,
          )
        : growFixedCss
    }
    const share = Number(((weight / totalGrowWeight) * 100).toFixed(4))
    return widthCss(`${share}%`)
  }

  // One class per column rather than per cell: a long table computes these once, not once a row.
  const columnViews = new Map<Key, ColumnView>()
  const colClassById = new Map<string, string | undefined>()
  leafColumns.forEach((column, columnIndex) => {
    const meta = column.columnDef.meta
    colClassById.set(column.id, colFor(meta, columnIndex))
    columnViews.set(column.id, {
      cellClass: cx(
        isFixedLayout || meta?.minWidth === undefined ? undefined : minWidthCss(meta.minWidth),
        wrapFor(meta),
        meta?.breakAnywhere ? breakAnywhereCss : undefined,
        meta?.align === undefined ? undefined : alignCss[meta.align],
      ),
      header: headerContent.get(column.id),
    })
  })

  const stickyClassAt = (precedingControlColumns: number) =>
    cx(
      stickyCellCss,
      stickyOffsetCss(stickyOffsetFor(precedingControlColumns)),
      overflow.start && stickyCellScrolledCss,
    )
  const stickyByColumn = new Map<Key, string>()
  if (stickyFirstColumn) {
    if (hasSelection) {
      stickyByColumn.set(SELECT_COLUMN_ID, stickyClassAt(0))
    }
    if (hasExpandToggle) {
      stickyByColumn.set(EXPAND_COLUMN_ID, stickyClassAt(hasSelection ? 1 : 0))
    }
    const firstColumn = leafColumns[0]
    if (firstColumn !== undefined) {
      stickyByColumn.set(firstColumn.id, stickyClassAt(controlColumnCount))
    }
  }

  type ColumnElement = React.ReactElement<ColumnProps<Row>>

  const rowHeaderColumnId =
    leafColumns.find((column) => column.columnDef.meta?.isRowHeader === true)?.id ??
    leafColumns[0]?.id

  const toAriaColumn = (column: Column<TableFeatures, Row>): ColumnElement | null => {
    if (column.columns.length > 0) {
      const children = column.columns
        .map((child) => toAriaColumn(child))
        .filter((child): child is ColumnElement => child !== null)
      if (children.length === 0) {
        return null
      }
      return (
        <AriaColumn key={column.id} title={headerContent.get(column.id)}>
          {children}
        </AriaColumn>
      )
    }
    if (!column.getIsVisible()) {
      return null
    }
    return (
      <AriaColumn
        // TanStack's getCanSort needs an accessor; a caller sorting the rows itself needs none.
        allowsSorting={
          column.getCanSort() || (manualSorting && column.columnDef.enableSorting === true)
        }
        isRowHeader={column.id === rowHeaderColumnId}
        key={column.id}
      >
        {headerContent.get(column.id)}
      </AriaColumn>
    )
  }

  const ariaColumns: ColumnElement[] = []
  if (isSingleSelection) {
    ariaColumns.push(
      <AriaColumn key={SELECT_COLUMN_ID} textValue={t("table.pickColumn")}>
        <VisuallyHidden elementType={SPAN_ELEMENT}>{t("table.pickColumn")}</VisuallyHidden>
      </AriaColumn>,
    )
  } else if (hasSelection) {
    const selectAllLabel = selection.selectAllLabel ?? t("table.selectAllRows")
    ariaColumns.push(
      <AriaColumn key={SELECT_COLUMN_ID} textValue={selectAllLabel}>
        <SelectAllCheckbox label={selectAllLabel} />
      </AriaColumn>,
    )
  }
  if (hasExpandToggle) {
    ariaColumns.push(
      <AriaColumn key={EXPAND_COLUMN_ID} textValue={t("table.detailsColumn")}>
        <VisuallyHidden elementType={SPAN_ELEMENT}>{t("table.detailsColumn")}</VisuallyHidden>
      </AriaColumn>,
    )
  }
  for (const column of table.getAllColumns()) {
    const element = toAriaColumn(column)
    if (element !== null) {
      ariaColumns.push(element)
    }
  }

  const rowViews = new Map<Key, RowView>()
  const ariaRows: React.ReactElement<RowProps<Row>>[] = []
  const disabledKeys = new Set<Key>()
  const selectableIdsOnPage: string[] = []
  const dataIdsOnPage = new Set<string>()
  const modelRows = table.getRowModel().rows

  const pushFullWidthRow = (
    key: string,
    kind: RowKind,
    content: React.ReactNode,
    cellId?: string,
  ) => {
    rowViews.set(key, { kind })
    disabledKeys.add(key)
    ariaRows.push(
      <AriaRow key={key} textValue="">
        <AriaCell colSpan={totalColumnCount} key={`${key}::cell`} {...{ id: cellId }}>
          {content}
        </AriaCell>
      </AriaRow>,
    )
  }

  const dataCellsFor = (row: TanStackRow<TableFeatures, Row>, detailId: string) => {
    const cells: React.ReactElement<CellProps>[] = []
    if (hasSelection) {
      cells.push(
        <AriaCell key={`${row.id}::${SELECT_COLUMN_ID}`}>
          <RowCheckbox
            isRadio={isSingleSelection}
            label={selection.rowLabel?.(row.original)}
            rowKey={row.id}
          />
        </AriaCell>,
      )
    }
    if (hasExpandToggle) {
      cells.push(
        <AriaCell key={`${row.id}::${EXPAND_COLUMN_ID}`}>
          {row.getCanExpand() ? (
            <ExpandButton
              controls={detailId}
              isExpanded={row.getIsExpanded()}
              onToggle={() => row.toggleExpanded()}
              showLabel={isStacking}
            />
          ) : null}
        </AriaCell>,
      )
    }
    row.getVisibleCells().forEach((cell, cellIndex) => {
      let content = renderCell(cell.column.id, cell.column.columnDef.cell, cell.getContext())
      if (cellIndex === 0 && rowStatusIcon !== undefined) {
        content = (
          <span className={statusCellContentCss}>
            <span className={statusIconSlotCss}>{rowStatusIcon(row.original)}</span>
            <span>{content}</span>
          </span>
        )
      }
      cells.push(<AriaCell key={`${row.id}::${cell.column.id}`}>{content}</AriaCell>)
    })
    return cells
  }

  modelRows.forEach((row, rowIndex) => {
    if (row.getIsGrouped()) {
      const groupKey = String(row.groupingValue)
      const group = groupsByKey.get(groupKey) ?? { key: groupKey, label: groupKey }
      if (row.getIsExpanded()) {
        pushFullWidthRow(row.id, ROW_GROUP, group.label)
      } else {
        pushFullWidthRow(
          `${STUB_ROW_PREFIX}${groupKey}`,
          ROW_STUB,
          <GroupStub
            count={row.subRows.length}
            group={group}
            onExpand={() => row.toggleExpanded(true)}
          />,
        )
      }
      return
    }

    const detailId = `${idPrefix}-detail-${rowIndex}`
    const canExpand = hasExpandable && row.getCanExpand()
    dataIdsOnPage.add(row.id)
    if (row.getCanSelect()) {
      selectableIdsOnPage.push(row.id)
    } else {
      disabledKeys.add(row.id)
    }
    rowViews.set(row.id, {
      kind: ROW_DATA,
      ...includeIf(expandOnRowPress && hasExpandToggle && canExpand, {
        toggleExpanded: () => row.toggleExpanded(),
      }),
      ...includeIf(isSingleSelection && row.getCanSelect(), { isPickable: true }),
    })
    ariaRows.push(
      <AriaRow key={row.id} textValue="">
        {dataCellsFor(row, detailId)}
      </AriaRow>,
    )
    if (canExpand && row.getIsExpanded()) {
      pushFullWidthRow(
        `${DETAIL_ROW_PREFIX}${row.id}`,
        ROW_DETAIL,
        expandableRow?.(row.original),
        detailId,
      )
    }
  })

  const resolvedEmptyState = emptyState === undefined ? t("table.noRows") : emptyState
  if (modelRows.length === 0 && resolvedEmptyState !== null) {
    pushFullWidthRow(EMPTY_ROW_KEY, ROW_EMPTY, resolvedEmptyState)
  }

  if (leafColumns.some((column) => column.columnDef.footer !== undefined)) {
    rowViews.set(FOOTER_ROW_KEY, { kind: ROW_FOOTER })
    disabledKeys.add(FOOTER_ROW_KEY)
    const footerCells: React.ReactElement<CellProps>[] = []
    for (let index = 0; index < controlColumnCount; index++) {
      footerCells.push(<AriaCell key={`${FOOTER_ROW_KEY}::control-${index}`}>{null}</AriaCell>)
    }
    for (const column of leafColumns) {
      const header = leafHeaders.get(column.id)
      footerCells.push(
        <AriaCell key={`${FOOTER_ROW_KEY}::${column.id}`}>
          {column.columnDef.footer === undefined || header === undefined
            ? null
            : flexRender(column.columnDef.footer, header.getContext())}
        </AriaCell>,
      )
    }
    ariaRows.push(
      <AriaRow key={FOOTER_ROW_KEY} textValue="">
        {footerCells}
      </AriaRow>,
    )
  }

  // React Aria only sees the rows on screen; picks on other pages stay with the caller.
  const ariaSelectedKeys = new Set([...dataIdsOnPage].filter((id) => selectedKeys.has(id)))

  const handleSelectionChange = (keys: Selection) => {
    if (isSingleSelection) {
      const picked = keys === "all" ? undefined : [...keys].map(String)[0]
      table.setRowSelection(picked === undefined ? {} : { [picked]: true })
      return
    }
    const pickedOnPage =
      keys === "all"
        ? selectableIdsOnPage
        : [...keys].map(String).filter((key) => dataIdsOnPage.has(key))
    const next = new Set([...selectedKeys].filter((key) => !dataIdsOnPage.has(key)))
    for (const key of pickedOnPage) {
      next.add(key)
    }
    table.setRowSelection(Object.fromEntries([...next].map((key) => [key, true])))
  }

  const firstSort = sorting[0]
  const sortDescriptor: SortDescriptor | undefined =
    firstSort === undefined
      ? undefined
      : { column: firstSort.id, direction: firstSort.desc ? "descending" : "ascending" }

  const state = useTableState<Row>({
    children: [
      <AriaTableHeader key="header">{ariaColumns}</AriaTableHeader>,
      <AriaTableBody key="body">{ariaRows}</AriaTableBody>,
    ],
    selectionMode: isSingleSelection
      ? SELECTION_SINGLE
      : hasSelection
        ? SELECTION_MULTIPLE
        : SELECTION_NONE,
    selectionBehavior: SELECTION_BEHAVIOR_TOGGLE,
    disallowEmptySelection: isSingleSelection,
    selectedKeys: ariaSelectedKeys,
    onSelectionChange: handleSelectionChange,
    disabledKeys,
    disabledBehavior: DISABLED_BEHAVIOR_SELECTION,
    ...(sortDescriptor === undefined ? {} : { sortDescriptor }),
    onSortChange: (descriptor) =>
      setSorting([{ id: String(descriptor.column), desc: descriptor.direction === "descending" }]),
  })

  const bodyNodes = [...state.collection.body.childNodes]
  const footerNode = bodyNodes.find((node) => node.key === FOOTER_ROW_KEY)
  const rowNodes = bodyNodes.filter((node) => node.key !== FOOTER_ROW_KEY)
  const isVirtualized =
    useRowVirtualizer !== undefined &&
    rowNodes.length > 0 &&
    rowNodes.every((node) => rowViews.get(node.key)?.kind === ROW_DATA)
  // Focus may be on a cell, whose row is what has to stay rendered.
  const focusedKey = state.selectionManager.isFocused ? state.selectionManager.focusedKey : null
  const focusedNode = focusedKey === null ? null : state.collection.getItem(focusedKey)
  const focusedRowKey =
    (focusedNode?.type === "cell" ? focusedNode.parentKey : focusedNode?.key) ?? null

  const { gridProps } = useTable(
    {
      "aria-labelledby": labelledBy ?? captionId,
      isVirtualized,
      disallowTypeAhead: true,
      escapeKeyBehavior: ESCAPE_KEY_BEHAVIOR_NONE,
    },
    state,
    gridRef,
  )
  const { rowGroupProps } = useTableRowGroup()

  const view: TableView = {
    rows: rowViews,
    columns: columnViews,
    stickyClassFor: (columnKey) => stickyByColumn.get(columnKey),
    isStacking,
    detailInsetColumns: isExpansionControlled ? controlColumnCount : 0,
  }

  const prePaginatedRowCount = table.getPrePaginatedRowModel().rows.length

  return (
    <TableStateContext.Provider value={state as TableState<unknown>}>
      <div className={cx(frameCss, isStacking && stackCss, className)} data-testid={dataTestId}>
        <ScrollRegion
          className={scrollCss}
          labelledBy={labelledBy ?? captionId}
          onOverflowChange={overflowCue || stickyFirstColumn ? updateOverflow : undefined}
        >
          <table
            {...withoutTextEntryNavigation(gridProps)}
            className={cx(tableCss, isFixedLayout && tableFixedCss, rowHover && rowHoverCss)}
            ref={gridRef}
          >
            {labelledBy !== undefined ? null : showCaption ? (
              <caption className={captionCss} id={captionId}>
                {caption}
              </caption>
            ) : (
              // oxlint-disable-next-line i18next/no-literal-string -- element name, not user-facing text
              <VisuallyHidden elementType="caption" id={captionId}>
                {caption}
              </VisuallyHidden>
            )}
            {isSized ? (
              <colgroup>
                {hasSelection ? <col className={controlColumnWidthCss} /> : null}
                {hasExpandToggle ? <col className={controlColumnWidthCss} /> : null}
                {leafColumns.map((column) => (
                  <col className={colClassById.get(column.id)} key={column.id} />
                ))}
              </colgroup>
            ) : null}
            <thead {...rowGroupProps}>
              {state.collection.headerRows.map((headerRow) => (
                <HeaderRowView key={headerRow.key} node={headerRow}>
                  {[...headerRow.childNodes].map((columnNode) =>
                    columnNode.type === "placeholder" ? (
                      <PlaceholderHeaderView key={columnNode.key} node={columnNode} />
                    ) : (
                      <ColumnHeaderView key={columnNode.key} node={columnNode} view={view} />
                    ),
                  )}
                </HeaderRowView>
              ))}
            </thead>
            {isVirtualized && useRowVirtualizer !== undefined ? (
              <VirtualTableBody
                rowGroupProps={rowGroupProps}
                rowNodes={rowNodes}
                view={view}
                columnCount={totalColumnCount}
                focusedRowKey={focusedRowKey}
                useRowVirtualizer={useRowVirtualizer}
              />
            ) : (
              <tbody {...rowGroupProps}>
                {rowNodes.map((node) => (
                  <BodyRowView key={node.key} node={node} view={view} />
                ))}
              </tbody>
            )}
            {footerNode === undefined ? null : (
              <tfoot {...rowGroupProps}>
                <BodyRowView node={footerNode} view={view} />
              </tfoot>
            )}
          </table>
        </ScrollRegion>
        {overflowCue ? (
          <>
            <span
              aria-hidden="true"
              className={cx(
                overflowMaskCss,
                overflowMaskStartCss,
                overflow.start && overflowMaskVisibleCss,
              )}
            />
            <span
              aria-hidden="true"
              className={cx(
                overflowMaskCss,
                overflowMaskEndCss,
                overflow.end && overflowMaskVisibleCss,
              )}
            />
          </>
        ) : null}
        {pagination === undefined || prePaginatedRowCount === 0 ? null : (
          <Pagination
            className={paginationCss}
            itemsPerPage={paginationState.pageSize}
            onPageChange={(page) => table.setPageIndex(page - 1)}
            page={paginationState.pageIndex + 1}
            totalItems={prePaginatedRowCount}
            totalPages={pageCount}
            {...(pagination.pageSizeOptions === undefined
              ? {}
              : {
                  itemsPerPageOptions: pagination.pageSizeOptions,
                  onItemsPerPageChange: (size: number) =>
                    setPaginationState({ pageIndex: 0, pageSize: size }),
                })}
          />
        )}
      </div>
    </TableStateContext.Provider>
  )
}
