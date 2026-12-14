"use client"

import { css } from "@emotion/css"
import type { Meta, StoryObj } from "@storybook/react-vite"
import { InfoCircle } from "@vectopus/atlas-icons-react"

import { Toggletip } from "../../src/shared-module/components"

const roomCss = css`
  min-height: 200px;
`

const endCss = css`
  display: flex;
  justify-content: flex-end;
  min-height: 200px;
`

const meta = {
  title: "Components/Toggletip",
  component: Toggletip,
} satisfies Meta<typeof Toggletip>

export default meta

type Story = StoryObj<typeof meta>

export const IconTrigger = {
  args: {
    "aria-label": "About points",
    trigger: "?",
    placement: "below-start",
    children: "7.5 of 12 points. 0.9 more points to meet the 70% completion requirement.",
  },
  render: (args) => (
    <div className={roomCss}>
      <Toggletip {...args} />
    </div>
  ),
} satisfies Story

export const TextTrigger = {
  args: {
    triggerVariant: "text",
    trigger: "How to read this",
    triggerIcon: <InfoCircle size={16} />,
    placement: "below-start",
    children:
      "Green is what you have. Yellow is what is still missing for the completion requirement. Gray is the rest.",
  },
  render: (args) => (
    <div className={roomCss}>
      <Toggletip {...args} />
    </div>
  ),
} satisfies Story

export const PlacedAtTheEnd = {
  args: {
    triggerVariant: "text",
    trigger: "How to read this",
    placement: "below-end",
    children: "Green is what you have. Yellow is what is still missing. Gray is the rest.",
  },
  render: (args) => (
    <div className={endCss}>
      <Toggletip {...args} />
    </div>
  ),
} satisfies Story
