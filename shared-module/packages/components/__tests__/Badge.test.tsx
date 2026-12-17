"use client"

import { screen } from "@testing-library/react"
import { axe, toHaveNoViolations } from "jest-axe"

import { Badge } from "../src/components/Badge"
import { renderUi } from "./testUtils"

expect.extend(toHaveNoViolations)

describe("Badge", () => {
  test("renders without a description by default", () => {
    renderUi(<Badge>Active</Badge>)
    const badge = screen.getByText("Active")
    expect(badge).toBeInTheDocument()
    expect(badge).not.toHaveAttribute("aria-describedby")
  })

  test("wires a description via aria-describedby rather than title", () => {
    renderUi(<Badge description="Paused for the summer break.">Paused</Badge>)
    expect(screen.getByText("Paused")).toHaveAccessibleDescription("Paused for the summer break.")
  })

  test("renders the description as visible text", () => {
    renderUi(<Badge description="27 students received support.">27 with support</Badge>)
    expect(screen.getByText("27 students received support.")).toBeVisible()
  })
})

describe("Badge accessibility", () => {
  test.each(["neutral", "info", "success", "warning", "danger"] as const)(
    "%s has no axe violations",
    async (tone) => {
      const { container } = renderUi(
        <Badge tone={tone} description="Since 2026-12-03">
          Status
        </Badge>,
      )
      expect(await axe(container)).toHaveNoViolations()
    },
  )
})
