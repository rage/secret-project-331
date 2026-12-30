"use client"

import { screen } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { axe, toHaveNoViolations } from "jest-axe"
import React from "react"

import { FilterChip, FilterChipGroup } from "../src/components/FilterChipGroup"
import { renderUi } from "./testUtils"

expect.extend(toHaveNoViolations)

const OPTIONS = [
  { id: "open", label: "Open", count: 2 },
  { id: "problems", label: "Problems", count: 1 },
  { id: "all", label: "All", count: 32 },
]

function SingleHarness({ onChange }: { onChange?: (value: string) => void }) {
  const [value, setValue] = React.useState("open")
  return (
    <FilterChipGroup
      label="Check status"
      selectionMode="single"
      options={OPTIONS}
      value={value}
      onChange={(next) => {
        setValue(next)
        onChange?.(next)
      }}
    />
  )
}

function MultipleHarness() {
  const [value, setValue] = React.useState<ReadonlySet<string>>(new Set(["open"]))
  return (
    <FilterChipGroup
      label="Check status"
      selectionMode="multiple"
      options={OPTIONS}
      value={value}
      onChange={setValue}
    />
  )
}

describe("FilterChipGroup", () => {
  test("single selection is a radio group with counts in each name", async () => {
    const { container } = renderUi(<SingleHarness />)
    expect(screen.getByRole("radiogroup", { name: "Check status" })).toBeInTheDocument()
    expect(screen.getByRole("radio", { name: "Open 2" })).toBeChecked()
    expect(screen.getByRole("radio", { name: "All 32" })).not.toBeChecked()
    expect(await axe(container)).toHaveNoViolations()
  })

  test("single selection moves with the arrow keys", async () => {
    const user = userEvent.setup()
    const onChange = jest.fn()
    renderUi(<SingleHarness onChange={onChange} />)
    await user.tab()
    expect(screen.getByRole("radio", { name: "Open 2" })).toHaveFocus()
    await user.keyboard("{ArrowRight}")
    expect(onChange).toHaveBeenLastCalledWith("problems")
    expect(screen.getByRole("radio", { name: "Problems 1" })).toBeChecked()
    expect(screen.getByRole("radio", { name: "Problems 1" })).toHaveFocus()
  })

  test("multiple selection is a group of toggle buttons", async () => {
    const user = userEvent.setup()
    const { container } = renderUi(<MultipleHarness />)
    expect(screen.getByRole("group", { name: "Check status" })).toBeInTheDocument()
    const open = screen.getByRole("button", { name: "Open 2" })
    const all = screen.getByRole("button", { name: "All 32" })
    expect(open).toHaveAttribute("aria-pressed", "true")

    await user.tab()
    await user.tab()
    await user.tab()
    expect(all).toHaveFocus()
    await user.keyboard(" ")
    expect(all).toHaveAttribute("aria-pressed", "true")
    expect(open).toHaveAttribute("aria-pressed", "true")

    await user.click(open)
    expect(open).toHaveAttribute("aria-pressed", "false")
    expect(await axe(container)).toHaveNoViolations()
  })
})

describe("FilterChip", () => {
  test("toggles from the keyboard", async () => {
    const user = userEvent.setup()
    const onChange = jest.fn()
    const { container } = renderUi(
      <FilterChip
        label="Filter to these modules"
        count={3}
        isSelected={false}
        onChange={onChange}
      />,
    )
    await user.tab()
    await user.keyboard("{Enter}")
    expect(onChange).toHaveBeenCalledWith(true)
    expect(screen.getByRole("button", { name: "Filter to these modules 3" })).toHaveAttribute(
      "aria-pressed",
      "false",
    )
    expect(await axe(container)).toHaveNoViolations()
  })
})
