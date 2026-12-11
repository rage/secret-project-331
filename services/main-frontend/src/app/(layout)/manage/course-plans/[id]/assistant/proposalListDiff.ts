import { isEqual, omit } from "lodash"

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

/** The item's title, trimmed and lowercased, when it is a string or an object with a string title. */
const titleKeyOf = (item: unknown): string | null => {
  const title =
    typeof item === "object" && item !== null ? (item as { title?: unknown }).title : item
  return typeof title === "string" ? title.trim().toLowerCase() : null
}

/** The item as an object without its id, so a bare title equals an object with only that title. */
const withoutId = (item: unknown): unknown => {
  if (typeof item === "string") {
    return { title: item }
  }
  if (typeof item !== "object" || item === null || Array.isArray(item)) {
    return item
  }
  return omit(item, "id")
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
 * Compares a list now and as proposed. Lists with ids match items by id, else by title; plain
 * lists by position, so an insertion there shows as changes to every later item. An item counts as
 * moved only when its order among the kept items changes, not when an insertion or removal shifts it.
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

  // Matches like fill_ids in the backend's workspace_json.rs: by id, else by title, because the
  // model may leave ids out of either list.
  const matchedCurrent = new Set<number>()
  const findCurrent = (isCandidate: (item: unknown) => boolean) => {
    const index = current.findIndex((item, i) => !matchedCurrent.has(i) && isCandidate(item))
    return index === -1 ? undefined : index
  }
  const currentIndices = proposed.map((item) => {
    const id = idOf(item)
    const title = titleKeyOf(item)
    const index =
      (id === null ? undefined : findCurrent((candidate) => idOf(candidate) === id)) ??
      (title === null
        ? undefined
        : findCurrent(
            (candidate) =>
              (id === null || idOf(candidate) === null) && titleKeyOf(candidate) === title,
          ))
    if (index !== undefined) {
      matchedCurrent.add(index)
    }
    return index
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
    if (!isEqual(withoutId(currentItem), withoutId(item))) {
      return { kind: "changed", number: index + 1, current: currentItem, proposed: item }
    }
    return inOrder.has(keptPosition)
      ? { kind: "same", number: index + 1 }
      : { kind: "moved", number: index + 1, previousNumber: currentIndex + 1 }
  })
  current.forEach((item, index) => {
    if (!matchedCurrent.has(index)) {
      diffs.push({ kind: "removed", number: index + 1, current: item })
    }
  })
  return diffs
}
