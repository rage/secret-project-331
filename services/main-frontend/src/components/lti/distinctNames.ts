/** Regions on a page need names of their own, so equal ones are numbered in order. */
export default function distinctNames<T>(
  items: T[],
  nameOf: (item: T) => string,
  numbered: (name: string, number: number) => string,
): { item: T; name: string }[] {
  const names = items.map((item) => nameOf(item))
  const seen = new Map<string, number>()
  return items.map((item) => {
    const name = nameOf(item)
    const number = (seen.get(name) ?? 0) + 1
    seen.set(name, number)
    const isShared = names.indexOf(name) !== names.lastIndexOf(name)
    return { item, name: isShared ? numbered(name, number) : name }
  })
}
