"use client"

import { css } from "@emotion/css"
import type { Meta, StoryObj } from "@storybook/react-vite"

import { MiniBarChart, type MiniBarChartBar } from "../../src/shared-module/components"

const wrapCss = css`
  max-width: 560px;
`

const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun"]
const WEEKLY_ANSWERS = [
  0, 3, 8, 12, 5, 0, 0, 14, 22, 9, 4, 11, 17, 6, 0, 2, 9, 13, 24, 18, 7, 3, 0, 5, 10, 16,
]

const bars: MiniBarChartBar[] = WEEKLY_ANSWERS.map((value, index) => ({
  key: `week-${index + 1}`,
  label: `Week ${index + 1}`,
  value,
  valueLabel: value === 1 ? "1 answer" : `${value} answers`,
  ...(index % 5 === 0 ? { tick: MONTHS[index / 5] ?? "" } : {}),
}))

const meta = {
  title: "Components/MiniBarChart",
  component: MiniBarChart,
  args: {
    bars,
    label: "Answers per week",
    labelHeader: "Week",
    valueHeader: "Answers",
    summary: "218 answers in 26 weeks, most in week 19.",
  },
  render: (args) => (
    <div className={wrapCss}>
      <MiniBarChart {...args} />
    </div>
  ),
} satisfies Meta<typeof MiniBarChart>

export default meta

type Story = StoryObj<typeof meta>

export const Playground = {} satisfies Story

export const Interactive = {
  args: { isInteractive: true, maxValueLabel: "24" },
} satisfies Story

export const DecorativeStrip = {
  args: { height: 24, bars: bars.map(({ tick: _tick, ...bar }) => bar) },
} satisfies Story

export const NoActivity = {
  args: {
    bars: bars.map((bar) => ({ ...bar, value: 0, valueLabel: "0 answers" })),
    summary: "No answers in 26 weeks.",
  },
} satisfies Story
