/** What `findCurrentRouteTab` reads from a tab. */
export interface RouteTabPath {
  href: string
  /** Matched against the pathname in place of `href`, for a tab whose `href` is one of its sub-pages. */
  pathPrefix?: string
}

const matchPath = (tab: RouteTabPath): string => tab.pathPrefix ?? tab.href

/**
 * The tab a pathname belongs to, or `undefined` when it belongs to none. A tab matches when its
 * path equals the pathname or is a whole-segment prefix of it (`/foo` matches `/foo/bar`, not
 * `/foobar`); the longest match wins.
 */
export function findCurrentRouteTab<T extends RouteTabPath>(
  tabs: readonly T[],
  pathname: string,
): T | undefined {
  let current: T | undefined
  for (const tab of tabs) {
    const path = matchPath(tab)
    const isMatch = pathname === path || pathname.startsWith(path.endsWith("/") ? path : `${path}/`)
    if (isMatch && (current === undefined || path.length > matchPath(current).length)) {
      current = tab
    }
  }
  return current
}
