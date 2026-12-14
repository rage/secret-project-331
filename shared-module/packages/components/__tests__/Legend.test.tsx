"use client"

import { screen, within } from "@testing-library/react"
import { axe, toHaveNoViolations } from "jest-axe"

import { Legend, type LegendItem } from "../src/components/Legend"
import { renderUi } from "./testUtils"

expect.extend(toHaveNoViolations)

const items: LegendItem[] = [
  { key: "given", label: "you have", tone: "progress" },
  { key: "missing", label: "missing from the requirement", tone: "missing" },
  { key: "rest", label: "the rest of the chapter", tone: "trackTinted" },
]

describe("Legend", () => {
  test("is a named list with one item per part", () => {
    renderUi(<Legend items={items} aria-label="Bar colors" />)
    const list = screen.getByRole("list", { name: "Bar colors" })
    expect(within(list).getAllByRole("listitem")).toHaveLength(3)
    expect(within(list).getByText("missing from the requirement")).toBeVisible()
  })

  test("keeps the swatches out of the accessibility tree", () => {
    const { container } = renderUi(<Legend items={items} />)
    // oxlint-disable-next-line testing-library/no-container, testing-library/no-node-access
    const swatches = container.querySelectorAll("[data-legend-swatch]")
    expect(swatches).toHaveLength(3)
    for (const swatch of swatches) {
      expect(swatch).toHaveAttribute("aria-hidden", "true")
    }
  })

  test("draws a tone swatch from that tone's fill and border tokens", () => {
    const { container } = renderUi(<Legend items={items} />)
    // oxlint-disable-next-line testing-library/no-container, testing-library/no-node-access
    const missing = container.querySelector("[data-legend-swatch='missing']")
    expect(missing).toHaveStyle({
      background: "var(--tone-missing-fill)",
      boxShadow: "inset 0 0 0 1px var(--tone-missing-border)",
    })
  })

  test("draws a custom color with the indicator ring", () => {
    const { container } = renderUi(
      <Legend items={[{ key: "series", label: "Series A", color: "rgb(1, 2, 3)" }]} />,
    )
    // oxlint-disable-next-line testing-library/no-container, testing-library/no-node-access
    expect(container.querySelector("[data-legend-swatch='color']")).toHaveStyle({
      background: "rgb(1, 2, 3)",
      boxShadow: "inset 0 0 0 1px var(--border-indicator)",
    })
  })

  test.each(["horizontal", "vertical"] as const)(
    "has no axe violations: %s",
    async (orientation) => {
      const { container } = renderUi(
        <Legend items={items} orientation={orientation} aria-label="Bar colors" />,
      )
      expect(await axe(container)).toHaveNoViolations()
    },
  )
})
