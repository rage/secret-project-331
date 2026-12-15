"use client"

import { css } from "@emotion/css"
import type { Meta, StoryObj } from "@storybook/react-vite"

import {
  Badge,
  createTableColumnHelper,
  Table,
  type TableColumnDef,
  type TableProps,
} from "../../src/shared-module/components"

interface Registration {
  id: string
  student: string
  course: string
  state: string
  updated: string
}

const rows: Registration[] = [
  {
    id: "1",
    student: "Aino Virtanen",
    course: "Credit registration import outcomes, Module CRS-IMPORT-103",
    state: "Registered",
    updated: "6 Sep 09:51",
  },
  {
    id: "2",
    student: "Björn Lindqvist",
    course: "Introduction to Programming, Part 1",
    state: "Failed",
    updated: "6 Sep 08:12",
  },
]

const wrapCss = css`
  max-width: 720px;
`

const columnHelper = createTableColumnHelper<Registration>()

const plainColumns: TableColumnDef<Registration>[] = [
  columnHelper.accessor("student", { header: "Student" }),
  columnHelper.accessor("course", { header: "Course" }),
  columnHelper.accessor("state", { header: "State" }),
  columnHelper.accessor("updated", { header: "Updated" }),
]

const sizedColumns: TableColumnDef<Registration>[] = [
  columnHelper.accessor("student", {
    header: "Student",
    enableSorting: true,
    meta: { minWidth: "10rem" },
  }),
  columnHelper.accessor("course", { header: "Course", enableSorting: true, meta: { grow: true } }),
  columnHelper.accessor("state", {
    header: "State",
    meta: { nowrap: true },
    cell: ({ getValue }) => (
      <Badge tone={getValue() === "Failed" ? "danger" : "success"} size="compact">
        {getValue()}
      </Badge>
    ),
  }),
  columnHelper.accessor("updated", { header: "Updated", meta: { nowrap: true, align: "end" } }),
]

// Storybook collapses a union of props to never; the stories all name the table by caption.
type CaptionedTableProps = Extract<TableProps<Registration>, { caption: React.ReactNode }>

const meta: Meta<CaptionedTableProps> = {
  title: "Components/Table",
  component: Table,
  parameters: {
    docs: {
      description: {
        component:
          "Data table on TanStack column definitions. Columns declare their sizing in `meta`: `width` (which switches the table to a fixed layout), `minWidth`, `grow` and `nowrap`. A column with `enableSorting` sorts from its header, and `emptyState` fills the body when there are no rows.",
      },
    },
  },
}

export default meta

type Story = StoryObj<typeof meta>

export const Default = {
  args: {
    caption: "Registrations",
    rows,
    rowKey: (row: Registration) => row.id,
    columns: plainColumns,
  },
  render: (args) => (
    <div className={wrapCss}>
      <Table {...args} />
    </div>
  ),
} satisfies Story

export const SizedColumns = {
  args: { ...Default.args, columns: sizedColumns },
  render: Default.render,
} satisfies Story

export const Sorted = {
  args: { ...SizedColumns.args, defaultSorting: [{ id: "student", desc: true }] },
  render: Default.render,
} satisfies Story

export const Empty = {
  args: { ...Default.args, rows: [], emptyState: "No registrations on this course yet." },
  render: Default.render,
} satisfies Story
