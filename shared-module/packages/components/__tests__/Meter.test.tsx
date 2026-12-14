"use client"

import { screen } from "@testing-library/react"
import { axe, toHaveNoViolations } from "jest-axe"

import { Meter, MeterInline } from "../src/components/Meter"
import { renderUi } from "./testUtils"

expect.extend(toHaveNoViolations)

// oxlint-disable-next-line testing-library/no-node-access
const part = (root: HTMLElement, name: string) => root.querySelector(`[data-meter-${name}]`)

describe("Meter", () => {
  test("is a meter by default", () => {
    renderUi(<Meter label="Storage" value={3} maxValue={10} valueLabel="3 of 10 GB" />)
    const meter = screen.getByRole("meter", { name: "Storage" })
    expect(meter).toHaveAttribute("aria-valuetext", "3 of 10 GB")
    expect(screen.queryByRole("progressbar")).not.toBeInTheDocument()
  })

  test("is a progressbar for progress toward a goal", () => {
    renderUi(<Meter kind="progress" label="Points" value={12} maxValue={20} valueLabel="12 / 20" />)
    const bar = screen.getByRole("progressbar", { name: "Points" })
    expect(bar).toHaveAttribute("aria-valuenow", "12")
    expect(bar).toHaveAttribute("aria-valuetext", "12 / 20")
    expect(screen.queryByRole("meter")).not.toBeInTheDocument()
  })

  test("shows valueText in place of the accessible value text", () => {
    renderUi(
      <Meter
        kind="progress"
        label="Points"
        value={7}
        maxValue={12}
        valueLabel="7 of 12 points. 2 more to pass."
        valueText="7 / 12"
      />,
    )
    expect(screen.getByRole("progressbar")).toHaveAttribute(
      "aria-valuetext",
      "7 of 12 points. 2 more to pass.",
    )
    expect(screen.getByText("7 / 12")).toBeVisible()
    expect(screen.queryByText("7 of 12 points. 2 more to pass.")).not.toBeInTheDocument()
  })

  test("draws the missing zone as its own edged segment up to the requirement", () => {
    renderUi(<Meter label="Points" value={3} maxValue={12} missingUntil={6} />)
    const meter = screen.getByRole("meter")
    const zone = part(meter, "missing")
    expect(zone).toHaveStyle({
      width: "50%",
      background: "var(--tone-missing-fill)",
      boxShadow: "inset 0 0 0 1px var(--tone-missing-border)",
    })
    expect(getComputedStyle(zone!).borderInlineEnd).toBe("2px solid var(--tone-missing-border)")
    expect(part(meter, "fill")).toHaveStyle({ width: "25%" })
    expect(zone!.closest("[aria-hidden='true']")).not.toBeNull()
  })

  test.each([
    ["the value has reached it", { value: 6, missingUntil: 6 }],
    ["there is none", { value: 3, missingUntil: null }],
    ["the bar is disabled", { value: 3, missingUntil: 6, isDisabled: true }],
  ])("draws no missing zone when %s", (_case, props) => {
    renderUi(<Meter label="Points" maxValue={12} {...props} />)
    expect(part(screen.getByRole("meter"), "missing")).toBeNull()
  })

  test("keeps the threshold tick beside the missing zone", () => {
    renderUi(<Meter label="Points" value={3} maxValue={12} missingUntil={6} threshold={6} />)
    const meter = screen.getByRole("meter")
    expect(part(meter, "tick")).toHaveStyle({ insetInlineStart: "50%" })
    expect(part(meter, "missing")).not.toBeNull()
  })

  test("grays the fill, the track and the text when disabled, and keeps the role", () => {
    renderUi(
      <Meter
        kind="progress"
        tone="success"
        label="Points"
        value={3}
        maxValue={12}
        valueLabel="Not open yet"
        isDisabled
      />,
    )
    const bar = screen.getByRole("progressbar", { name: "Points" })
    expect(bar).toHaveAttribute("aria-valuetext", "Not open yet")
    const fill = part(bar, "fill")
    expect(fill).toHaveStyle({ background: "var(--tone-muted-border)" })
    // oxlint-disable-next-line testing-library/no-node-access
    expect(fill!.parentElement).toHaveStyle({ background: "var(--tone-muted-fill)" })
    expect(screen.getByText("Not open yet")).toHaveStyle({ color: "var(--text-muted)" })
  })

  test("tints the track on request", () => {
    renderUi(<Meter label="Points" value={3} maxValue={12} trackTone="tinted" />)
    // oxlint-disable-next-line testing-library/no-node-access
    expect(part(screen.getByRole("meter"), "fill")!.parentElement).toHaveStyle({
      background: "var(--tone-progress-track)",
    })
  })

  test.each([
    ["compact", "6px"],
    ["default", "8px"],
    ["large", "16px"],
  ] as const)("the %s size has a %s track", (size, height) => {
    renderUi(<Meter label="Points" value={3} maxValue={12} size={size} showLabel={false} />)
    // oxlint-disable-next-line testing-library/no-node-access
    expect(part(screen.getByRole("meter"), "fill")!.parentElement).toHaveStyle({ height })
  })

  test("has no axe violations in any variant", async () => {
    const { container } = renderUi(
      <>
        <Meter label="Storage" value={3} maxValue={10} valueLabel="3 of 10 GB" />
        <Meter
          kind="progress"
          tone="success"
          trackTone="tinted"
          label="Points"
          value={3}
          maxValue={12}
          missingUntil={6}
          threshold={6}
          valueLabel="3 of 12 points. 3 more to pass."
          valueText="3 / 12"
        />
        <Meter kind="progress" label="Chapter 4" value={0} maxValue={12} isDisabled />
        <Meter label="Chapter 1" value={5} maxValue={12} size="compact" showLabel={false} />
        <MeterInline
          label="Exercises"
          value={2}
          maxValue={10}
          valueText="2 / 10"
          missingUntil={5}
        />
      </>,
    )
    expect(await axe(container)).toHaveNoViolations()
  })
})

describe("MeterInline", () => {
  test("switches role with kind", () => {
    const { rerender } = renderUi(
      <MeterInline label="Idle time" value={2} maxValue={10} valueText="2 d" />,
    )
    expect(screen.getByRole("meter", { name: "Idle time" })).toHaveAttribute(
      "aria-valuetext",
      "2 d",
    )
    rerender(
      <MeterInline kind="progress" label="Exercises" value={2} maxValue={10} valueText="2 / 10" />,
    )
    expect(screen.getByRole("progressbar", { name: "Exercises" })).toHaveAttribute(
      "aria-valuetext",
      "2 / 10",
    )
  })

  test("takes the missing zone and the disabled state like Meter", () => {
    const { rerender } = renderUi(
      <MeterInline label="Exercises" value={2} maxValue={10} valueText="2 / 10" missingUntil={5} />,
    )
    expect(part(screen.getByRole("meter"), "missing")).toHaveStyle({ width: "50%" })
    rerender(
      <MeterInline
        label="Exercises"
        value={2}
        maxValue={10}
        valueText="2 / 10"
        missingUntil={5}
        isDisabled
      />,
    )
    expect(part(screen.getByRole("meter"), "missing")).toBeNull()
    expect(screen.getByText("2 / 10")).toHaveStyle({ color: "var(--text-muted)" })
  })
})
