"use client"

import type { Meta, StoryObj } from "@storybook/react-vite"

import { InlineLoadError } from "../../src/shared-module/components"

const meta = {
  title: "Components/InlineLoadError",
  component: InlineLoadError,
  args: {
    children: "Your courses on the old version of the platform could not be loaded right now.",
  },
} satisfies Meta<typeof InlineLoadError>

export default meta

type Story = StoryObj<typeof meta>

export const Playground = {} satisfies Story

export const WithRetry = {
  args: { onRetry: () => {} },
} satisfies Story

export const Retrying = {
  args: { onRetry: () => {}, isRetrying: true },
} satisfies Story
