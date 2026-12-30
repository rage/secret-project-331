"use client"

import { screen } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { axe, toHaveNoViolations } from "jest-axe"

import { Checkbox } from "../src/components/Checkbox"
import { Radio } from "../src/components/Radio"
import { RadioGroup } from "../src/components/RadioGroup"
import { Switch } from "../src/components/Switch"
import { renderBooleanField, renderUi, renderWithForm } from "./testUtils"

expect.extend(toHaveNoViolations)

const HOUSE_RING = "var(--focus-ring-width) solid var(--focus-ring-color)"

/** The drawn indicator after the focused input: the box, the circle or the switch track. */
function indicatorAfter(input: HTMLElement): HTMLElement {
  return input.nextElementSibling as HTMLElement
}

async function expectRingOnKeyboardFocus(input: HTMLElement) {
  const indicator = indicatorAfter(input)
  expect(getComputedStyle(indicator).outline).not.toBe(HOUSE_RING)
  await userEvent.setup().tab()
  expect(input).toHaveFocus()
  expect(indicator).toHaveAttribute("data-focus-visible", "true")
  expect(getComputedStyle(indicator).outline).toBe(HOUSE_RING)
  expect(getComputedStyle(indicator).outlineOffset).toBe("var(--focus-ring-offset)")
}

describe("checkable focus ring", () => {
  test("a checkbox draws the house focus ring on keyboard focus", async () => {
    renderBooleanField((control) => (
      <Checkbox name="f" control={control} label="Email the student" />
    ))
    await expectRingOnKeyboardFocus(screen.getByRole("checkbox", { name: "Email the student" }))
  })

  test("a focused checkbox has no axe violations", async () => {
    const { container } = renderBooleanField((control) => (
      <Checkbox name="f" control={control} label="I judge these to be the same person" />
    ))
    await userEvent.setup().tab()
    expect(await axe(container)).toHaveNoViolations()
  })

  test("a radio in a group draws the house focus ring on keyboard focus", async () => {
    renderWithForm<{ r: string }>(
      (control) => (
        <RadioGroup name="r" control={control} label="What did you find?">
          <Radio label="Enrolled" value="enrolled" />
          <Radio label="Not enrolled" value="not-enrolled" />
        </RadioGroup>
      ),
      { defaultValues: { r: "enrolled" } },
    )
    await expectRingOnKeyboardFocus(screen.getByRole("radio", { name: "Enrolled" }))
  })

  test("a standalone radio draws the house focus ring on keyboard focus", async () => {
    renderUi(<Radio label="No other account found" name="account" value="none" />)
    await expectRingOnKeyboardFocus(screen.getByRole("radio", { name: "No other account found" }))
  })

  test("a switch draws the house focus ring on keyboard focus", async () => {
    renderBooleanField((control) => <Switch name="f" control={control} label="Share profile" />)
    const input = screen.getByRole("switch", { name: "Share profile" })
    await userEvent.setup().tab()
    expect(input).toHaveFocus()
    const track = input.closest("label")!.querySelector('[data-focus-visible="true"]')!
    expect(getComputedStyle(track).outline).toBe(HOUSE_RING)
  })
})
