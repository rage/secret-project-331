"use client"

import { screen } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { axe, toHaveNoViolations } from "jest-axe"

import { InlineLoadError } from "../src/components/InlineLoadError"
import { renderUi } from "./testUtils"

expect.extend(toHaveNoViolations)

describe("InlineLoadError", () => {
  test("is plain text with no live region by default", () => {
    renderUi(
      <InlineLoadError data-testid="note">Older courses could not be loaded.</InlineLoadError>,
    )
    const note = screen.getByTestId("note")
    expect(note).toHaveTextContent("Older courses could not be loaded.")
    expect(note).not.toHaveAttribute("role")
    expect(screen.queryByRole("button")).not.toBeInTheDocument()
  })

  test("announces politely when asked to", () => {
    renderUi(<InlineLoadError announce>Older courses could not be loaded.</InlineLoadError>)
    expect(screen.getByRole("status")).toHaveTextContent("Older courses could not be loaded.")
  })

  test("Retry is a button that works with Enter and Space", async () => {
    const user = userEvent.setup()
    const onRetry = jest.fn()
    renderUi(
      <InlineLoadError onRetry={onRetry}>Older courses could not be loaded.</InlineLoadError>,
    )
    await user.tab()
    expect(screen.getByRole("button", { name: "Retry" })).toHaveFocus()
    await user.keyboard("{Enter}")
    await user.keyboard(" ")
    expect(onRetry).toHaveBeenCalledTimes(2)
  })

  test("has no axe violations", async () => {
    const { container } = renderUi(
      <InlineLoadError onRetry={() => {}}>Older courses could not be loaded.</InlineLoadError>,
    )
    expect(await axe(container)).toHaveNoViolations()
  })
})
