"use client"

import type { Meta, StoryObj } from "@storybook/react-vite"

import { CopyableText } from "../../src/shared-module/components"

const meta = {
  title: "Components/CopyableText",
  component: CopyableText,
  args: {
    value: "https://example.com/api/v0/login",
    copyLabel: "Copy login URL",
  },
} satisfies Meta<typeof CopyableText>

export default meta

type Story = StoryObj<typeof meta>

export const Playground = {} satisfies Story
