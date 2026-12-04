const HIGHLIGHT_TOKEN = /(<span[^>]*>)|(<\/span>)|(\n)|([^<\n]+)/g

/**
 * Splits highlight.js output into one HTML string per source line. A span that a line break cuts
 * (a multi-line string, say) is closed at the end of the line and reopened on the next, so every
 * line is well-formed on its own.
 */
export function splitHighlightedLines(html: string): string[] {
  const lines: string[] = []
  const openTags: string[] = []
  let line = ""
  for (const [, openTag, closeTag, newline, text] of html.matchAll(HIGHLIGHT_TOKEN)) {
    if (openTag !== undefined) {
      openTags.push(openTag)
      line += openTag
    } else if (closeTag !== undefined) {
      openTags.pop()
      line += closeTag
    } else if (newline !== undefined) {
      lines.push(line + "</span>".repeat(openTags.length))
      line = openTags.join("")
    } else if (text !== undefined) {
      line += text
    }
  }
  lines.push(line)
  return lines
}

/** Width of a line's leading whitespace in columns, a tab counting as four. */
export function indentationColumns(line: string): number {
  let columns = 0
  for (const character of line) {
    if (character === " ") {
      columns += 1
    } else if (character === "\t") {
      columns += 4
    } else {
      break
    }
  }
  return columns
}
