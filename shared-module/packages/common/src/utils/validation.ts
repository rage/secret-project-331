/** Loose shape check for an email address: something@domain.tld, no whitespace. */
export const EMAIL_PATTERN = /^[^\s@]+@[^\s@]+\.[^\s@]+$/

const validURL = (text: string | null): boolean => {
  if (text === null) {
    return false
  }
  try {
    // oxlint-disable-next-line no-new -- validates input; URL() throws on invalid input
    new URL(text)
    return true
  } catch (_e) {
    return false
  }
}

/** Whether it is an HTTP or HTTPS address, with or without spaces around it. */
const isWebUrl = (text: string): boolean => {
  try {
    const { protocol } = new URL(text.trim())
    return protocol === "https:" || protocol === "http:"
  } catch {
    return false
  }
}

const validNumber = (text: string | number): boolean => {
  if (typeof text === "number") {
    return true
  }
  try {
    // oxlint-disable-next-line unicorn/prefer-number-coercion -- parseInt intended; Number() differs
    parseInt(text, 10)
    return true
  } catch (_e) {
    return false
  }
}

export { isWebUrl, validURL, validNumber }
