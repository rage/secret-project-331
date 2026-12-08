import { isEqual } from "lodash"

/** One list item in a proposed list change. Numbers are 1-based positions in the list they come from. */
export type ListItemDiff =
  | { kind: "same"; number: number }
  | { kind: "changed"; number: number; current: unknown; proposed: unknown }
  | { kind: "moved"; number: number; previousNumber: number }
  | { kind: "added"; number: number; proposed: unknown }
  | { kind: "removed"; number: number; current: unknown }

/** The item's `id` when it is an object with a string id, else null. */
const idOf = (item: unknown): string | null => {
  if (typeof item !== "object" || item === null) {
    return null
  }
  const id = (item as { id?: unknown }).id
  return typeof id === "string" ? id : null
}

/** Positions in `sequence` that are part of one longest increasing run; the rest are out of order. */
function longestIncreasingPositions(sequence: number[]): Set<number> {
  const lengths = sequence.map(() => 1)
  const previous = sequence.map(() => -1)
  sequence.forEach((value, i) => {
    for (let j = 0; j < i; j++) {
      if ((sequence[j] ?? 0) < value && (lengths[j] ?? 0) + 1 > (lengths[i] ?? 0)) {
        lengths[i] = (lengths[j] ?? 0) + 1
        previous[i] = j
      }
    }
  })
  const kept = new Set<number>()
  let position = lengths.indexOf(Math.max(0, ...lengths))
  while (position >= 0) {
    kept.add(position)
    position = previous[position] ?? -1
  }
  return kept
}

/**
 * Compares a list now and as proposed. Items with ids are matched by id; plain lists by position,
 * so an insertion there shows as changes to every later item. An item counts as moved only when
 * its order among the kept items changes, not when an insertion or removal shifts it.
 */
export function diffList(current: unknown[], proposed: unknown[]): ListItemDiff[] {
  const isById = [...current, ...proposed].some((item) => idOf(item) !== null)
  if (!isById) {
    const diffs: ListItemDiff[] = proposed.map((item, index) => {
      if (index >= current.length) {
        return { kind: "added", number: index + 1, proposed: item }
      }
      return isEqual(current[index], item)
        ? { kind: "same", number: index + 1 }
        : { kind: "changed", number: index + 1, current: current[index], proposed: item }
    })
    current.slice(proposed.length).forEach((item, offset) => {
      diffs.push({ kind: "removed", number: proposed.length + offset + 1, current: item })
    })
    return diffs
  }

  const currentIndexById = new Map<string, number>()
  current.forEach((item, index) => {
    const id = idOf(item)
    if (id !== null) {
      currentIndexById.set(id, index)
    }
  })
  const proposedIds = new Set(proposed.map((item) => idOf(item)).filter((id) => id !== null))
  const currentIndices = proposed.map((item) => {
    const id = idOf(item)
    return id === null ? undefined : currentIndexById.get(id)
  })
  const keptIndices = currentIndices.filter((index) => index !== undefined)
  const inOrder = longestIncreasingPositions(keptIndices)
  let keptPosition = -1

  const diffs: ListItemDiff[] = proposed.map((item, index) => {
    const currentIndex = currentIndices[index]
    if (currentIndex === undefined) {
      return { kind: "added", number: index + 1, proposed: item }
    }
    keptPosition++
    const currentItem = current[currentIndex]
    if (!isEqual(currentItem, item)) {
      return { kind: "changed", number: index + 1, current: currentItem, proposed: item }
    }
    return inOrder.has(keptPosition)
      ? { kind: "same", number: index + 1 }
      : { kind: "moved", number: index + 1, previousNumber: currentIndex + 1 }
  })
  current.forEach((item, index) => {
    const id = idOf(item)
    if (id === null || !proposedIds.has(id)) {
      diffs.push({ kind: "removed", number: index + 1, current: item })
    }
  })
  return diffs
}
