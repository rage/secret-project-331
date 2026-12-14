"use client"

import type { Meta, StoryObj } from "@storybook/react-vite"

import { StatTile, StatTileList } from "../../src/shared-module/components"

const meta = {
  title: "Components/StatTile",
  component: StatTile,
  args: {
    label: "Enrolled courses",
    value: 7,
  },
} satisfies Meta<typeof StatTile>

export default meta

type Story = StoryObj<typeof meta>

export const Playground = {} satisfies Story

export const Row = {
  render: () => (
    <StatTileList ariaLabel="Study overview">
      <StatTile label="Enrolled courses" value={7} ariaLabel="Enrolled courses: 7" />
      <StatTile label="Currently active" value={2} ariaLabel="Currently active: 2" />
      <StatTile label="Completions" value={11} ariaLabel="Completions: 11" />
      <StatTile
        label="Awaiting review"
        value={3}
        alertWhenNonZero
        ariaLabel="Awaiting review: 3"
        href="#completion-review"
      />
    </StatTileList>
  ),
} satisfies Story

export const UnevenLabels = {
  render: () => (
    <StatTileList ariaLabel="Account linking" maxColumns={3}>
      <StatTile label="Linked" value={48} />
      <StatTile label="Numbers claimed from a mailed link" value={22} />
      <StatTile label="Sending failed" value={4} alertWhenNonZero />
    </StatTileList>
  ),
} satisfies Story

export const WithHints = {
  render: () => (
    <StatTileList ariaLabel="Overview" maxColumns={3}>
      <StatTile
        label="Completed courses"
        value={7}
        hint="2 in the last 12 months"
        href="#completed"
      />
      <StatTile label="Credits" value={35} hint="ECTS registered" href="#credits" />
      <StatTile label="Certificates" value={3} hint="1 not generated yet" />
    </StatTileList>
  ),
} satisfies Story
