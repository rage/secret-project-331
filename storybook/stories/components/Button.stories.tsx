"use client"

import { css } from "@emotion/css"
import type { Meta, StoryObj } from "@storybook/react-vite"
import { ArrowRight, Pencil, Star, XmarkCircle } from "@vectopus/atlas-icons-react"

import { Button } from "../../src/shared-module/components"

const stackCss = css`
  display: flex;
  gap: 12px;
  flex-wrap: wrap;
`

const sizesCss = css`
  display: flex;
  gap: 12px;
  align-items: center;
  flex-wrap: wrap;
`

const meta = {
  title: "Components/Button",
  component: Button,
  parameters: {
    docs: {
      description: {
        component:
          "Accessible button component built on React Aria with size/variant styling, icon slots, loading state, and `icon` variant for inline icon-only actions.",
      },
    },
  },
  argTypes: {
    variant: {
      control: "select",
      options: ["primary", "secondary", "tertiary", "icon"],
    },
    size: {
      control: "select",
      options: ["small", "medium", "large"],
    },
  },
} satisfies Meta<typeof Button>

export default meta

type StoryType = StoryObj<typeof meta>

export const Playground = {
  args: {
    variant: "primary",
    size: "medium",
    children: "Button",
  },
} satisfies StoryType

export const Variants = {
  render: () => (
    <div className={stackCss}>
      <Button variant="primary">Primary</Button>
      <Button variant="secondary">Secondary</Button>
      <Button variant="tertiary">Tertiary</Button>
      <Button variant="icon" aria-label="Icon action">
        <Star aria-hidden="true" size={16} />
      </Button>
    </div>
  ),
} satisfies StoryType

export const Sizes = {
  render: () => (
    <div className={sizesCss}>
      <Button size="small">Small</Button>
      <Button size="medium">Medium</Button>
      <Button size="large">Large</Button>
    </div>
  ),
} satisfies StoryType

export const Loading = {
  render: () => (
    <div className={stackCss}>
      <Button isLoading loadingLabel="Loading">
        Saving
      </Button>
      <Button variant="secondary" isLoading loadingLabel="Loading">
        Syncing
      </Button>
    </div>
  ),
} satisfies StoryType

export const WithIcons = {
  render: () => (
    <div className={stackCss}>
      <Button icon={<Star aria-hidden="true" size={16} />} iconPosition="start">
        Starred
      </Button>
      <Button icon={<ArrowRight aria-hidden="true" size={16} />} iconPosition="end">
        Continue
      </Button>
    </div>
  ),
} satisfies StoryType

export const Disabled = {
  render: () => (
    <div className={stackCss}>
      <Button disabled>Disabled</Button>
      <Button variant="secondary" disabled>
        Disabled
      </Button>
      <Button variant="danger" disabled>
        Disabled
      </Button>
      <Button variant="tertiary" disabled>
        Disabled
      </Button>
    </div>
  ),
} satisfies StoryType

export const DisabledWithVisibleReason = {
  render: () => (
    <div className={sizesCss}>
      <Button variant="secondary">Back</Button>
      <Button disabledReason="Check the box to continue." disabledReasonDisplay="beside">
        Next
      </Button>
    </div>
  ),
} satisfies StoryType

export const IconActions = {
  render: () => (
    <div className={stackCss}>
      <Button variant="icon" size="small" aria-label="Delete item">
        <XmarkCircle aria-hidden="true" size={18} />
      </Button>
      <Button variant="icon" size="small" aria-label="Edit item">
        <Pencil aria-hidden="true" size={18} />
      </Button>
    </div>
  ),
} satisfies StoryType
