export function isElementFullyInViewport(element: HTMLElement): boolean {
  const boundingClientRect = element.getBoundingClientRect()
  const windowBottomY = window.innerHeight || document.documentElement.clientHeight
  const windowRightSideX = window.innerWidth || document.documentElement.clientWidth
  return (
    boundingClientRect.bottom <= windowBottomY &&
    boundingClientRect.right <= windowRightSideX &&
    boundingClientRect.top >= 0 &&
    boundingClientRect.left >= 0
  )
}

/**
 * The text of an HTML fragment, as `textContent` reads it. Parses into an inert document, so
 * markup such as `<img onerror>` neither loads nor runs, unlike assigning to a live element's
 * `innerHTML`. Browser only: needs `DOMParser`.
 */
export function htmlToPlainText(html: string): string {
  return new DOMParser().parseFromString(html, "text/html").body.textContent ?? ""
}

export function nodeIsElement(obj: Node): obj is Element {
  return obj.nodeType === 1
}

export function isHtmlButtonElement(value: HTMLElement): value is HTMLButtonElement {
  return value.constructor === HTMLButtonElement
}
