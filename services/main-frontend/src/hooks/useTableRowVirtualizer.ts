"use client"

import type { Range } from "@tanstack/react-virtual"
import {
  defaultRangeExtractor,
  useVirtualizer,
  useWindowVirtualizer,
} from "@tanstack/react-virtual"
import { useCallback, useLayoutEffect, useRef, useState } from "react"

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

const scrollsVertically = (element: Element) =>
  SCROLLING_OVERFLOW.has(getComputedStyle(element).overflowY)

/** The ancestors that may scroll the table, nearest first, up to but not including the page. */
const scrollingAncestorsOf = (element: Element): Element[] => {
  const ancestors: Element[] = []
  for (let parent = element.parentElement; parent !== null; parent = parent.parentElement) {
    if (parent === document.body || parent === document.documentElement) {
      break
    }
    if (scrollsVertically(parent)) {
      ancestors.push(parent)
    }
  }
  return ancestors
}

/**
 * The nearest ancestor that scrolls vertically, or `null` for the window. A box that only clips,
 * such as a table's own sideways scroller, has no taller content and is passed over.
 */
const scrollContainerOf = (element: Element): Element | null =>
  scrollingAncestorsOf(element).find((parent) => parent.scrollHeight > parent.clientHeight) ?? null

/** Where `body` starts in the scrolled content of `container`, or of the page for `null`. */
const offsetWithin = (body: Element, container: Element | null) =>
  container === null
    ? body.getBoundingClientRect().top + window.scrollY
    : body.getBoundingClientRect().top - container.getBoundingClientRect().top + container.scrollTop

/**
 * `Table.useRowVirtualizer` over the page's scroll, or over the scrolling box the table sits in,
 * such as a dialog's body.
 */
export const useTableRowVirtualizer: UseTableRowVirtualizer = (rowKeys, body, keptIndexes) => {
  // `undefined` until the body is in the DOM. The window stands in meanwhile, so the first frame
  // already has rows and the table its estimated height.
  const [container, setContainer] = useState<Element | null | undefined>(undefined)
  const [scrollMargin, setScrollMargin] = useState(0)
  // A box often overflows only once its rows are measured. Once it has, it stays the container:
  // rows re-estimated right after the switch could otherwise send it back to the window.
  const overflowedBox = useRef<Element | null>(null)
  const rowCount = rowKeys.length

  useLayoutEffect(() => {
    const element = body.current
    if (element === null) {
      return
    }
    const update = () => {
      const previous = overflowedBox.current
      const scroller =
        scrollContainerOf(element) ?? (previous?.contains(element) === true ? previous : null)
      overflowedBox.current = scroller
      setContainer(scroller)
      const margin = offsetWithin(element, scroller)
      setScrollMargin((current) => (Math.abs(current - margin) < 1 ? current : margin))
    }
    update()
    // The rows growing as they are measured can make a box overflow, and content above the table
    // growing or shrinking moves where its rows start.
    const observer = new ResizeObserver(update)
    observer.observe(document.body)
    observer.observe(element)
    for (const ancestor of scrollingAncestorsOf(element)) {
      for (const child of ancestor.children) {
        observer.observe(child)
      }
    }
    return () => observer.disconnect()
  }, [body, rowCount])

  const getItemKey = useCallback((index: number) => rowKeys[index] ?? index, [rowKeys])
  const rangeExtractor = useCallback(
    (range: Range) => {
      const indexes = defaultRangeExtractor(range)
      const missing = [...new Set(keptIndexes)].filter(
        (index) => index < range.count && !indexes.includes(index),
      )
      return missing.length === 0 ? indexes : [...indexes, ...missing].toSorted((a, b) => a - b)
    },
    [keptIndexes],
  )
  const isInBox = container !== null && container !== undefined
  const options = {
    count: rowCount,
    getItemKey,
    estimateSize: estimateRowHeight,
    measureElement: measureRowHeight,
    overscan: OVERSCAN_ROWS,
    scrollMargin,
    rangeExtractor,
  }
  const windowVirtualizer = useWindowVirtualizer({
    ...options,
    // Measured only after the first commit, which would otherwise have no rows.
    ...(typeof window === "undefined"
      ? {}
      : { initialRect: { width: window.innerWidth, height: window.innerHeight } }),
    enabled: !isInBox,
  })
  const boxVirtualizer = useVirtualizer({
    ...options,
    getScrollElement: () => container ?? null,
    enabled: isInBox,
  })
  const virtualizer = isInBox ? boxVirtualizer : windowVirtualizer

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
