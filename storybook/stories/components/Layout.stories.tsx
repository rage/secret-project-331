"use client"

import { css } from "@emotion/css"
import type { Meta, StoryObj } from "@storybook/react-vite"

import {
  Badge,
  Button,
  Card,
  DividedList,
  Row,
  Section,
  SidebarLayout,
  Stack,
} from "../../src/shared-module/components"

const boxCss = css`
  padding: var(--space-3);
  border: 1px dashed var(--border-indicator);
  border-radius: var(--radius-2);
`

const meta = {
  title: "Components/Layout",
} satisfies Meta

export default meta

type Story = StoryObj<typeof meta>

export const StackGaps = {
  render: () => (
    <Row gap="xl" align="start">
      {(["xs", "sm", "md", "lg"] as const).map((gap) => (
        <Stack key={gap} gap={gap}>
          <div className={boxCss}>{gap}</div>
          <div className={boxCss}>{gap}</div>
          <div className={boxCss}>{gap}</div>
        </Stack>
      ))}
    </Row>
  ),
} satisfies Story

export const RowJustify = {
  render: () => (
    <Stack>
      <Row>
        <strong>Databases</strong>
        <Badge tone="success">Passed</Badge>
      </Row>
      <Row justify="between">
        <strong>Databases</strong>
        <Button variant="secondary" size="small">
          Go to course
        </Button>
      </Row>
    </Stack>
  ),
} satisfies Story

export const DividedListOfRows = {
  render: () => (
    <DividedList>
      <li>Databases</li>
      <li>Introduction to Programming</li>
      <li>Full Stack Open</li>
    </DividedList>
  ),
} satisfies Story

export const SectionWithCountAndActions = {
  render: () => (
    <Section
      title="Completed courses"
      count={2}
      countLabel="2 completed courses"
      description="Courses you have passed on this platform."
      actions={
        <Button variant="secondary" size="small">
          Show hidden courses
        </Button>
      }
    >
      <Stack>
        <Card title="Databases" headingLevel={3}>
          5 ECTS
        </Card>
        <Card title="Introduction to Programming" headingLevel={3}>
          5 ECTS
        </Card>
      </Stack>
    </Section>
  ),
} satisfies Story

export const Sidebar = {
  render: () => (
    <SidebarLayout
      sideLabel="Profile"
      side={
        <Card title="Ada Lovelace" variant="compact">
          ada@example.com
        </Card>
      }
    >
      <Section title="Studies">
        <Card title="Databases" headingLevel={3}>
          The side column stacks above this content on narrow screens.
        </Card>
      </Section>
    </SidebarLayout>
  ),
} satisfies Story
