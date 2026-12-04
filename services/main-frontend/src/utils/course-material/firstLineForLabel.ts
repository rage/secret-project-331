import { richTextToPlainText } from "./richTextToPlainText"

const MAX_LABEL_LINE_LENGTH = 60

/**
 * The first non-blank line of multi-line rich text, shortened to fit an accessible name, so
 * several scroll regions on one page can be told apart. Empty when the text has no visible line.
 */
export const firstLineForLabel = (text: string): string => {
  const line =
    richTextToPlainText(text)
      .split("\n")
      .map((candidate) => candidate.trim())
      .find((candidate) => candidate !== "") ?? ""
  const codePoints = Array.from(line)
  return codePoints.length > MAX_LABEL_LINE_LENGTH
    ? `${codePoints.slice(0, MAX_LABEL_LINE_LENGTH).join("")}…`
    : line
}
