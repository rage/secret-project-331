"use client"

import { css } from "@emotion/css"
import type { Meta, StoryObj } from "@storybook/react-vite"

import { Badge, Tag } from "../../src/shared-module/components"

const rowCss = css`
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
`

const meta = {
  title: "Components/Tag",
  component: Tag,
  args: {
    children: "Old version of the platform",
  },
} satisfies Meta<typeof Tag>

export default meta

type Story = StoryObj<typeof meta>

export const Playground = {} satisfies Story

export const BesideABadge = {
  render: () => (
    <div className={rowCss}>
      <strong>Introduction to Programming</strong>
      <Tag>Old version of the platform</Tag>
      <Badge tone="success">Passed</Badge>
    </div>
  ),
} satisfies Story
