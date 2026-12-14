"use client"

import type { Meta, StoryObj } from "@storybook/react-vite"

import { LoadingRegion } from "../../src/shared-module/components"

const meta = {
  title: "Components/LoadingRegion",
  component: LoadingRegion,
  args: {
    label: "Loading courses",
    delayMs: 0,
  },
} satisfies Meta<typeof LoadingRegion>

export default meta

type Story = StoryObj<typeof meta>

export const Playground = {} satisfies Story

export const WithVisibleLabel = {
  args: { showLabel: true },
} satisfies Story

export const ReservedHeight = {
  args: { minHeight: 240 },
} satisfies Story
