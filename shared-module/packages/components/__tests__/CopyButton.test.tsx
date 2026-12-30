"use client"

import { act, screen, waitFor } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { axe, toHaveNoViolations } from "jest-axe"

import { CopyButton } from "../src/components/CopyButton"
import { renderUi } from "./testUtils"

expect.extend(toHaveNoViolations)

describe("CopyButton", () => {
  let writeText: jest.Mock

  /** user-event installs its own clipboard on setup, so the mock goes in after it. */
  function setupUser() {
    const user = userEvent.setup({ advanceTimers: jest.advanceTimersByTime })
    Object.defineProperty(navigator, "clipboard", { value: { writeText }, configurable: true })
    return user
  }

  beforeEach(() => {
    jest.useFakeTimers()
    writeText = jest.fn().mockResolvedValue(undefined)
  })

  afterEach(() => {
    jest.useRealTimers()
  })

  test("defaults its name to Copy and has no axe violations", async () => {
    jest.useRealTimers()
    const { container } = renderUi(<CopyButton value="abc" />)
    expect(screen.getByRole("button", { name: "Copy" })).toBeInTheDocument()
    expect(await axe(container)).toHaveNoViolations()
  })

  test("copies from the keyboard, announces Copied, and reverts after two seconds", async () => {
    const user = setupUser()
    renderUi(<CopyButton value="hy-CUR-140212345" label="Copy realisation id" />)

    await user.tab()
    expect(screen.getByRole("button", { name: "Copy realisation id" })).toHaveFocus()
    await user.keyboard("{Enter}")

    expect(writeText).toHaveBeenCalledWith("hy-CUR-140212345")
    const live = document.querySelector('[aria-live="polite"]')
    await waitFor(() => expect(live).toHaveTextContent("Copied"))
    expect(document.querySelector('[data-status="copied"]')).not.toBeNull()

    act(() => {
      jest.advanceTimersByTime(2000)
    })
    expect(live).toBeEmptyDOMElement()
    expect(document.querySelector('[data-status="idle"]')).not.toBeNull()
  })

  test("renders its tooltip as a manual popover outside the button", async () => {
    const user = setupUser()
    renderUi(<CopyButton value="x" label="Copy id" />)
    await user.click(screen.getByRole("button", { name: "Copy id" }))

    const tooltip = document.querySelector("[popover]")
    expect(tooltip).toHaveAttribute("popover", "manual")
    expect(tooltip).toHaveAttribute("data-show", "true")
    await waitFor(() => expect(tooltip).toHaveTextContent("Copied"))
    expect(screen.getByRole("button", { name: "Copy id" })).not.toContainElement(
      tooltip as HTMLElement,
    )
  })

  test("announces a failure when no clipboard path works", async () => {
    writeText.mockRejectedValue(new Error("denied"))
    document.execCommand = jest.fn().mockReturnValue(false)
    const user = setupUser()
    renderUi(<CopyButton value="x" label="Copy id" />)
    await user.click(screen.getByRole("button", { name: "Copy id" }))
    await waitFor(() =>
      expect(document.querySelector('[aria-live="polite"]')).toHaveTextContent("Copy failed"),
    )
  })

  test("stays focusable but does not copy while disabled", async () => {
    const user = setupUser()
    renderUi(<CopyButton value="x" label="Copy id" disabled disabledReason="Reveal it first" />)
    await user.tab()
    const button = screen.getByRole("button", { name: "Copy id" })
    expect(button).toHaveFocus()
    expect(button).toHaveAttribute("aria-disabled", "true")
    await user.keyboard("{Enter}")
    expect(writeText).not.toHaveBeenCalled()
    expect(document.querySelector("[popover]")).toHaveTextContent("Reveal it first")
  })
})
