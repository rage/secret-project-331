"use client"

import { screen } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { axe, toHaveNoViolations } from "jest-axe"

import { Disclosure } from "../src/components/Disclosure"
import { renderUi } from "./testUtils"

expect.extend(toHaveNoViolations)

describe("Disclosure", () => {
  test("is a collapsed button that controls a hidden panel", () => {
    renderUi(<Disclosure title="Details">Body</Disclosure>)
    const trigger = screen.getByRole("button", { name: "Details" })
    expect(trigger).toHaveAttribute("aria-expanded", "false")
    expect(screen.queryByText("Body")).not.toBeInTheDocument()
  })

  test("Enter and Space toggle it", async () => {
    const user = userEvent.setup()
    renderUi(<Disclosure title="Details">Body</Disclosure>)
    const trigger = screen.getByRole("button", { name: "Details" })
    await user.tab()
    expect(trigger).toHaveFocus()
    await user.keyboard("{Enter}")
    expect(trigger).toHaveAttribute("aria-expanded", "true")
    expect(screen.getByRole("region", { name: "Details" })).toHaveTextContent("Body")
    await user.keyboard(" ")
    expect(trigger).toHaveAttribute("aria-expanded", "false")
  })

  test("has no axe violations, open or closed", async () => {
    const { container } = renderUi(
      <>
        <Disclosure title="Closed">Body</Disclosure>
        <Disclosure title="Open" defaultExpanded>
          Body
        </Disclosure>
      </>,
    )
    expect(await axe(container)).toHaveNoViolations()
  })
})
