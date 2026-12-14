"use client"

import type { Meta, StoryObj } from "@storybook/react-vite"

import {
  Badge,
  Button,
  Card,
  DescriptionList,
  DividedList,
  Stack,
} from "../../src/shared-module/components"

const meta = {
  title: "Components/Card",
  component: Card,
  args: {
    title: "Email addresses",
    children: "ada@example.com",
  },
} satisfies Meta<typeof Card>

export default meta

type Story = StoryObj<typeof meta>

export const Playground = {} satisfies Story

export const Variants = {
  render: () => (
    <Stack gap="lg">
      <Card title="Content">The default card for a group of related facts.</Card>
      <Card variant="emphasized" title="Emphasized" actions={<Badge tone="success">Passed</Badge>}>
        A tinted heading band and a shadow, for the main objects of a page.
      </Card>
      <Card variant="danger" title="Danger">
        For destructive settings. The border, the bar and the icon all mark it.
      </Card>
      <Card variant="compact" title="Compact">
        Less padding, for dense lists of cards.
      </Card>
    </Stack>
  ),
} satisfies Story

export const WithActionsAndHeader = {
  args: {
    actions: (
      <Button variant="secondary" size="small">
        Add
      </Button>
    ),
    header: "We send course messages to your primary address.",
  },
} satisfies Story

export const BandedBody = {
  render: () => (
    <Card variant="emphasized" title="Databases" bodyLayout="banded">
      <DescriptionList
        items={[
          { label: "Grade", value: "5" },
          { label: "Completed", value: "20 Nov 2026" },
        ]}
      />
      <p>Registered in Sisu</p>
    </Card>
  ),
} satisfies Story

export const FlushBody = {
  render: () => (
    <Card title="Certificates" bodyLayout="flush">
      <DividedList>
        <li>Databases</li>
        <li>Introduction to Programming</li>
      </DividedList>
    </Card>
  ),
} satisfies Story
