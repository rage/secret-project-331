"use client"

import { screen } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { axe, toHaveNoViolations } from "jest-axe"

import { SectionCard } from "../src/components/SectionCard"
import { renderUi } from "./testUtils"

expect.extend(toHaveNoViolations)

describe("SectionCard", () => {
  test("names the section after its heading and shows the header slots", async () => {
    const { container } = renderUi(
      <SectionCard
        title="AYTKT21018"
        titleAside={<span>Data Analysis Project</span>}
        meta="Checked 4 hours ago"
        actions={<a href="https://sisu.example.com/raw">Raw Sisu data</a>}
      >
        <p>Body</p>
      </SectionCard>,
    )
    expect(screen.getByRole("region", { name: "AYTKT21018" })).toBeInTheDocument()
    expect(screen.getByRole("heading", { level: 2, name: "AYTKT21018" })).toBeInTheDocument()
    expect(screen.getByText("Checked 4 hours ago")).toBeInTheDocument()
    expect(screen.getByRole("link", { name: "Raw Sisu data" })).toBeInTheDocument()
    expect(await axe(container)).toHaveNoViolations()
  })

  test("uses the given heading level and id", () => {
    renderUi(
      <SectionCard title="Sync" headingLevel={3} titleId="sync-heading">
        <p>Body</p>
      </SectionCard>,
    )
    expect(screen.getByRole("heading", { level: 3, name: "Sync" })).toHaveAttribute(
      "id",
      "sync-heading",
    )
  })

  test("collapsible: the title is a button that toggles the body from the keyboard", async () => {
    const user = userEvent.setup()
    const { container } = renderUi(
      <SectionCard title="Identifiers" collapsible meta="3 identifiers">
        <p>Registration id</p>
      </SectionCard>,
    )
    const trigger = screen.getByRole("button", { name: "Identifiers" })
    expect(trigger).toHaveAttribute("aria-expanded", "false")
    expect(screen.getByText("Registration id")).not.toBeVisible()

    await user.tab()
    expect(trigger).toHaveFocus()
    await user.keyboard("{Enter}")
    expect(trigger).toHaveAttribute("aria-expanded", "true")
    expect(screen.getByText("Registration id")).toBeVisible()

    await user.keyboard(" ")
    expect(trigger).toHaveAttribute("aria-expanded", "false")
    expect(await axe(container)).toHaveNoViolations()
  })

  test("collapsible honors controlled state", async () => {
    const user = userEvent.setup()
    const onExpandedChange = jest.fn()
    renderUi(
      <SectionCard title="Running late" collapsible expanded onExpandedChange={onExpandedChange}>
        <p>Rows</p>
      </SectionCard>,
    )
    expect(screen.getByText("Rows")).toBeVisible()
    await user.click(screen.getByRole("button", { name: "Running late" }))
    expect(onExpandedChange).toHaveBeenCalledWith(false)
    expect(screen.getByText("Rows")).toBeVisible()
  })

  test("without a title it is a plain unnamed box", () => {
    renderUi(
      <SectionCard>
        <p>Nothing needs a human</p>
      </SectionCard>,
    )
    expect(screen.queryByRole("heading")).not.toBeInTheDocument()
    expect(screen.getByText("Nothing needs a human")).toBeInTheDocument()
  })
})
