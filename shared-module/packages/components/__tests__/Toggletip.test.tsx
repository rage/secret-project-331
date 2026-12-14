"use client"

import { act, fireEvent, screen } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { axe, toHaveNoViolations } from "jest-axe"

import { Toggletip } from "../src/components/Toggletip"
import { renderUi } from "./testUtils"

const renderTwo = () =>
  renderUi(
    <>
      <Toggletip aria-label="About points" trigger="?">
        <span id="points-sentence">7.5 of 12 points.</span>
        <span aria-hidden="true">key</span>
      </Toggletip>
      <Toggletip aria-label="Not open yet" trigger="L" describedBy={null}>
        Not open yet
      </Toggletip>
      <button type="button">Elsewhere</button>
    </>,
  )

const renderQuiet = () =>
  renderUi(
    <Toggletip aria-label="Not open yet" trigger="L" opensOnFocus={false}>
      Opens at 4 points.
    </Toggletip>,
  )

expect.extend(toHaveNoViolations)

describe("Toggletip", () => {
  afterEach(() => {
    jest.useRealTimers()
  })

  test("is a collapsed button described by its content while closed", () => {
    renderTwo()
    const trigger = screen.getByRole("button", { name: "About points" })
    expect(trigger).toHaveAttribute("aria-expanded", "false")
    expect(trigger).not.toHaveAttribute("aria-haspopup")
    expect(trigger).toHaveAccessibleDescription("7.5 of 12 points.")
    expect(screen.queryByRole("tooltip")).not.toBeInTheDocument()
    expect(screen.getByText("7.5 of 12 points.")).not.toBeVisible()
  })

  test("renders its content right after the trigger, not in a portal", () => {
    renderTwo()
    const trigger = screen.getByRole("button", { name: "About points" })
    expect(trigger.nextElementSibling).toContainElement(screen.getByText("7.5 of 12 points."))
  })

  test("adds no description when the content repeats the name", () => {
    renderTwo()
    expect(screen.getByRole("button", { name: "Not open yet" })).not.toHaveAttribute(
      "aria-describedby",
    )
  })

  test("toggles on press", () => {
    renderTwo()
    const trigger = screen.getByRole("button", { name: "About points" })
    fireEvent.click(trigger)
    expect(trigger).toHaveAttribute("aria-expanded", "true")
    expect(screen.getByText("7.5 of 12 points.")).toBeVisible()
    fireEvent.click(trigger)
    expect(trigger).toHaveAttribute("aria-expanded", "false")
  })

  test("opens on keyboard focus and closes when focus moves on", async () => {
    const user = userEvent.setup()
    renderTwo()
    await user.tab()
    const trigger = screen.getByRole("button", { name: "About points" })
    expect(trigger).toHaveFocus()
    expect(trigger).toHaveAttribute("aria-expanded", "true")
    await user.tab()
    expect(trigger).toHaveAttribute("aria-expanded", "false")
  })

  test("keeps a focus-opened toggletip open on the first Enter, then closes on the next", async () => {
    const user = userEvent.setup()
    renderTwo()
    await user.tab()
    const trigger = screen.getByRole("button", { name: "About points" })
    await user.keyboard("{Enter}")
    expect(trigger).toHaveAttribute("aria-expanded", "true")
    await user.keyboard("{Enter}")
    expect(trigger).toHaveAttribute("aria-expanded", "false")
  })

  describe("without opensOnFocus", () => {
    test("keyboard focus does not open it but still describes it", async () => {
      const user = userEvent.setup()
      renderQuiet()
      await user.tab()
      const trigger = screen.getByRole("button", { name: "Not open yet" })
      expect(trigger).toHaveFocus()
      expect(trigger).toHaveAttribute("aria-expanded", "false")
      expect(trigger).toHaveAccessibleDescription("Opens at 4 points.")
    })

    test("Enter and Space toggle it, and Escape closes it", async () => {
      const user = userEvent.setup()
      renderQuiet()
      await user.tab()
      const trigger = screen.getByRole("button", { name: "Not open yet" })
      await user.keyboard("{Enter}")
      expect(trigger).toHaveAttribute("aria-expanded", "true")
      await user.keyboard("{Enter}")
      expect(trigger).toHaveAttribute("aria-expanded", "false")
      await user.keyboard(" ")
      expect(trigger).toHaveAttribute("aria-expanded", "true")
      await user.keyboard("{Escape}")
      expect(trigger).toHaveAttribute("aria-expanded", "false")
    })

    test("hover still opens it after the delay", () => {
      jest.useFakeTimers()
      renderQuiet()
      const trigger = screen.getByRole("button", { name: "Not open yet" })
      fireEvent.mouseEnter(trigger)
      act(() => {
        jest.advanceTimersByTime(150)
      })
      expect(trigger).toHaveAttribute("aria-expanded", "true")
    })
  })

  test("closes on Escape pressed anywhere", () => {
    renderTwo()
    const trigger = screen.getByRole("button", { name: "About points" })
    fireEvent.click(trigger)
    fireEvent.keyDown(document.body, { key: "Escape" })
    expect(trigger).toHaveAttribute("aria-expanded", "false")
  })

  test("keeps only one open at a time", () => {
    renderTwo()
    const points = screen.getByRole("button", { name: "About points" })
    const notOpen = screen.getByRole("button", { name: "Not open yet" })
    fireEvent.click(points)
    fireEvent.click(notOpen)
    expect(points).toHaveAttribute("aria-expanded", "false")
    expect(notOpen).toHaveAttribute("aria-expanded", "true")
  })

  test("opens on hover after a delay and lets the pointer move into it", () => {
    jest.useFakeTimers()
    renderTwo()
    const trigger = screen.getByRole("button", { name: "About points" })
    fireEvent.mouseEnter(trigger)
    expect(trigger).toHaveAttribute("aria-expanded", "false")
    act(() => {
      jest.advanceTimersByTime(150)
    })
    expect(trigger).toHaveAttribute("aria-expanded", "true")

    const content = screen.getByText("7.5 of 12 points.").parentElement as HTMLElement
    fireEvent.mouseLeave(trigger)
    act(() => {
      jest.advanceTimersByTime(100)
    })
    fireEvent.mouseEnter(content)
    act(() => {
      jest.advanceTimersByTime(1000)
    })
    expect(trigger).toHaveAttribute("aria-expanded", "true")

    fireEvent.mouseLeave(content)
    act(() => {
      jest.advanceTimersByTime(300)
    })
    expect(trigger).toHaveAttribute("aria-expanded", "false")
  })

  test("stays open after a click even when the pointer leaves", () => {
    jest.useFakeTimers()
    renderTwo()
    const trigger = screen.getByRole("button", { name: "About points" })
    fireEvent.mouseEnter(trigger)
    fireEvent.click(trigger)
    fireEvent.mouseLeave(trigger)
    act(() => {
      jest.advanceTimersByTime(1000)
    })
    expect(trigger).toHaveAttribute("aria-expanded", "true")
  })

  test("a text trigger is named by its visible text", () => {
    renderUi(
      <Toggletip triggerVariant="text" trigger="How to read this" triggerIcon={<svg />}>
        Green is what you have.
      </Toggletip>,
    )
    const trigger = screen.getByRole("button", { name: "How to read this" })
    expect(trigger).not.toHaveAttribute("aria-label")
    expect(trigger).toHaveAttribute("aria-expanded", "false")
    expect(trigger).toHaveAccessibleDescription("Green is what you have.")
  })

  test("a text trigger opens with Enter and Space and closes with Escape, keeping focus", async () => {
    const user = userEvent.setup()
    renderUi(
      <Toggletip triggerVariant="text" trigger="How to read this" opensOnFocus={false}>
        Green is what you have.
      </Toggletip>,
    )
    const trigger = screen.getByRole("button", { name: "How to read this" })
    await user.tab()
    expect(trigger).toHaveFocus()
    await user.keyboard("{Enter}")
    expect(screen.getByText("Green is what you have.")).toBeVisible()
    await user.keyboard("{Escape}")
    expect(screen.getByText("Green is what you have.")).not.toBeVisible()
    expect(trigger).toHaveFocus()
    await user.keyboard(" ")
    expect(screen.getByText("Green is what you have.")).toBeVisible()
  })

  test("placement anchors the content under the trigger", () => {
    renderUi(
      <Toggletip aria-label="About points" trigger="?" placement="below-end">
        7.5 of 12 points.
      </Toggletip>,
    )
    const trigger = screen.getByRole("button", { name: "About points" })
    const content = trigger.nextElementSibling
    expect(content).toHaveStyle({ position: "absolute", insetInlineEnd: "0" })
    // oxlint-disable-next-line testing-library/no-node-access
    expect(trigger.parentElement).toHaveStyle({ position: "relative" })
  })

  test("without placement the content is left for the caller to position", () => {
    renderUi(
      <Toggletip aria-label="About points" trigger="?">
        7.5 of 12 points.
      </Toggletip>,
    )
    const content = screen.getByRole("button", { name: "About points" }).nextElementSibling
    expect(content).not.toHaveStyle({ position: "absolute" })
  })

  test("draws its content with defined tokens", () => {
    renderUi(
      <Toggletip aria-label="About points" trigger="?">
        7.5 of 12 points.
      </Toggletip>,
    )
    const content = screen.getByRole("button", { name: "About points" }).nextElementSibling
    expect(content).toHaveStyle({
      zIndex: "var(--layer-overlay)",
      background: "var(--surface-raised)",
    })
  })

  test("has no axe violations with either trigger, open", async () => {
    const user = userEvent.setup()
    const { container } = renderUi(
      <>
        <Toggletip aria-label="About points" trigger="?">
          7.5 of 12 points.
        </Toggletip>
        <Toggletip triggerVariant="text" trigger="How to read this" placement="below-start">
          Green is what you have.
        </Toggletip>
      </>,
    )
    await user.click(screen.getByRole("button", { name: "How to read this" }))
    expect(await axe(container)).toHaveNoViolations()
  })
})
