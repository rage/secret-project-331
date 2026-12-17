"use client"

import { act, render } from "@testing-library/react"
import { useRef } from "react"

import type { TableRowVirtualizer } from "@/shared-module/components"

import { useTableRowVirtualizer } from "../useTableRowVirtualizer"

const ESTIMATED_ROW_HEIGHT_PX = 80

// jsdom implements neither ResizeObserver nor layout.
class ResizeObserverStub {
  public static callbacks: ResizeObserverCallback[] = []
  public constructor(callback: ResizeObserverCallback) {
    ResizeObserverStub.callbacks.push(callback)
  }
  public observe() {}
  public unobserve() {}
  public disconnect() {}
}

const resizeEverything = () =>
  act(() => {
    for (const callback of ResizeObserverStub.callbacks) {
      callback([], {} as ResizeObserver)
    }
  })

beforeEach(() => {
  ResizeObserverStub.callbacks = []
  globalThis.ResizeObserver = ResizeObserverStub as unknown as typeof ResizeObserver
})

function Probe({ rowKeys, renders }: { rowKeys: string[]; renders: TableRowVirtualizer[] }) {
  const body = useRef<HTMLTableSectionElement>(null)
  const virtualizer = useTableRowVirtualizer(rowKeys, body, [])
  renders.push(virtualizer)
  return (
    <table>
      <tbody ref={body} />
    </table>
  )
}

const keys = (count: number) => Array.from({ length: count }, (_, index) => `row-${index}`)

/** A connected row `heightPx` tall, at `index`. */
const rowElement = (index: number, heightPx: number) => {
  const row = document.createElement("tr")
  row.dataset.index = String(index)
  row.getBoundingClientRect = () => ({ height: heightPx }) as DOMRect
  document.body.append(row)
  return row
}

describe("useTableRowVirtualizer", () => {
  test("has rows and the estimated height from its first render", () => {
    const renders: TableRowVirtualizer[] = []
    render(<Probe rowKeys={keys(50)} renders={renders} />)

    expect(renders[0]?.rows.length).toBeGreaterThan(0)
    expect(renders[0]?.totalSize).toBe(50 * ESTIMATED_ROW_HEIGHT_PX)
  })

  test("keeps a measured height with its row when a row above it goes away", () => {
    const renders: TableRowVirtualizer[] = []
    const { rerender } = render(<Probe rowKeys={keys(5)} renders={renders} />)
    act(() => renders.at(-1)?.measureRow(rowElement(1, 200)))

    rerender(<Probe rowKeys={keys(5).slice(1)} renders={renders} />)

    const [first, second] = renders.at(-1)?.rows ?? []
    expect(first && first.end - first.start).toBe(200)
    expect(second && second.end - second.start).toBe(ESTIMATED_ROW_HEIGHT_PX)
  })

  test("scrolls with a box that only overflows once its rows are measured", () => {
    const box = document.createElement("div")
    box.style.overflowY = "auto"
    Object.defineProperty(box, "clientHeight", { value: 500 })
    let contentHeightPx = 400
    Object.defineProperty(box, "scrollHeight", { get: () => contentHeightPx })
    // React listens on its root container, so the table renders one level down.
    const root = document.createElement("div")
    box.append(root)
    document.body.append(box)
    const addEventListener = jest.spyOn(box, "addEventListener")

    render(<Probe rowKeys={keys(5)} renders={[]} />, { container: root })
    expect(addEventListener).not.toHaveBeenCalledWith(
      "scroll",
      expect.anything(),
      expect.anything(),
    )

    contentHeightPx = 1000
    resizeEverything()
    expect(addEventListener).toHaveBeenCalledWith("scroll", expect.anything(), expect.anything())
  })
})
