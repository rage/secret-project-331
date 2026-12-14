"use client"

import { css } from "@emotion/css"
import type { Meta, StoryObj } from "@storybook/react-vite"
import { useState } from "react"

import { Badge, Table, type TableProps } from "../../src/shared-module/components"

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

// Storybook collapses a union of props to never; the stories all name the table by caption.
type CaptionedTableProps = Extract<TableProps<Registration>, { caption: React.ReactNode }>

const meta: Meta<CaptionedTableProps> = {
  title: "Components/Table",
  component: Table,
  parameters: {
    docs: {
      description: {
        component:
          'Presentational table. Columns declare their own sizing: `width` (which switches the table to a fixed layout), `minWidth`, `grow` and `nowrap`. `density="compact"` is for operator tables, and `emptyState` fills the body when there are no rows.',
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
    columns: [
      { header: "Student", cell: (row: Registration) => row.student },
      { header: "Course", cell: (row: Registration) => row.course },
      { header: "State", cell: (row: Registration) => row.state },
      { header: "Updated", cell: (row: Registration) => row.updated },
    ],
  },
  render: (args) => (
    <div className={wrapCss}>
      <Table {...args} />
    </div>
  ),
} satisfies Story

export const SizedColumns = {
  args: {
    ...Default.args,
    columns: [
      { header: "Student", cell: (row: Registration) => row.student, minWidth: "10rem" },
      { header: "Course", cell: (row: Registration) => row.course, grow: true },
      {
        header: "State",
        cell: (row: Registration) => (
          <Badge tone={row.state === "Failed" ? "danger" : "success"} size="compact">
            {row.state}
          </Badge>
        ),
        nowrap: true,
      },
      { header: "Updated", cell: (row: Registration) => row.updated, nowrap: true, align: "end" },
    ],
  },
  render: Default.render,
} satisfies Story

export const Compact = {
  args: { ...SizedColumns.args, density: "compact" },
  render: Default.render,
} satisfies Story

export const Empty = {
  args: { ...Default.args, rows: [], emptyState: "No registrations on this course yet." },
  render: Default.render,
} satisfies Story

export const ExpandableRows = {
  args: {
    ...Default.args,
    expandableRow: (row: Registration) => `Registration ${row.id} was last updated ${row.updated}.`,
    expandLabel: (row: Registration) => `Show details for ${row.student}`,
    defaultExpandedKeys: ["2"],
  },
  render: Default.render,
} satisfies Story

const ControlledExpansionTable = (args: CaptionedTableProps) => {
  const [expandedKeys, setExpandedKeys] = useState<Set<string>>(() => new Set(["1"]))
  return (
    <div className={wrapCss}>
      <p>Open rows: {[...expandedKeys].join(", ") || "none"}</p>
      <Table {...args} expandedKeys={expandedKeys} onExpandedChange={setExpandedKeys} />
    </div>
  )
}

export const ControlledExpansion = {
  args: ExpandableRows.args,
  render: (args) => <ControlledExpansionTable {...args} />,
} satisfies Story

export const EmptyCells = {
  args: {
    ...Default.args,
    columns: [
      { header: "Student", cell: (row: Registration) => row.student },
      {
        header: "Certificate",
        cell: (row: Registration) => (row.id === "1" ? "Generated" : null),
        emptyLabel: "No certificate",
      },
      { header: "Grade", cell: () => null },
    ],
  },
  render: Default.render,
} satisfies Story
