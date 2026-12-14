"use client"

import type { Meta, StoryObj } from "@storybook/react-vite"

import { ErrorNotice } from "../../src/shared-module/components"

const meta = {
  title: "Components/ErrorNotice",
  component: ErrorNotice,
  args: {
    error: new Error("The server did not respond."),
  },
} satisfies Meta<typeof ErrorNotice>

export default meta

type Story = StoryObj<typeof meta>

export const Playground = {} satisfies Story

export const WithContextAndRetry = {
  args: { context: "Your certificates could not be loaded.", retry: () => {} },
} satisfies Story

export const Compact = {
  args: { density: "compact", retry: () => {} },
} satisfies Story
