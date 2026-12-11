import { useEffect, useRef } from "react"

import { focusProgrammatically } from "../../components/RouteFocusManager"

const ITEM_HEADING_ATTRIBUTE = "data-item-heading"

/** Spread on each list item's heading so focus can land on it after a removal. */
export const itemHeadingProps = { [ITEM_HEADING_ATTRIBUTE]: "", tabIndex: -1 } as const

const LIST_HEADING = -1

const itemHeadings = (container: HTMLElement | null) =>
  Array.from(container?.querySelectorAll<HTMLElement>(`[${ITEM_HEADING_ATTRIBUTE}]`) ?? [])

/** After `remember(id)` and a `dependency` change, focuses the item heading at that position,
 * else the list heading, else `fallback`; `onFocused` runs after the move. `rememberMoved(id)`
 * instead follows an item that stays in the list but moves, focusing its own heading. */
export function useFocusAfterRemoval<T extends HTMLElement = HTMLDivElement>(
  dependency: unknown,
  fallback?: () => void,
) {
  const containerRef = useRef<T | null>(null)
  const listHeadingRef = useRef<HTMLHeadingElement | null>(null)
  const pendingIndex = useRef<number | null>(null)
  const pendingMovedId = useRef<string | null>(null)
  const pendingOnFocused = useRef<(() => void) | undefined>(undefined)
  const fallbackRef = useRef(fallback)

  useEffect(() => {
    fallbackRef.current = fallback
  })

  const remember = (itemHeadingId?: string, onFocused?: () => void) => {
    pendingOnFocused.current = onFocused
    pendingMovedId.current = null
    if (itemHeadingId === undefined) {
      pendingIndex.current = LIST_HEADING
      return
    }
    const index = itemHeadings(containerRef.current).findIndex(
      (heading) => heading.id === itemHeadingId,
    )
    pendingIndex.current = Math.max(index, 0)
  }

  const rememberMoved = (itemHeadingId: string, onFocused?: () => void) => {
    remember(itemHeadingId, onFocused)
    pendingMovedId.current = itemHeadingId
  }

  useEffect(() => {
    const index = pendingIndex.current
    if (index === null) {
      return
    }
    const movedId = pendingMovedId.current
    pendingIndex.current = null
    pendingMovedId.current = null
    const onFocused = pendingOnFocused.current
    pendingOnFocused.current = undefined
    const headings = itemHeadings(containerRef.current)
    const target =
      headings.find((heading) => heading.id === movedId) ??
      headings[index] ??
      listHeadingRef.current
    if (target) {
      focusProgrammatically(target)
    } else {
      fallbackRef.current?.()
    }
    onFocused?.()
  }, [dependency])

  return { containerRef, listHeadingRef, remember, rememberMoved }
}
