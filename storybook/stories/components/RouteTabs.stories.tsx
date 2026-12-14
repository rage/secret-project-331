"use client"

import { css } from "@emotion/css"
import type { Meta, StoryObj } from "@storybook/react-vite"

import {
  RouteTabCount,
  RouteTabDot,
  type RouteTabItem,
  RouteTabs,
} from "../../src/shared-module/components"

const TABS: RouteTabItem[] = [
  { key: "overview", label: "Overview", href: "/courses/1/overview" },
  { key: "pages", label: "Pages", href: "/courses/1/pages" },
  {
    key: "feedback",
    label: "Feedback",
    href: "/courses/1/feedback",
    badge: <RouteTabCount count={6} />,
  },
  { key: "students", label: "Students", href: "/courses/1/students" },
]

const sideColumnCss = css`
  width: 280px;
`

const meta = {
  title: "Components/RouteTabs",
  component: RouteTabs,
  args: {
    "aria-label": "Course",
    tabs: TABS,
    pathname: "/courses/1/pages",
  },
} satisfies Meta<typeof RouteTabs>

export default meta

type Story = StoryObj<typeof meta>

export const Playground = {} satisfies Story

export const FullWidth = {
  args: { isFullWidth: true },
} satisfies Story

export const Vertical = {
  args: { orientation: "vertical", "aria-label": "Settings" },
  render: (args) => (
    <div className={sideColumnCss}>
      <RouteTabs {...args} />
    </div>
  ),
} satisfies Story

export const NoCurrentTab = {
  args: { pathname: "/courses/1/user-status-summary/7" },
} satisfies Story

export const CountsAndDots = {
  args: {
    "aria-label": "Credit registration",
    pathname: "/errors",
    tabs: [
      { key: "overview", label: "Overview", href: "/overview" },
      {
        key: "errors",
        label: "Errors",
        href: "/errors",
        badge: (
          <>
            <RouteTabCount count={12} tone="danger" />
            <RouteTabDot label="A problem is blocking registrations" />
          </>
        ),
      },
      {
        key: "courses",
        label: "Courses",
        href: "/courses",
        badge: <RouteTabCount count={undefined} isLoading />,
      },
      { key: "audit", label: "Audit", href: "/audit", isDisabled: true },
    ],
  },
} satisfies Story

export const WrapsOnPhone = {
  args: { shouldWrapOnPhone: true },
} satisfies Story
