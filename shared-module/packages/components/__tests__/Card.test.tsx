"use client"

import { screen, within } from "@testing-library/react"
import { axe, toHaveNoViolations } from "jest-axe"

import { Card, type CardVariant } from "../src/components/Card"
import { renderUi } from "./testUtils"

expect.extend(toHaveNoViolations)

const VARIANTS: CardVariant[] = ["content", "emphasized", "danger", "compact"]

describe("Card", () => {
  test("a titled card is a region named by its heading", () => {
    renderUi(
      <Card title="Email addresses">
        <p>Body</p>
      </Card>,
    )
    const region = screen.getByRole("region", { name: "Email addresses" })
    expect(within(region).getByRole("heading", { level: 2, name: "Email addresses" })).toBeVisible()
  })

  test("an untitled card adds no landmark", () => {
    renderUi(
      <Card data-testid="card">
        <p>Body</p>
      </Card>,
    )
    expect(screen.queryByRole("region")).not.toBeInTheDocument()
    expect(screen.getByTestId("card").tagName).toBe("DIV")
  })

  test("uses the heading level, id and element it is given", () => {
    renderUi(
      <Card title="Course" headingLevel={3} headingId="course-heading" as="article">
        <p>Body</p>
      </Card>,
    )
    const heading = screen.getByRole("heading", { level: 3, name: "Course" })
    expect(heading).toHaveAttribute("id", "course-heading")
    expect(screen.getByRole("article", { name: "Course" })).toBeVisible()
  })

  test("holds actions in the heading row and extra heading content under it", () => {
    renderUi(
      <Card
        title="Profile"
        actions={<button type="button">Edit</button>}
        header={<p>Shown to teachers</p>}
      >
        <p>Body</p>
      </Card>,
    )
    const region = screen.getByRole("region", { name: "Profile" })
    expect(within(region).getByRole("button", { name: "Edit" })).toBeVisible()
    expect(within(region).getByText("Shown to teachers")).toBeVisible()
  })

  test("renders no body wrapper when it has no children", () => {
    renderUi(<Card data-testid="card" variant="emphasized" header={<h3>Band only</h3>} />)
    expect(screen.getByTestId("card").children).toHaveLength(1)
  })

  test("the danger variant marks its title with an icon as well as its border", () => {
    renderUi(
      <Card variant="danger" title="Delete account">
        <p>Body</p>
      </Card>,
    )
    const heading = screen.getByRole("heading", { name: "Delete account" })
    // oxlint-disable-next-line testing-library/no-node-access
    expect(heading.querySelector("svg")).toHaveAttribute("aria-hidden", "true")
  })

  test("the emphasized variant is lifted and the others are flat", () => {
    renderUi(
      <>
        <Card data-testid="emphasized" variant="emphasized">
          a
        </Card>
        <Card data-testid="content">b</Card>
      </>,
    )
    expect(screen.getByTestId("emphasized")).toHaveStyle({
      boxShadow: "var(--elevation-raised)",
    })
    expect(screen.getByTestId("content")).not.toHaveStyle({
      boxShadow: "var(--elevation-raised)",
    })
  })

  test.each(VARIANTS)("every variant uses the surface radius: %s", (variant) => {
    renderUi(
      <Card data-testid="card" variant={variant} title="Title">
        <p>Body</p>
      </Card>,
    )
    expect(screen.getByTestId("card")).toHaveStyle({ borderRadius: "var(--surface-radius)" })
  })

  test.each(VARIANTS)("has no axe violations: %s", async (variant) => {
    const { container } = renderUi(
      <Card variant={variant} title="Title" actions={<button type="button">Edit</button>}>
        <p>Body</p>
      </Card>,
    )
    expect(await axe(container)).toHaveNoViolations()
  })

  test("a banded body has no axe violations", async () => {
    const { container } = renderUi(
      <Card variant="emphasized" bodyLayout="banded" title="Steps">
        <section aria-label="One">First</section>
        <section aria-label="Two">Second</section>
      </Card>,
    )
    expect(await axe(container)).toHaveNoViolations()
  })
})
