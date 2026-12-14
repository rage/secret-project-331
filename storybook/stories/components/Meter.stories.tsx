"use client"

import { css } from "@emotion/css"
import type { Meta, StoryObj } from "@storybook/react-vite"

import { Meter, MeterInline } from "../../src/shared-module/components"

const stackCss = css`
  display: grid;
  gap: 20px;
  max-width: 360px;
`

const stripCss = css`
  display: grid;
  grid-auto-flow: column;
  grid-auto-columns: minmax(0, 1fr);
  gap: 4px;
  max-width: 360px;
`

const meta = {
  title: "Components/Meter",
  component: Meter,
  args: {
    label: "Completed",
    value: 5040,
    maxValue: 10800,
    threshold: 10800,
    valueLabel: "1.4 h of 3 h (47%)",
    tone: "warning",
  },
} satisfies Meta<typeof Meter>

export default meta

type Story = StoryObj<typeof meta>

export const Playground = {} satisfies Story

export const DurationVsThreshold = {
  render: () => (
    <div className={stackCss}>
      <Meter
        label="Intro to Programming"
        value={5040}
        maxValue={10800}
        threshold={10800}
        valueLabel="1.4 h of 3 h (47%)"
        tone="warning"
      />
      <Meter
        label="Data Structures"
        value={3240}
        maxValue={10800}
        threshold={10800}
        valueLabel="0.9 h of 3 h (30%)"
        tone="neutral"
      />
    </div>
  ),
} satisfies Story

export const CompactGapBars = {
  render: () => (
    <div className={stackCss}>
      <Meter label="Module 1 gap" value={720} maxValue={3000} tone="neutral" showLabel={false} />
      <Meter label="Module 3 gap" value={3000} maxValue={3000} tone="neutral" showLabel={false} />
      <Meter label="Module 4 gap" value={120} maxValue={3000} tone="warning" showLabel={false} />
    </div>
  ),
} satisfies Story

export const MissingZone = {
  render: () => (
    <div className={stackCss}>
      <Meter
        kind="progress"
        tone="success"
        trackTone="tinted"
        label="Points"
        value={3}
        maxValue={12}
        missingUntil={6}
        valueLabel="3 of 12 points. 3 more points to meet the 50% completion requirement."
        valueText="3 / 12"
      />
      <Meter
        kind="progress"
        tone="success"
        label="Exercises attempted, with the requirement tick"
        value={2}
        maxValue={10}
        missingUntil={5}
        threshold={5}
        valueLabel="2 of 10 exercises attempted. 3 more to meet the requirement."
        valueText="2 / 10"
      />
      <Meter
        kind="progress"
        tone="success"
        trackTone="tinted"
        label="Requirement met"
        value={8}
        maxValue={12}
        missingUntil={6}
        valueLabel="8 of 12 points. Meets the 50% completion requirement."
        valueText="8 / 12"
      />
      <MeterInline
        kind="progress"
        tone="success"
        label="Points"
        value={3}
        maxValue={12}
        missingUntil={6}
        valueText="3 / 12"
        valueLabel="3 of 12 points. 3 more points to pass."
      />
    </div>
  ),
} satisfies Story

export const Disabled = {
  render: () => (
    <div className={stackCss}>
      <Meter
        kind="progress"
        tone="success"
        trackTone="tinted"
        label="Chapter 4"
        value={0}
        maxValue={12}
        missingUntil={6}
        valueLabel="Not open yet. 0 of 12 points."
        valueText="0 / 12"
        isDisabled
      />
      <Meter
        kind="progress"
        tone="success"
        label="Chapter 2, closed by the teacher"
        value={7}
        maxValue={12}
        valueLabel="Closed. 7 of 12 points."
        valueText="7 / 12"
        isDisabled
      />
    </div>
  ),
} satisfies Story

export const Sizes = {
  render: () => (
    <div className={stackCss}>
      <Meter label="Compact" value={5} maxValue={12} size="compact" valueLabel="5 / 12" />
      <Meter label="Default" value={5} maxValue={12} valueLabel="5 / 12" />
      <Meter label="Large" value={5} maxValue={12} size="large" valueLabel="5 / 12" />
    </div>
  ),
} satisfies Story

export const CompactStrip = {
  render: () => (
    <div className={stripCss}>
      {[12, 12, 9, 3, 0, 0].map((points, index) => (
        <Meter
          key={index}
          kind="progress"
          tone="success"
          trackTone="tinted"
          size="compact"
          showLabel={false}
          label={`Chapter ${index + 1}`}
          value={points}
          maxValue={12}
          missingUntil={index < 4 ? 6 : null}
          valueLabel={index < 4 ? `${points} of 12 points.` : "Not open yet."}
          isDisabled={index >= 4}
        />
      ))}
    </div>
  ),
} satisfies Story
