export interface ParagraphAiSource {
  originalHtml: string
  originalText: string
  requestContent: string
  requestIsHtml: boolean
}

const HTML_TAG_PATTERN = /<\/?[a-z][^>]*>/i

/** Extracts readable text from a paragraph HTML fragment. */
export const extractPlainTextFromHtml = (html: string): string => {
  if (!html) {
    return ""
  }

  if (typeof DOMParser !== "undefined") {
    // An inert document: parsing into a live element would load images and run event handlers.
    return new DOMParser().parseFromString(html, "text/html").body.textContent ?? ""
  }

  return html.replaceAll(/<[^>]+>/g, "")
}

/**
 * Returns whether a suggestion changes the saved paragraph HTML, including
 * markup-only edits that leave the visible text unchanged.
 */
export const hasMeaningfulParagraphSuggestionChange = (
  originalHtml: string,
  suggestion: string,
): boolean => {
  const normalizedOriginalHtml = typeof originalHtml === "string" ? originalHtml.trim() : ""
  const normalizedSuggestion = typeof suggestion === "string" ? suggestion.trim() : ""

  return normalizedSuggestion.length > 0 && normalizedSuggestion !== normalizedOriginalHtml
}

/** Returns the content sent to the AI request and the plain-text preview text. */
export const createParagraphAiSource = (html: string): ParagraphAiSource => {
  const originalHtml = typeof html === "string" ? html : ""

  return {
    originalHtml,
    originalText: extractPlainTextFromHtml(originalHtml),
    requestContent: originalHtml,
    requestIsHtml: HTML_TAG_PATTERN.test(originalHtml),
  }
}
