"use client"

import { screen, within } from "@testing-library/react"
import { axe, toHaveNoViolations } from "jest-axe"

import { Stepper } from "../src/components/Stepper"
import { renderUi } from "./testUtils"

expect.extend(toHaveNoViolations)

/** Whether emotion's rules for the item draw its connector in the reached color. */
function hasReachedConnector(item: HTMLElement): boolean {
  const rules = Array.from(document.styleSheets).flatMap((sheet) => Array.from(sheet.cssRules))
  return [...item.classList].some((name) =>
    rules.some(
      (rule) =>
        rule.cssText.includes(`.${name}:not(:first-child)::before`) &&
        rule.cssText.includes("--stepper-connector-reached"),
    ),
  )
}

const STEPS = [{ label: "Choose" }, { label: "Review" }, { label: "Confirm" }]

describe("Stepper", () => {
  test("is a list with the current step marked", () => {
    renderUi(<Stepper aria-label="Progress" steps={STEPS} currentStep={1} />)
    const items = within(screen.getByRole("list", { name: "Progress" })).getAllByRole("listitem")
    expect(items).toHaveLength(3)
    expect(items[0]).not.toHaveAttribute("aria-current")
    expect(items[1]).toHaveAttribute("aria-current", "step")
    expect(items[2]).not.toHaveAttribute("aria-current")
  })

  test("announces completed steps only", () => {
    renderUi(<Stepper steps={STEPS} currentStep={2} />)
    expect(screen.getAllByText("(completed)")).toHaveLength(2)
    expect(screen.getByText("Confirm")).not.toHaveTextContent("completed")
  })

  test("per-step state overrides the derived one", () => {
    renderUi(
      <Stepper
        steps={[{ label: "A" }, { label: "B", state: "done" }, { label: "C" }]}
        currentStep={0}
      />,
    )
    const items = screen.getAllByRole("listitem")
    expect(items[0]).toHaveAttribute("aria-current", "step")
    expect(items[1]).toHaveTextContent("completed")
    expect(items[2]).not.toHaveTextContent("completed")
  })

  test("draws a skipped step with a dash and announces it as not needed", () => {
    renderUi(
      <Stepper
        steps={[{ label: "A" }, { label: "B", state: "skipped" }, { label: "C" }]}
        currentStep={2}
      />,
    )
    const skipped = screen.getAllByRole("listitem")[1]!
    expect(skipped).toHaveTextContent("B (not needed)")
    expect(skipped).not.toHaveTextContent("completed")
    expect(skipped.querySelector('[aria-hidden="true"]')).toHaveTextContent("–")
  })

  test("shows the answer under a done or skipped step only", () => {
    renderUi(
      <Stepper
        steps={[
          { label: "Find", answer: "Not on the list" },
          { label: "Check", state: "skipped", answer: "Not needed" },
          { label: "Summary", answer: "Hidden on the current step" },
          { label: "Later", answer: "Hidden on an upcoming step" },
        ]}
        currentStep={2}
      />,
    )
    expect(screen.getByText("Not on the list")).toBeInTheDocument()
    expect(screen.getByText("Not needed")).toBeInTheDocument()
    expect(screen.queryByText("Hidden on the current step")).not.toBeInTheDocument()
    expect(screen.queryByText("Hidden on an upcoming step")).not.toBeInTheDocument()
  })

  test("colors a connector only between two reached steps", () => {
    renderUi(
      <Stepper
        steps={[
          { label: "A" },
          { label: "B" },
          { label: "C", state: "skipped" },
          { label: "D", state: "done" },
          { label: "E" },
        ]}
        currentStep={4}
      />,
    )
    const items = screen.getAllByRole("listitem")
    expect(items.map((item) => hasReachedConnector(item))).toEqual([
      false,
      true,
      false,
      false,
      true,
    ])
  })

  test("has no axe violations with done, skipped, current and upcoming steps", async () => {
    const { container } = renderUi(
      <Stepper
        aria-label="Progress"
        steps={[
          { label: "A", answer: "Found" },
          { label: "B", state: "skipped", answer: "Not needed" },
          { label: "C" },
          { label: "D" },
        ]}
        currentStep={2}
      />,
    )
    expect(await axe(container)).toHaveNoViolations()
  })
})
