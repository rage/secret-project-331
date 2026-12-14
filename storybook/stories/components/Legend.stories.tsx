"use client"

import { css } from "@emotion/css"
import type { Meta, StoryObj } from "@storybook/react-vite"

import { Legend, Meter } from "../../src/shared-module/components"

const stackCss = css`
  display: grid;
  gap: 16px;
  max-width: 360px;
`

const meta = {
  title: "Components/Legend",
  component: Legend,
  args: {
    "aria-label": "Bar colors",
    items: [
      { key: "given", label: "you have", tone: "progress" },
      { key: "missing", label: "missing from the completion requirement", tone: "missing" },
      { key: "rest", label: "the rest of the chapter", tone: "trackTinted" },
    ],
  },
} satisfies Meta<typeof Legend>

export default meta

type Story = StoryObj<typeof meta>

export const Playground = {} satisfies Story

export const Vertical = {
  args: { orientation: "vertical" },
} satisfies Story

export const WithItsBar = {
  render: (args) => (
    <div className={stackCss}>
      <Meter
        kind="progress"
        tone="success"
        trackTone="tinted"
        label="Points"
        value={3}
        maxValue={12}
        missingUntil={6}
        valueLabel="3 of 12 points. 3 more points to meet the 50% completion requirement."
        valueText="3 / 12"
      />
      <Legend {...args} />
    </div>
  ),
} satisfies Story

export const EveryTone = {
  args: {
    "aria-label": "Tones",
    items: [
      { key: "progress", label: "Progress", tone: "progress" },
      { key: "missing", label: "Missing", tone: "missing" },
      { key: "success", label: "Success", tone: "success" },
      { key: "warning", label: "Warning", tone: "warning" },
      { key: "danger", label: "Danger", tone: "danger" },
      { key: "neutral", label: "Neutral", tone: "neutral" },
      { key: "info", label: "Info", tone: "info" },
      { key: "muted", label: "Muted", tone: "muted" },
      { key: "track", label: "Track", tone: "track" },
      { key: "trackTinted", label: "Tinted track", tone: "trackTinted" },
      { key: "disabled", label: "Disabled", tone: "disabled" },
      { key: "custom", label: "A custom color", color: "rebeccapurple" },
    ],
  },
} satisfies Story
