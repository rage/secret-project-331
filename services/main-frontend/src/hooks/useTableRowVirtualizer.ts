"use client"

import type { Range } from "@tanstack/react-virtual"
import { defaultRangeExtractor, useVirtualizer, useWindowVirtualizer } from "@tanstack/react-virtual"
import { useCallback, useLayoutEffect, useState } from "react"

import type { UseTableRowVirtualizer } from "@/shared-module/components"

/** A guess for rows not yet measured; close enough that the scrollbar barely moves on measuring. */
const ESTIMATED_ROW_HEIGHT_PX = 80
const OVERSCAN_ROWS = 8
const SCROLLING_OVERFLOW = new Set(["auto", "scroll", "overlay"])

const estimateRowHeight = () => ESTIMATED_ROW_HEIGHT_PX

// A stacked table spaces its row cards with margins, which a bounding box leaves out. A computed
// margin is always in px.
const measureRowHeight = (row: Element) =>
  row.getBoundingClientRect().height +
  (Number(getComputedStyle(row).marginTop.replace("px", "")) || 0)

/**
 * The nearest ancestor that scrolls vertically, or `null` for the window. A box that only clips,
 * such as a table's own sideways scroller, has no taller content and is passed over.
 */
const scrollContainerOf = (element: Element): Element | null => {
  for (let parent = element.parentElement; parent !== null; parent = parent.parentElement) {
    if (parent === document.body || parent === document.documentElement) {
      return null
    }
    if (
      SCROLLING_OVERFLOW.has(getComputedStyle(parent).overflowY) &&
      parent.scrollHeight > parent.clientHeight
    ) {
      return parent
    }
  }
  return null
}

/** Where `body` starts in the scrolled content of `container`, or of the page for `null`. */
const offsetWithin = (body: Element, container: Element | null) =>
  container === null
    ? body.getBoundingClientRect().top + window.scrollY
    : body.getBoundingClientRect().top -
      container.getBoundingClientRect().top +
      container.scrollTop

/**
 * `Table.useRowVirtualizer` over the page's scroll, or over the scrolling box the table sits in,
 * such as a dialog's body.
 */
export const useTableRowVirtualizer: UseTableRowVirtualizer = (rowCount, body, keptIndex) => {
  // `undefined` until the body is in the DOM.
  const [container, setContainer] = useState<Element | null | undefined>(undefined)
  const [scrollMargin, setScrollMargin] = useState(0)

  useLayoutEffect(() => {
    const element = body.current
    if (element === null) {
      return
    }
    const scroller = scrollContainerOf(element)
    setContainer(scroller)
    const updateMargin = () => {
      const margin = offsetWithin(element, scroller)
      setScrollMargin((previous) => (Math.abs(previous - margin) < 1 ? previous : margin))
    }
    updateMargin()
    // Content above the table growing or shrinking moves where its rows start.
    const observer = new ResizeObserver(updateMargin)
    if (scroller === null) {
      observer.observe(document.body)
    } else {
      for (const child of scroller.children) {
        observer.observe(child)
      }
    }
    return () => observer.disconnect()
  }, [body, rowCount])

  const rangeExtractor = useCallback(
    (range: Range) => {
      const indexes = defaultRangeExtractor(range)
      if (keptIndex === null || keptIndex >= range.count || indexes.includes(keptIndex)) {
        return indexes
      }
      return [...indexes, keptIndex].toSorted((a, b) => a - b)
    },
    [keptIndex],
  )
  const options = {
    count: rowCount,
    estimateSize: estimateRowHeight,
    measureElement: measureRowHeight,
    overscan: OVERSCAN_ROWS,
    scrollMargin,
    rangeExtractor,
  }
  const windowVirtualizer = useWindowVirtualizer({ ...options, enabled: container === null })
  const boxVirtualizer = useVirtualizer({
    ...options,
    getScrollElement: () => container ?? null,
    enabled: container !== null && container !== undefined,
  })
  const virtualizer = container === null ? windowVirtualizer : boxVirtualizer

  return {
    rows: virtualizer.getVirtualItems().map((item) => ({
      index: item.index,
      start: item.start - scrollMargin,
      end: item.end - scrollMargin,
    })),
    totalSize: virtualizer.getTotalSize(),
    measureRow: virtualizer.measureElement,
  }
}
