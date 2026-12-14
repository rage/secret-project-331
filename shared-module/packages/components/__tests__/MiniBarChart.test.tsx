"use client"

import { act, fireEvent, screen, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { axe, toHaveNoViolations } from "jest-axe"

import { MiniBarChart, type MiniBarChartBar } from "../src/components/MiniBarChart"
import { renderUi } from "./testUtils"

expect.extend(toHaveNoViolations)

const bars: MiniBarChartBar[] = [
  { key: "w1", label: "Week of 2 Nov", value: 4, valueLabel: "4 answers", tick: "Nov" },
  { key: "w2", label: "Week of 9 Nov", value: 0, valueLabel: "0 answers" },
  { key: "w3", label: "Week of 16 Nov", value: 12, valueLabel: "12 answers" },
]

function renderChart(props?: Partial<React.ComponentProps<typeof MiniBarChart>>) {
  return renderUi(
    <MiniBarChart
      bars={bars}
      label="Answers per week"
      labelHeader="Week"
      valueHeader="Answers"
      {...props}
    />,
  )
}

// oxlint-disable-next-line testing-library/no-node-access
const columnsOf = (container: HTMLElement) => container.querySelectorAll("[data-mini-bar]")

describe("MiniBarChart", () => {
  test("gives the numbers as a captioned table with a header per row", () => {
    renderChart()
    const table = screen.getByRole("table", { name: "Answers per week" })
    expect(within(table).getByRole("columnheader", { name: "Week" })).toBeInTheDocument()
    expect(within(table).getByRole("columnheader", { name: "Answers" })).toBeInTheDocument()
    const row = within(table).getByRole("row", { name: "Week of 16 Nov 12 answers" })
    expect(within(row).getByRole("rowheader", { name: "Week of 16 Nov" })).toBeInTheDocument()
  })

  test("falls back to the number when a bar has no value label", () => {
    renderChart({ bars: [{ key: "a", label: "Monday", value: 3 }] })
    expect(screen.getByRole("cell", { name: "3" })).toBeInTheDocument()
  })

  test("reads the summary before the table", () => {
    renderChart({ summary: "16 answers in 3 weeks." })
    const summary = screen.getByText("16 answers in 3 weeks.")
    expect(
      summary.compareDocumentPosition(screen.getByRole("table")) & Node.DOCUMENT_POSITION_FOLLOWING,
    ).toBeTruthy()
  })

  test("hides the bars, the ticks and the scale from assistive tech when it is not interactive", () => {
    const { container } = renderChart({ maxValueLabel: "12" })
    for (const column of columnsOf(container)) {
      expect(column.closest("[aria-hidden='true']")).not.toBeNull()
    }
    expect(screen.getByText("Nov").closest("[aria-hidden='true']")).not.toBeNull()
    expect(screen.getByText("12").closest("[aria-hidden='true']")).not.toBeNull()
    expect(screen.queryByRole("group")).not.toBeInTheDocument()
  })

  test("scales the bars to the largest value and keeps an empty bar empty", () => {
    const { container } = renderChart()
    const fills = [...columnsOf(container)].map(
      // oxlint-disable-next-line testing-library/no-node-access
      (column) => getComputedStyle(column.firstElementChild!).height,
    )
    expect(fills).toEqual(["33%", "0%", "100%"])
  })

  test("scales to maxValue when it is larger than the data", () => {
    const { container } = renderChart({ maxValue: 24 })
    // oxlint-disable-next-line testing-library/no-node-access
    expect(getComputedStyle(columnsOf(container)[2]!.firstElementChild!).height).toBe("50%")
  })

  test("is one tab stop whose arrow keys walk the bars and show each value", async () => {
    const user = userEvent.setup()
    renderChart({ isInteractive: true })
    await user.tab()
    const plot = screen.getByRole("group", { name: "Answers per week" })
    expect(plot).toHaveFocus()
    expect(plot).toHaveAccessibleDescription("")

    await user.keyboard("{ArrowRight}")
    expect(plot).toHaveAccessibleDescription("Week of 2 Nov 4 answers")
    await user.keyboard("{ArrowRight}{ArrowRight}{ArrowRight}")
    expect(plot).toHaveAccessibleDescription("Week of 16 Nov 12 answers")
    await user.keyboard("{Home}")
    expect(plot).toHaveAccessibleDescription("Week of 2 Nov 4 answers")
    await user.keyboard("{End}")
    expect(plot).toHaveAccessibleDescription("Week of 16 Nov 12 answers")
    await user.keyboard("{Escape}")
    expect(plot).toHaveAccessibleDescription("")
  })

  test("starts from the last bar when the first key goes backward", async () => {
    const user = userEvent.setup()
    renderChart({ isInteractive: true })
    await user.tab()
    await user.keyboard("{ArrowLeft}")
    expect(screen.getByRole("group")).toHaveAccessibleDescription("Week of 16 Nov 12 answers")
  })

  test("announces the picked bar only while the plot has focus", async () => {
    const user = userEvent.setup()
    const { container } = renderChart({ isInteractive: true })
    // oxlint-disable-next-line testing-library/no-node-access
    const readout = container.querySelector("p")!
    expect(readout).toHaveAttribute("aria-live", "off")
    await user.tab()
    expect(readout).toHaveAttribute("aria-live", "polite")
  })

  test("shows a bar's value on hover and clears it when the pointer leaves", async () => {
    const user = userEvent.setup()
    const { container } = renderChart({ isInteractive: true })
    const column = columnsOf(container)[2]!
    await user.hover(column)
    expect(column).toHaveAttribute("data-active", "true")
    expect(screen.getByRole("group")).toHaveAccessibleDescription("Week of 16 Nov 12 answers")
    await user.unhover(column)
    expect(column).not.toHaveAttribute("data-active")
  })

  test("forgets the picked bar when focus leaves", async () => {
    const user = userEvent.setup()
    renderChart({ isInteractive: true })
    await user.tab()
    await user.keyboard("{ArrowRight}")
    const plot = screen.getByRole("group")
    act(() => plot.blur())
    fireEvent.focus(document.body)
    expect(plot).toHaveAccessibleDescription("")
  })

  test("renders no focusable plot without bars", () => {
    renderChart({ bars: [], isInteractive: true })
    expect(screen.queryByRole("group")).not.toBeInTheDocument()
    expect(screen.getByRole("table", { name: "Answers per week" })).toBeInTheDocument()
  })

  test.each([false, true])("has no axe violations: interactive %s", async (isInteractive) => {
    const { container } = renderChart({
      isInteractive,
      summary: "16 answers in 3 weeks.",
      maxValueLabel: "12",
    })
    expect(await axe(container)).toHaveNoViolations()
  })
})
