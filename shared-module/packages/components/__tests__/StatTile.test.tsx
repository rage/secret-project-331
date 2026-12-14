"use client"

import { screen } from "@testing-library/react"
import { axe, toHaveNoViolations } from "jest-axe"

import { StatTile } from "../src/components/StatTile"
import { StatTileList } from "../src/components/StatTileList"
import { renderUi } from "./testUtils"

expect.extend(toHaveNoViolations)

describe("StatTile", () => {
  test("shows the value, the label and the hint", () => {
    renderUi(<StatTile label="Completed courses" value={7} hint="Last 12 months" />)
    expect(screen.getByText("7")).toBeVisible()
    expect(screen.getByText("Completed courses")).toBeVisible()
    expect(screen.getByText("Last 12 months")).toBeVisible()
  })

  test("renders no hint line without a hint", () => {
    renderUi(<StatTile data-testid="tile" label="Completed courses" value={7} />)
    expect(screen.getByTestId("tile").children).toHaveLength(2)
  })

  test("is a group named by ariaLabel when it is not a link", () => {
    renderUi(<StatTile label="Awaiting review" value={3} ariaLabel="Awaiting review: 3" />)
    expect(screen.getByRole("group", { name: "Awaiting review: 3" })).toBeInTheDocument()
    expect(screen.queryByRole("link")).not.toBeInTheDocument()
  })

  test("becomes one link over the whole tile, hint included", () => {
    renderUi(<StatTile label="Certificates" value={2} hint="1 new" href="/profile/certificates" />)
    const link = screen.getByRole("link", { name: "2 Certificates 1 new" })
    expect(link).toHaveAttribute("href", "/profile/certificates")
  })

  test("names the link by ariaLabel when one is given", () => {
    renderUi(
      <StatTile
        label="Certificates"
        value={2}
        ariaLabel="Certificates: 2"
        href="/profile/certificates"
      />,
    )
    expect(screen.getByRole("link", { name: "Certificates: 2" })).toBeInTheDocument()
  })

  test("leaves the link colors to the tile", () => {
    renderUi(<StatTile label="Certificates" value={2} href="/profile/certificates" />)
    expect(screen.getByRole("link")).toHaveStyle({ textDecoration: "none" })
  })

  test("has no axe violations", async () => {
    const { container } = renderUi(
      <StatTileList ariaLabel="Overview">
        <StatTile label="Completed courses" value={7} hint="Last 12 months" />
        <StatTile label="Certificates" value={2} hint="1 new" href="/profile/certificates" />
        <StatTile label="Awaiting review" value={3} ariaLabel="Awaiting review: 3" />
      </StatTileList>,
    )
    expect(await axe(container)).toHaveNoViolations()
  })
})
