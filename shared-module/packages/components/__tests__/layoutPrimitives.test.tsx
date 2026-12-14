"use client"

import { screen, within } from "@testing-library/react"
import { axe, toHaveNoViolations } from "jest-axe"

import { DividedList } from "../src/components/layout/DividedList"
import { Row } from "../src/components/layout/Row"
import { Section } from "../src/components/layout/Section"
import { SidebarLayout } from "../src/components/layout/SidebarLayout"
import { Stack, stackClassName } from "../src/components/layout/Stack"
import { renderUi } from "./testUtils"

expect.extend(toHaveNoViolations)

describe("Stack", () => {
  test("renders a div by default and the element asked for", () => {
    renderUi(
      <>
        <Stack data-testid="plain">a</Stack>
        <Stack as="section" aria-label="Facts" gap="xl">
          b
        </Stack>
      </>,
    )
    expect(screen.getByTestId("plain").tagName).toBe("DIV")
    expect(screen.getByRole("region", { name: "Facts" }).tagName).toBe("SECTION")
  })

  test("keeps the caller's class beside its own", () => {
    renderUi(
      <Stack data-testid="stack" className="mine">
        a
      </Stack>,
    )
    const stack = screen.getByTestId("stack")
    expect(stack).toHaveClass("mine")
    expect(stack).toHaveStyle({ display: "grid" })
  })

  test("stackClassName gives the same layout to an element it does not render", () => {
    renderUi(<div data-testid="other" className={stackClassName("sm")} />)
    expect(screen.getByTestId("other")).toHaveStyle({ display: "grid" })
  })
})

describe("Row", () => {
  test("wraps and centers by default", () => {
    renderUi(<Row data-testid="row">a</Row>)
    expect(screen.getByTestId("row")).toHaveStyle({
      display: "flex",
      flexWrap: "wrap",
      alignItems: "center",
    })
  })

  test("pushes the ends apart and stays on one line when asked", () => {
    renderUi(
      <Row data-testid="row" justify="between" isSingleLine as="span">
        a
      </Row>,
    )
    const row = screen.getByTestId("row")
    expect(row.tagName).toBe("SPAN")
    expect(row).toHaveStyle({ justifyContent: "space-between", flexWrap: "nowrap" })
  })
})

describe("DividedList", () => {
  test("is a list of its rows", async () => {
    const { container } = renderUi(
      <DividedList aria-label="Modules">
        <li>One</li>
        <li>Two</li>
      </DividedList>,
    )
    const list = screen.getByRole("list", { name: "Modules" })
    expect(list.tagName).toBe("UL")
    expect(within(list).getAllByRole("listitem")).toHaveLength(2)
    expect(await axe(container)).toHaveNoViolations()
  })

  test("renders an ordered list when the order matters", () => {
    renderUi(
      <DividedList as="ol">
        <li>First</li>
      </DividedList>,
    )
    expect(screen.getByRole("list").tagName).toBe("OL")
  })
})

describe("Section", () => {
  test("is a region named by its title alone", () => {
    renderUi(
      <Section title="In progress" count={3} countLabel="3 courses">
        <p>Body</p>
      </Section>,
    )
    expect(screen.getByRole("region", { name: "In progress" })).toBeInTheDocument()
  })

  test("reads the count label with the heading instead of the bare number", () => {
    renderUi(
      <Section title="In progress" count={3} countLabel="3 courses">
        <p>Body</p>
      </Section>,
    )
    expect(screen.getByRole("heading", { level: 2, name: "In progress 3 courses" })).toBeVisible()
  })

  test("reads a bare count when it has no label", () => {
    renderUi(<Section title="Hidden" count={2} />)
    expect(screen.getByRole("heading", { name: "Hidden 2" })).toBeVisible()
  })

  test("uses the heading level and id it is given", () => {
    renderUi(<Section title="Details" headingLevel={3} headingId="details-heading" />)
    expect(screen.getByRole("heading", { level: 3, name: "Details" })).toBeVisible()
    expect(screen.getByText("Details")).toHaveAttribute("id", "details-heading")
  })

  test("shows actions and a description, with no axe violations", async () => {
    const { container } = renderUi(
      <Section
        title="Certificates"
        count={4}
        countLabel="4 certificates"
        actions={<button type="button">Download all</button>}
        description="Newest first."
      >
        <p>Body</p>
      </Section>,
    )
    const region = screen.getByRole("region", { name: "Certificates" })
    expect(within(region).getByRole("button", { name: "Download all" })).toBeVisible()
    expect(within(region).getByText("Newest first.")).toBeVisible()
    expect(await axe(container)).toHaveNoViolations()
  })
})

describe("SidebarLayout", () => {
  test("puts the side column before the content in the DOM", () => {
    renderUi(
      <SidebarLayout side={<h1>Ada Lovelace</h1>} sideLabel="Student">
        <p>Content</p>
      </SidebarLayout>,
    )
    const side = screen.getByRole("complementary", { name: "Student" })
    const content = screen.getByText("Content")
    expect(side.compareDocumentPosition(content) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy()
  })

  test("adds no landmark around a side column that has none to name", () => {
    renderUi(
      <SidebarLayout side={<nav aria-label="Settings">links</nav>}>
        <p>Content</p>
      </SidebarLayout>,
    )
    expect(screen.queryByRole("complementary")).not.toBeInTheDocument()
    expect(screen.getByRole("navigation", { name: "Settings" })).toBeVisible()
  })

  test("has no axe violations", async () => {
    const { container } = renderUi(
      <SidebarLayout side={<h1>Ada Lovelace</h1>} sideLabel="Student" isSideSticky>
        <p>Content</p>
      </SidebarLayout>,
    )
    expect(await axe(container)).toHaveNoViolations()
  })
})
