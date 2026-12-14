"use client"

import { css } from "@emotion/css"
import type { Meta, StoryObj } from "@storybook/react-vite"

import { Menu } from "../../src/shared-module/components"

const roomForPopoverCss = css`
  min-height: 200px;
`

const meta = {
  title: "Components/Menu",
  component: Menu,
  args: {
    "aria-label": "Account",
    label: "Ada Lovelace",
    placement: "bottom start",
    items: [
      { key: "profile", label: "Profile", href: "/profile" },
      { key: "settings", label: "Settings", href: "/user-settings" },
      { key: "sign-out", label: "Sign out", onAction: () => {} },
    ],
  },
  decorators: [
    (Story) => (
      <div className={roomForPopoverCss}>
        <Story />
      </div>
    ),
  ],
} satisfies Meta<typeof Menu>

export default meta

type Story = StoryObj<typeof meta>

export const Playground = {} satisfies Story

export const IconTrigger = {
  args: {
    "aria-label": "Actions for ada@example.com",
    label: undefined,
    items: [
      { key: "primary", label: "Make primary", onAction: () => {} },
      { key: "verify", label: "Send verification again", onAction: () => {}, isDisabled: true },
      { key: "remove", label: "Remove", onAction: () => {}, tone: "destructive" },
    ],
  },
} satisfies Story
