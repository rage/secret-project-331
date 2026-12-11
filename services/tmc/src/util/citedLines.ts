/** Length of the shorter path when it is the longer one's trailing folders and file, else 0. */
function suffixMatchLength(a: string, b: string): number {
  const [longer, shorter] = a.length > b.length ? [a, b] : [b, a]
  return longer.endsWith(`/${shorter}`) ? shorter.length : 0
}

function longestSuffixMatch(gradedPath: string, filepaths: readonly string[]): string | null {
  let best: string | null = null
  let bestLength = 0
  for (const filepath of filepaths) {
    const length = suffixMatchLength(gradedPath, filepath)
    if (length > bestLength) {
      best = filepath
      bestLength = length
    }
  }
  return best
}

/**
 * Maps each graded path to the one file it names: the exact match, else the longest suffix match.
 * A graded path may be relative to a folder of the file's path, or the reverse.
 */
export function linesByFilepath(
  linesByGradedPath: ReadonlyMap<string, ReadonlySet<number>>,
  filepaths: readonly string[],
): Map<string, ReadonlySet<number>> {
  const cited = new Map<string, ReadonlySet<number>>()
  for (const [gradedPath, lines] of linesByGradedPath) {
    const filepath = filepaths.includes(gradedPath)
      ? gradedPath
      : longestSuffixMatch(gradedPath, filepaths)
    if (filepath !== null && !cited.has(filepath)) {
      cited.set(filepath, lines)
    }
  }
  return cited
}
