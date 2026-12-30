"use client"

import type { Meta, StoryObj } from "@storybook/react-vite"

import { Button, Card, EmptyState, EmptyValue, Table } from "../../src/shared-module/components"

const meta = {
  title: "Components/EmptyState",
  component: EmptyState,
  args: {
    title: "No certificates yet",
    hint: "A certificate appears here when you complete a course that gives one.",
  },
} satisfies Meta<typeof EmptyState>

export default meta

type Story = StoryObj<typeof meta>

export const Playground = {} satisfies Story

export const WithAction = {
  args: {
    title: "No courses match the filters",
    hint: undefined,
    action: <Button variant="secondary">Clear filters</Button>,
  },
} satisfies Story

export const InACard = {
  render: (args) => (
    <Card title="Certificates">
      <EmptyState {...args} />
    </Card>
  ),
} satisfies Story

interface CourseRow {
  name: string
  grade: string | null
}

const COURSES: CourseRow[] = [
  { name: "Databases", grade: "5" },
  { name: "Full Stack Open", grade: null },
]

/** One missing value is an `EmptyValue`, not an `EmptyState`. `Table` renders it for empty cells. */
export const EmptyValueInsteadOfEmptyState = {
  render: () => (
    <>
      <p>
        Student number: <EmptyValue label="Not linked" />
      </p>
      <Table
        caption="Completed courses"
        rows={COURSES}
        rowKey={(row) => row.name}
        columns={[
          { id: "course", header: "Course", cell: ({ row }) => row.original.name },
          {
            id: "grade",
            header: "Grade",
            cell: ({ row }) => row.original.grade,
            meta: { emptyLabel: "No grade" },
          },
        ]}
      />
    </>
  ),
} satisfies Story
