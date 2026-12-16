"use client"

import { screen } from "@testing-library/react"
import { axe, toHaveNoViolations } from "jest-axe"

import { EmptyState } from "../src/components/EmptyState"
import { renderUi } from "./testUtils"

expect.extend(toHaveNoViolations)

describe("EmptyState", () => {
  test("block layout shows the icon, title and hint", async () => {
    const { container } = renderUi(
      <EmptyState icon={<span>*</span>} title="No documents" hint="Run a check first." />,
    )
    expect(screen.getByText("No documents")).toBeInTheDocument()
    expect(screen.getByText("Run a check first.")).toBeInTheDocument()
    expect(screen.getByText("*").parentElement).toHaveAttribute("aria-hidden", "true")
    expect(await axe(container)).toHaveNoViolations()
  })

  test("inline layout is text only and keeps its action", async () => {
    const { container } = renderUi(
      <EmptyState
        layout="inline"
        icon={<span>*</span>}
        title="No checks with this status."
        action={<button type="button">Show all</button>}
      />,
    )
    expect(screen.getByText("No checks with this status.")).toBeInTheDocument()
    expect(screen.queryByText("*")).not.toBeInTheDocument()
    expect(screen.getByRole("button", { name: "Show all" })).toBeInTheDocument()
    expect(await axe(container)).toHaveNoViolations()
  })
})
