"use client"

import { screen, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { axe, toHaveNoViolations } from "jest-axe"

import {
  RouteTabCount,
  RouteTabDot,
  type RouteTabItem,
  RouteTabs,
} from "../src/components/RouteTabs"
import { findCurrentRouteTab } from "../src/lib/utils/routeTabs"
import { renderUi } from "./testUtils"

expect.extend(toHaveNoViolations)

const TABS: RouteTabItem[] = [
  { key: "overview", label: "Overview", href: "/courses/1/overview" },
  { key: "pages", label: "Pages", href: "/courses/1/pages" },
  {
    key: "students",
    label: "Students",
    href: "/courses/1/students/users",
    pathPrefix: "/courses/1/students",
  },
]

describe("RouteTabs", () => {
  test("is a named navigation landmark holding a list of links, not a tablist", () => {
    renderUi(<RouteTabs aria-label="Course" tabs={TABS} pathname="/courses/1/pages" />)
    const nav = screen.getByRole("navigation", { name: "Course" })
    expect(within(nav).getAllByRole("listitem")).toHaveLength(3)
    expect(within(nav).getAllByRole("link")).toHaveLength(3)
    expect(screen.queryByRole("tablist")).not.toBeInTheDocument()
    expect(screen.queryByRole("tab")).not.toBeInTheDocument()
  })

  test("marks only the link of the current page", () => {
    renderUi(<RouteTabs aria-label="Course" tabs={TABS} pathname="/courses/1/students/progress" />)
    expect(screen.getByRole("link", { name: "Students" })).toHaveAttribute("aria-current", "page")
    expect(screen.getByRole("link", { name: "Overview" })).not.toHaveAttribute("aria-current")
    expect(screen.getByRole("link", { name: "Pages" })).not.toHaveAttribute("aria-current")
  })

  test("marks no link on a page that belongs to no tab", () => {
    renderUi(<RouteTabs aria-label="Course" tabs={TABS} pathname="/courses/1/other" />)
    for (const link of screen.getAllByRole("link")) {
      expect(link).not.toHaveAttribute("aria-current")
    }
  })

  test("takes its name from a heading", () => {
    renderUi(
      <>
        <h2 id="feedback-heading">Feedback</h2>
        <RouteTabs aria-labelledby="feedback-heading" tabs={TABS} pathname="/" />
      </>,
    )
    expect(screen.getByRole("navigation", { name: "Feedback" })).toBeInTheDocument()
  })

  test("Tab moves through the links in order, and the arrow keys do not", async () => {
    const user = userEvent.setup()
    renderUi(<RouteTabs aria-label="Course" tabs={TABS} pathname="/courses/1/pages" />)
    await user.tab()
    expect(screen.getByRole("link", { name: "Overview" })).toHaveFocus()
    await user.keyboard("{ArrowRight}")
    expect(screen.getByRole("link", { name: "Overview" })).toHaveFocus()
    await user.tab()
    expect(screen.getByRole("link", { name: "Pages" })).toHaveFocus()
    await user.tab()
    expect(screen.getByRole("link", { name: "Students" })).toHaveFocus()
  })

  test("shows the focus ring in the focus-ring token on keyboard focus only", async () => {
    const user = userEvent.setup()
    renderUi(<RouteTabs aria-label="Course" tabs={TABS} pathname="/courses/1/pages" />)
    const link = screen.getByRole("link", { name: "Overview" })
    expect(link).not.toHaveAttribute("data-focus-visible")
    await user.tab()
    expect(link).toHaveAttribute("data-focus-visible")
    expect(link).toHaveStyle({ outline: "var(--focus-ring-width) solid var(--focus-ring-color)" })
  })

  test("a disabled tab is exposed as disabled", () => {
    renderUi(
      <RouteTabs
        aria-label="Course"
        tabs={[
          ...TABS,
          { key: "stats", label: "Stats", href: "/courses/1/stats", isDisabled: true },
        ]}
        pathname="/courses/1/pages"
      />,
    )
    expect(screen.getByRole("link", { name: "Stats" })).toHaveAttribute("aria-disabled", "true")
  })

  test("a count and a dot are part of the link's name", () => {
    renderUi(
      <RouteTabs
        aria-label="Course"
        tabs={[
          {
            key: "feedback",
            label: "Feedback",
            href: "/feedback",
            badge: (
              <>
                <RouteTabCount count={6} />
                <RouteTabDot label="Blocked" />
              </>
            ),
          },
        ]}
        pathname="/"
      />,
    )
    expect(screen.getByRole("link", { name: "Feedback 6 Blocked" })).toBeInTheDocument()
  })

  test("RouteTabCount draws nothing for zero or while there is no count", () => {
    const { container, rerender } = renderUi(<RouteTabCount count={0} />)
    expect(container).toBeEmptyDOMElement()
    rerender(<RouteTabCount count={undefined} />)
    expect(container).toBeEmptyDOMElement()
  })

  test("a vertical strip is a column", () => {
    renderUi(<RouteTabs aria-label="Settings" tabs={TABS} pathname="/" orientation="vertical" />)
    expect(screen.getByRole("list")).toHaveStyle({ flexFlow: "column nowrap" })
  })

  test("the strip ends at its last tab unless it is full width", () => {
    const { rerender } = renderUi(<RouteTabs aria-label="Course" tabs={TABS} pathname="/" />)
    expect(screen.getByRole("list")).toHaveStyle({ width: "fit-content" })
    rerender(<RouteTabs aria-label="Course" tabs={TABS} pathname="/" isFullWidth />)
    expect(screen.getByRole("list")).toHaveStyle({ width: "100%" })
  })

  test("has no axe violations, horizontal or vertical", async () => {
    const { container } = renderUi(
      <>
        <RouteTabs aria-label="Course" tabs={TABS} pathname="/courses/1/pages" />
        <RouteTabs
          aria-label="Settings"
          tabs={TABS}
          pathname="/courses/1/pages"
          orientation="vertical"
        />
      </>,
    )
    expect(await axe(container)).toHaveNoViolations()
  })
})

describe("findCurrentRouteTab", () => {
  test("matches whole path segments only", () => {
    expect(findCurrentRouteTab(TABS, "/courses/1/pages/2")?.key).toBe("pages")
    expect(findCurrentRouteTab(TABS, "/courses/1/pages-archive")).toBeUndefined()
  })

  test("prefers the longest matching path", () => {
    const tabs = [
      { key: "all", href: "/feedback" },
      { key: "unread", href: "/feedback/unread" },
    ]
    expect(findCurrentRouteTab(tabs, "/feedback/unread")?.key).toBe("unread")
    expect(findCurrentRouteTab(tabs, "/feedback/read")?.key).toBe("all")
  })
})
